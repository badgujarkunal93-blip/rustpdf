use super::*;

fn apply_transform_pages(doc: &mut Document, transforms: &[PageTransform]) -> Result<usize> {
    if transforms.is_empty() {
        bail!("Cannot export an empty document (at least 1 page required).");
    }

    let orig_pages = doc.get_pages();
    // Validate and materialize inherited attributes before modifying parent/reordering
    let mut unique_pages = HashSet::new();
    for t in transforms {
        let &pid = orig_pages
            .get(&t.original_page)
            .ok_or_else(|| anyhow!("Page {} not found", t.original_page))?;
        if unique_pages.insert(pid) {
            materialize_page_inherited_attrs(doc, pid)?;
        }
    }

    let mut used_ids: HashSet<ObjectId> = HashSet::new();
    let mut new_kids: Vec<Object> = Vec::with_capacity(transforms.len());

    for t in transforms {
        let base_pid = orig_pages[&t.original_page];
        let target_pid = if used_ids.insert(base_pid) {
            base_pid
        } else {
            // Clone page dictionary when duplicated so rotations never overwrite each other
            let cloned_dict = doc.get_dictionary(base_pid)?.clone();
            doc.add_object(Object::Dictionary(cloned_dict))
        };

        new_kids.push(Object::Reference(target_pid));
    }

    // Clone every duplicate before rotating the original. Each delta is relative
    // to the source page, even when the first occurrence is already rotated.
    for (kid, t) in new_kids.iter().zip(transforms) {
        if t.rotation_delta % 360 != 0 {
            let target_pid = kid.as_reference()?;
            let current_rot = doc
                .get_dictionary(target_pid)?
                .get(b"Rotate")
                .ok()
                .and_then(|o| obj_as_i32(doc, o))
                .unwrap_or(0);
            let updated = ((current_rot + t.rotation_delta) % 360 + 360) % 360;
            if let Ok(Object::Dictionary(dict)) = doc.get_object_mut(target_pid) {
                dict.set("Rotate", updated);
            }
        }
    }

    let catalog_id = doc.trailer.get(b"Root")?.as_reference()?;
    let pages_id = doc
        .get_object(catalog_id)?
        .as_dict()?
        .get(b"Pages")?
        .as_reference()?;

    for kid in &new_kids {
        if let Ok(pid) = kid.as_reference() {
            if let Ok(Object::Dictionary(pdict)) = doc.get_object_mut(pid) {
                pdict.set("Parent", pages_id);
            }
        }
    }

    if let Ok(Object::Dictionary(pages_dict)) = doc.get_object_mut(pages_id) {
        pages_dict.set("Kids", new_kids.clone());
        pages_dict.set("Count", new_kids.len() as u32);
    }

    doc.prune_objects();
    doc.renumber_objects();
    doc.compress();
    Ok(new_kids.len())
}

/// Rotate, reorder, and/or delete pages according to `transforms`.
#[allow(dead_code)]
pub fn transform_pages(input: &Path, output: &Path, transforms: &[PageTransform]) -> Result<usize> {
    transform_pages_cancellable(input, output, transforms, None)
}

pub fn transform_pages_cancellable(
    input: &Path,
    output: &Path,
    transforms: &[PageTransform],
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    if transforms.is_empty() {
        bail!("Cannot export an empty document (at least 1 page required).");
    }
    check_cancel(cancel)?;
    let mut doc = load_editable_pdf(input)?;
    let count = apply_transform_pages(&mut doc, transforms)?;
    save_doc_atomic(&mut doc, output, cancel)?;
    Ok(count)
}

/// Bulk rotate selected pages (or all pages if `range_expr` is empty).
#[allow(dead_code)]
pub fn rotate_pages_bulk(
    input: &Path,
    output: &Path,
    range_expr: &str,
    angle_deg: i32,
) -> Result<usize> {
    rotate_pages_bulk_cancellable(input, output, range_expr, angle_deg, None)
}

