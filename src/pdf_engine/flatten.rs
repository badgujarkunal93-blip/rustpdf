use super::*;

fn resolve_annotation_appearance_stream(
    doc: &Document,
    annot: &Dictionary,
) -> Option<(Option<ObjectId>, Stream)> {
    let ap_obj = annot.get(b"AP").ok()?;
    let ap_dict = deref_obj(doc, ap_obj)?.as_dict().ok()?;
    let n_obj = ap_dict.get(b"N").ok()?;

    match n_obj {
        Object::Reference(id) => match doc.objects.get(id) {
            Some(Object::Stream(s)) => Some((Some(*id), s.clone())),
            Some(Object::Dictionary(state_dict)) => {
                let state_key = annot
                    .get(b"AS")
                    .ok()
                    .and_then(|o| deref_obj(doc, o))
                    .and_then(|o| o.as_name().ok())
                    .or_else(|| {
                        annot
                            .get(b"V")
                            .ok()
                            .and_then(|o| deref_obj(doc, o))
                            .and_then(|o| o.as_name().ok())
                    })?;
                let entry = state_dict.get(state_key).ok()?;
                if let Object::Reference(sid) = entry {
                    let s = doc.get_object(*sid).ok()?.as_stream().ok()?;
                    Some((Some(*sid), s.clone()))
                } else if let Object::Stream(s) = entry {
                    Some((None, s.clone()))
                } else {
                    None
                }
            }
            _ => None,
        },
        Object::Stream(s) => Some((None, s.clone())),
        Object::Dictionary(state_dict) => {
            let state_key = annot
                .get(b"AS")
                .ok()
                .and_then(|o| deref_obj(doc, o))
                .and_then(|o| o.as_name().ok())
                .or_else(|| {
                    annot
                        .get(b"V")
                        .ok()
                        .and_then(|o| deref_obj(doc, o))
                        .and_then(|o| o.as_name().ok())
                })?;
            let entry = state_dict.get(state_key).ok()?;
            if let Object::Reference(sid) = entry {
                let s = doc.get_object(*sid).ok()?.as_stream().ok()?;
                Some((Some(*sid), s.clone()))
            } else if let Object::Stream(s) = entry {
                Some((None, s.clone()))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Flatten interactive form fields and annotations, baking visible `/AP /N` appearance
/// streams into page content before stripping `/Annots` and `/AcroForm`.
#[allow(dead_code)]
pub fn flatten_pdf(input: &Path, output: &Path) -> Result<usize> {
    flatten_pdf_cancellable(input, output, None)
}

pub fn flatten_pdf_cancellable(
    input: &Path,
    output: &Path,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    check_cancel(cancel)?;
    let mut doc = load_editable_pdf(input)?;
    let pages = doc.get_pages();
    let count = pages.len();

    for (_, page_id) in pages {
        check_cancel(cancel)?;
        let annots_cloned: Vec<Dictionary> = doc
            .get_page_annotations(page_id)
            .unwrap_or_default()
            .into_iter()
            .cloned()
            .collect();

        let mut ops = Vec::new();
        let mut xobj_entries = Vec::new();

        for (idx, annot) in annots_cloned.iter().enumerate() {
            // Skip Hidden (bit 2 = 2) or NoView (bit 6 = 32) annotations
            let flags = annot
                .get(b"F")
                .ok()
                .and_then(|o| obj_as_i32(&doc, o))
                .unwrap_or(0);
            if (flags & 2) != 0 || (flags & 32) != 0 {
                continue;
            }
            let Some(rect) = annot
                .get(b"Rect")
                .ok()
                .and_then(|o| parse_box_array(&doc, o))
            else {
                continue;
            };
            let rect_w = rect[2] - rect[0];
            let rect_h = rect[3] - rect[1];
            if rect_w <= 0.0 || rect_h <= 0.0 {
                continue;
            }

            let Some((existing_id, mut ap_stream)) =
                resolve_annotation_appearance_stream(&doc, annot)
            else {
                continue;
            };

            let bbox = ap_stream
                .dict
                .get(b"BBox")
                .ok()
                .and_then(|o| parse_box_array(&doc, o))
                .unwrap_or([0.0, 0.0, rect_w, rect_h]);

            let ap_mat = ap_stream
                .dict
                .get(b"Matrix")
                .ok()
                .and_then(|o| deref_obj(&doc, o))
                .and_then(|o| o.as_array().ok())
                .and_then(|arr| {
                    if arr.len() == 6 {
                        Some([
                            obj_as_f32(&doc, &arr[0])?,
                            obj_as_f32(&doc, &arr[1])?,
                            obj_as_f32(&doc, &arr[2])?,
                            obj_as_f32(&doc, &arr[3])?,
                            obj_as_f32(&doc, &arr[4])?,
                            obj_as_f32(&doc, &arr[5])?,
                        ])
                    } else {
                        None
                    }
                })
                .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

            // Transform BBox corners by ap_mat to get transformed bounding box
            let corners = [
                (bbox[0], bbox[1]),
                (bbox[2], bbox[1]),
                (bbox[0], bbox[3]),
                (bbox[2], bbox[3]),
            ];
            let mut tx_min = f32::INFINITY;
            let mut ty_min = f32::INFINITY;
            let mut tx_max = f32::NEG_INFINITY;
            let mut ty_max = f32::NEG_INFINITY;
            for (cx, cy) in corners {
                let px = ap_mat[0] * cx + ap_mat[2] * cy + ap_mat[4];
                let py = ap_mat[1] * cx + ap_mat[3] * cy + ap_mat[5];
                tx_min = tx_min.min(px);
                ty_min = ty_min.min(py);
                tx_max = tx_max.max(px);
                ty_max = ty_max.max(py);
            }
            let bw = (tx_max - tx_min).max(0.001);
            let bh = (ty_max - ty_min).max(0.001);
            let sx = rect_w / bw;
            let sy = rect_h / bh;
            let tx = rect[0] - tx_min * sx;
            let ty = rect[1] - ty_min * sy;

            let form_id = if let Some(id) = existing_id {
                // Ensure Subtype/Type are set properly for Form XObject
                if let Some(Object::Stream(s)) = doc.objects.get_mut(&id) {
                    if !s.dict.has(b"Subtype") {
                        s.dict.set("Subtype", "Form");
                    }
                    if !s.dict.has(b"Type") {
                        s.dict.set("Type", "XObject");
                    }
                }
                id
            } else {
                ap_stream.dict.set("Type", "XObject");
                ap_stream.dict.set("Subtype", "Form");
                doc.add_object(ap_stream)
            };

            let name = format!("FlatAnnot_{}_{}", page_id.0, idx);
            ops.push(Operation::new("q", vec![]));
            ops.push(Operation::new(
                "cm",
                vec![
                    sx.into(),
                    0.0.into(),
                    0.0.into(),
                    sy.into(),
                    tx.into(),
                    ty.into(),
                ],
            ));
            ops.push(Operation::new(
                "Do",
                vec![Object::Name(name.as_bytes().to_vec())],
            ));
            ops.push(Operation::new("Q", vec![]));
            xobj_entries.push((name.into_bytes(), Object::Reference(form_id)));
        }

        if !ops.is_empty() {
            append_isolated_page_content(&mut doc, page_id, ops)?;
            merge_into_page_resources(&mut doc, page_id, b"XObject", xobj_entries)?;
        }

        if let Ok(Object::Dictionary(pdict)) = doc.get_object_mut(page_id) {
            pdict.remove(b"Annots");
        }
    }

    if let Ok(catalog_id) = doc.trailer.get(b"Root").and_then(|o| o.as_reference()) {
        if let Ok(Object::Dictionary(cat)) = doc.get_object_mut(catalog_id) {
            cat.remove(b"AcroForm");
        }
    }

    doc.prune_objects();
    doc.compress();
    save_doc_atomic(&mut doc, output, cancel)?;
    Ok(count)
}