pub fn rotate_pages_bulk_cancellable(
    input: &Path,
    output: &Path,
    range_expr: &str,
    angle_deg: i32,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    check_cancel(cancel)?;
    let mut doc = load_editable_pdf(input)?;
    let total = doc.get_pages().len() as u32;
    let selected: HashSet<u32> = parse_page_ranges(range_expr, total)?.into_iter().collect();
    let transforms: Vec<PageTransform> = (1..=total)
        .map(|p| PageTransform {
            original_page: p,
            rotation_delta: if selected.contains(&p) { angle_deg } else { 0 },
        })
        .collect();
    apply_transform_pages(&mut doc, &transforms)?;
    save_doc_atomic(&mut doc, output, cancel)?;
    Ok(selected.len())
}

/// Remove specific page ranges from a PDF.
#[allow(dead_code)]
pub fn remove_pages(input: &Path, output: &Path, range_expr: &str) -> Result<usize> {
    remove_pages_cancellable(input, output, range_expr, None)
}

pub fn remove_pages_cancellable(
    input: &Path,
    output: &Path,
    range_expr: &str,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    check_cancel(cancel)?;
    let mut doc = load_editable_pdf(input)?;
    let total = doc.get_pages().len() as u32;
    let to_remove = validate_remove_ranges(range_expr, total)?;
    doc.delete_pages(&to_remove);
    doc.prune_objects();
    doc.renumber_objects();
    doc.compress();
    save_doc_atomic(&mut doc, output, cancel)?;
    Ok(to_remove.len())
}

/// Sort pages by Reverse, Odd-first, or Even-first.
#[allow(dead_code)]
pub fn sort_pages_mode(input: &Path, output: &Path, mode: SortMode) -> Result<usize> {
    sort_pages_mode_cancellable(input, output, mode, None)
}

pub fn sort_pages_mode_cancellable(
    input: &Path,
    output: &Path,
    mode: SortMode,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    check_cancel(cancel)?;
    let mut doc = load_editable_pdf(input)?;
    let total = doc.get_pages().len() as u32;
    if total == 0 {
        bail!("PDF has no pages");
    }
    let order: Vec<u32> = match mode {
        SortMode::Reverse => (1..=total).rev().collect(),
        SortMode::OddFirst => (1..=total)
            .filter(|p| p % 2 == 1)
            .chain((1..=total).filter(|p| p % 2 == 0))
            .collect(),
        SortMode::EvenFirst => (1..=total)
            .filter(|p| p % 2 == 0)
            .chain((1..=total).filter(|p| p % 2 == 1))
            .collect(),
    };
    let transforms: Vec<PageTransform> = order
        .into_iter()
        .map(|p| PageTransform {
            original_page: p,
            rotation_delta: 0,
        })
        .collect();
    let count = apply_transform_pages(&mut doc, &transforms)?;
    save_doc_atomic(&mut doc, output, cancel)?;
    Ok(count)
}

/// Crop margins (in visual points) from all pages.
#[allow(dead_code)]
pub fn crop_pdf(
    input: &Path,
    output: &Path,
    top_pt: f32,
    right_pt: f32,
    bottom_pt: f32,
    left_pt: f32,
) -> Result<usize> {
    crop_pdf_cancellable(input, output, top_pt, right_pt, bottom_pt, left_pt, None)
}

pub fn crop_pdf_cancellable(
    input: &Path,
    output: &Path,
    top_pt: f32,
    right_pt: f32,
    bottom_pt: f32,
    left_pt: f32,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    check_cancel(cancel)?;
    let top = top_pt.max(0.0);
    let right = right_pt.max(0.0);
    let bottom = bottom_pt.max(0.0);
    let left = left_pt.max(0.0);

    let mut doc = load_editable_pdf(input)?;
    let pages = doc.get_pages();
    let count = pages.len();

    for (page_num, page_id) in pages {
        check_cancel(cancel)?;
        let geom = get_page_geometry(&doc, page_id).unwrap_or(PageGeometry {
            x0: 0.0,
            y0: 0.0,
            x1: 595.28,
            y1: 841.89,
            raw_w: 595.28,
            raw_h: 841.89,
            rotate: 0,
        });

        // Map visual top/right/bottom/left margins into raw PDF coordinates according to /Rotate
        let (c_left, c_right, c_bottom, c_top) = match geom.rotate {
            90 => (top, bottom, left, right),
            180 => (right, left, top, bottom),
            270 => (bottom, top, right, left),
            _ => (left, right, bottom, top),
        };

        let nx0 = geom.x0 + c_left;
        let nx1 = geom.x1 - c_right;
        let ny0 = geom.y0 + c_bottom;
        let ny1 = geom.y1 - c_top;
        if (nx1 - nx0) <= 20.0 || (ny1 - ny0) <= 20.0 {
            bail!(
                "Crop margins are too large for page {} (resulting size must exceed 20x20 pt).",
                page_num
            );
        }

        if let Ok(Object::Dictionary(dict)) = doc.get_object_mut(page_id) {
            dict.set(
                "CropBox",
                vec![nx0.into(), ny0.into(), nx1.into(), ny1.into()],
            );
            dict.set(
                "MediaBox",
                vec![nx0.into(), ny0.into(), nx1.into(), ny1.into()],
            );
            if geom.rotate != 0 && !dict.has(b"Rotate") {
                dict.set("Rotate", geom.rotate);
            }
        }
    }
    doc.compress();
    save_doc_atomic(&mut doc, output, cancel)?;
    Ok(count)
}

/// Resize all pages to a standard page size (A4, Letter) or scale content to fit.
#[allow(dead_code)]
pub fn resize_pdf_pages(input: &Path, output: &Path, preset: PageSizePreset) -> Result<usize> {
    resize_pdf_pages_cancellable(input, output, preset, None)
}

pub fn resize_pdf_pages_cancellable(
    input: &Path,
    output: &Path,
    preset: PageSizePreset,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    check_cancel(cancel)?;
    let (target_w, target_h) = match preset {
        PageSizePreset::A4 => (595.28_f32, 841.89_f32),
        PageSizePreset::Letter | PageSizePreset::FitToImage => (612.0_f32, 792.0_f32),
    };
    let mut doc = load_editable_pdf(input)?;
    let pages = doc.get_pages();
    let count = pages.len();

    for (_, page_id) in pages {
        check_cancel(cancel)?;
        let geom = get_page_geometry(&doc, page_id).unwrap_or(PageGeometry {
            x0: 0.0,
            y0: 0.0,
            x1: target_w,
            y1: target_h,
            raw_w: target_w,
            raw_h: target_h,
            rotate: 0,
        });
        let (vis_w, vis_h) = geom.visual_size();
        let scale = (target_w / vis_w).min(target_h / vis_h);
        let dx = (target_w - vis_w * scale) * 0.5;
        let dy = (target_h - vis_h * scale) * 0.5;

        // First normalize origin + /Rotate into [0..vis_w, 0..vis_h], then scale and center
        let ctm = mul_ctm(pdf_to_visual_ctm(geom), [scale, 0.0, 0.0, scale, dx, dy]);

        wrap_page_content_with_prefix(&mut doc, page_id, vec![ctm_to_ops(ctm)])?;
        if let Ok(Object::Dictionary(dict)) = doc.get_object_mut(page_id) {
            dict.set(
                "MediaBox",
                vec![0.0.into(), 0.0.into(), target_w.into(), target_h.into()],
            );
            dict.remove(b"CropBox");
            dict.set("Rotate", 0);
        }
    }
    doc.compress();
    save_doc_atomic(&mut doc, output, cancel)?;
    Ok(count)
}

/// Arrange 2 or 4 pages per sheet (N-up).
#[allow(dead_code)]
pub fn pages_per_sheet(input: &Path, output: &Path, n_up: u8) -> Result<usize> {
    pages_per_sheet_cancellable(input, output, n_up, None)
}

pub fn pages_per_sheet_cancellable(
    input: &Path,
    output: &Path,
    n_up: u8,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    check_cancel(cancel)?;
    let n_up = if n_up >= 4 { 4 } else { 2 };
    let src = load_editable_pdf(input)?;
    let src_pages = src.get_pages();
    if src_pages.is_empty() {
        bail!("PDF has no pages.");
    }

    let mut out = src.clone();
    let mut xobj_ids = Vec::with_capacity(src_pages.len());
    let mut page_sizes = Vec::with_capacity(src_pages.len());

    for page_id in src_pages.values() {
        check_cancel(cancel)?;
        let geom = get_page_geometry(&src, *page_id).unwrap_or(PageGeometry {
            x0: 0.0,
            y0: 0.0,
            x1: 595.28,
            y1: 841.89,
            raw_w: 595.28,
            raw_h: 841.89,
            rotate: 0,
        });
        let (vis_w, vis_h) = geom.visual_size();
        page_sizes.push((vis_w, vis_h));

        let content_bytes =
            src.get_page_content_with_limit(*page_id, lopdf::DEFAULT_MAX_DECOMPRESSED_SIZE)?;
        let res = resolve_resources_chain(&src, *page_id);
        let mat = pdf_to_visual_ctm(geom);
        let form = Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Form",
                "BBox" => vec![geom.x0.into(), geom.y0.into(), geom.x1.into(), geom.y1.into()],
                "Matrix" => vec![
                    mat[0].into(),
                    mat[1].into(),
                    mat[2].into(),
                    mat[3].into(),
                    mat[4].into(),
                    mat[5].into(),
                ],
                "Resources" => Object::Dictionary(res),
            },
            content_bytes,
        );
        xobj_ids.push(out.add_object(form));
    }

    let (sheet_w, sheet_h, cols, rows) = if n_up == 2 {
        (841.89_f32, 595.28_f32, 2usize, 1usize)
    } else {
        (595.28_f32, 841.89_f32, 2usize, 2usize)
    };
    let cell_w = sheet_w / cols as f32;
    let cell_h = sheet_h / rows as f32;

    let pages_id = out
        .get_object(out.trailer.get(b"Root")?.as_reference()?)?
        .as_dict()?
        .get(b"Pages")?
        .as_reference()?;

    let mut new_kids = Vec::new();
    for (sheet_idx, items) in xobj_ids.chunks(n_up as usize).enumerate() {
        check_cancel(cancel)?;
        let mut ops = Vec::new();
        let mut xobj_dict = Dictionary::new();

        for (slot, &xid) in items.iter().enumerate() {
            let global_idx = sheet_idx * (n_up as usize) + slot;
            let (pw, ph) = page_sizes[global_idx];
            let col = slot % cols;
            let row = rows - 1 - (slot / cols);
            let scale = ((cell_w - 16.0) / pw).min((cell_h - 16.0) / ph);
            let draw_w = pw * scale;
            let draw_h = ph * scale;
            let x = col as f32 * cell_w + (cell_w - draw_w) * 0.5;
            let y = row as f32 * cell_h + (cell_h - draw_h) * 0.5;

            let name = format!("P{}", slot);
            xobj_dict.set(name.as_str(), xid);
            ops.push(Operation::new("q", vec![]));
            ops.push(Operation::new(
                "cm",
                vec![
                    scale.into(),
                    0.0.into(),
                    0.0.into(),
                    scale.into(),
                    x.into(),
                    y.into(),
                ],
            ));
            ops.push(Operation::new("Do", vec![Object::Name(name.into_bytes())]));
            ops.push(Operation::new("Q", vec![]));
        }

        let content_id = out.add_object(Stream::new(
            dictionary! {},
            Content { operations: ops }.encode()?,
        ));
        let page_id = out.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.0.into(), 0.0.into(), sheet_w.into(), sheet_h.into()],
            "Resources" => dictionary! { "XObject" => xobj_dict },
            "Contents" => content_id,
        });
        new_kids.push(Object::Reference(page_id));
    }

    let sheet_count = new_kids.len();
    if let Ok(Object::Dictionary(pdict)) = out.get_object_mut(pages_id) {
        pdict.set("Kids", new_kids);
        pdict.set("Count", sheet_count as u32);
    }
    out.prune_objects();
    out.renumber_objects();
    out.compress();
    save_doc_atomic(&mut out, output, cancel)?;
    Ok(sheet_count)
}
