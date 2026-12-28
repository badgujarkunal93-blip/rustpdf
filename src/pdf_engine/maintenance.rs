use super::*;

/// Update PDF document metadata (/Info dictionary).
#[allow(dead_code)]
pub fn edit_metadata(input: &Path, output: &Path, meta: &PdfMetadata) -> Result<()> {
    edit_metadata_cancellable(input, output, meta, None)
}

pub fn edit_metadata_cancellable(
    input: &Path,
    output: &Path,
    meta: &PdfMetadata,
    cancel: Option<&AtomicBool>,
) -> Result<()> {
    check_cancel(cancel)?;
    let mut doc = load_editable_pdf(input)?;

    let info_dict = dictionary! {
        "Title" => encode_pdf_text(meta.title.as_str()),
        "Author" => encode_pdf_text(meta.author.as_str()),
        "Subject" => encode_pdf_text(meta.subject.as_str()),
        "Keywords" => encode_pdf_text(meta.keywords.as_str()),
        "Creator" => encode_pdf_text(meta.creator.as_str()),
        "Producer" => encode_pdf_text(meta.producer.as_str()),
    };

    let info_id = doc.add_object(info_dict);
    doc.trailer.set("Info", info_id);
    doc.prune_objects();
    doc.compress();
    save_doc_atomic(&mut doc, output, cancel)?;
    Ok(())
}

/// Remove all PDF metadata (/Info, XMP /Metadata, and /PieceInfo) for privacy.
#[allow(dead_code)]
pub fn remove_metadata(input: &Path, output: &Path) -> Result<()> {
    remove_metadata_cancellable(input, output, None)
}

pub fn remove_metadata_cancellable(
    input: &Path,
    output: &Path,
    cancel: Option<&AtomicBool>,
) -> Result<()> {
    check_cancel(cancel)?;
    let mut doc = load_editable_pdf(input)?;
    doc.trailer.remove(b"Info");
    if let Ok(catalog_id) = doc.trailer.get(b"Root").and_then(|o| o.as_reference()) {
        if let Ok(Object::Dictionary(cat)) = doc.get_object_mut(catalog_id) {
            cat.remove(b"Metadata");
            cat.remove(b"PieceInfo");
        }
    }
    let page_ids: Vec<ObjectId> = doc.get_pages().into_values().collect();
    for pid in page_ids {
        if let Ok(Object::Dictionary(pdict)) = doc.get_object_mut(pid) {
            pdict.remove(b"Metadata");
            pdict.remove(b"PieceInfo");
        }
    }
    doc.prune_objects();
    doc.compress();
    save_doc_atomic(&mut doc, output, cancel)?;
    Ok(())
}

/// Repair a PDF by re-parsing (with xref reconstruction fallback), validating `/Pages` tree,
/// pruning broken/orphan objects, and re-serializing cleanly.
#[allow(dead_code)]
pub fn repair_pdf(input: &Path, output: &Path) -> Result<usize> {
    repair_pdf_cancellable(input, output, None)
}

pub fn repair_pdf_cancellable(
    input: &Path,
    output: &Path,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    check_cancel(cancel)?;
    let mut doc = match Document::load(input) {
        Ok(d) => d,
        Err(_) => Document::load_with_options(
            input,
            lopdf::LoadOptions {
                force_reconstruct: true,
                ..Default::default()
            },
        )
        .with_context(|| format!("Failed to repair/load {}", input.display()))?,
    };
    ensure_doc_decrypted(&mut doc)?;

    // Ensure Root Catalog & Pages tree are coherent
    let mut page_ids: Vec<ObjectId> = doc.get_pages().into_values().collect();
    if page_ids.is_empty() {
        page_ids = doc
            .objects
            .iter()
            .filter_map(|(&id, obj)| {
                if obj.type_name().unwrap_or(b"") == b"Page" {
                    Some(id)
                } else {
                    None
                }
            })
            .collect();
    }
    if page_ids.is_empty() {
        bail!("Repair failed: no valid pages found in PDF.");
    }

    // Materialize inherited attrs and verify Pages root if tree was damaged
    for &pid in &page_ids {
        let _ = materialize_page_inherited_attrs(&mut doc, pid);
    }

    let existing_cat_id = doc
        .trailer
        .get(b"Root")
        .and_then(|o| o.as_reference())
        .ok()
        .filter(|&cid| matches!(doc.objects.get(&cid), Some(Object::Dictionary(_))));

    let pages_root_id = doc
        .catalog()
        .ok()
        .and_then(|c| c.get(b"Pages").ok())
        .and_then(|o| o.as_reference().ok())
        .filter(|pid| pid.0 > 0);

    let kids: Vec<Object> = page_ids.iter().map(|&id| Object::Reference(id)).collect();
    if let Some(pid) = pages_root_id {
        for &pid_page in &page_ids {
            if let Ok(Object::Dictionary(pdict)) = doc.get_object_mut(pid_page) {
                pdict.set("Parent", pid);
            }
        }
        if let Ok(Object::Dictionary(pages_dict)) = doc.get_object_mut(pid) {
            pages_dict.set("Type", "Pages");
            pages_dict.set("Kids", kids);
            pages_dict.set("Count", page_ids.len() as u32);
        } else {
            doc.objects.insert(
                pid,
                Object::Dictionary(dictionary! {
                    "Type" => "Pages",
                    "Kids" => kids,
                    "Count" => page_ids.len() as u32,
                }),
            );
            if doc.max_id < pid.0 {
                doc.max_id = pid.0;
            }
        }
    } else {
        let pages_id = doc.new_object_id();
        for &pid_page in &page_ids {
            if let Ok(Object::Dictionary(pdict)) = doc.get_object_mut(pid_page) {
                pdict.set("Parent", pages_id);
            }
        }
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => kids,
                "Count" => page_ids.len() as u32,
            }),
        );
        if let Some(cat_id) = existing_cat_id {
            if let Ok(Object::Dictionary(cat)) = doc.get_object_mut(cat_id) {
                cat.set("Pages", pages_id);
            }
        } else {
            let cat_id = doc.add_object(dictionary! {
                "Type" => "Catalog",
                "Pages" => pages_id,
            });
            doc.trailer.set("Root", cat_id);
        }
    }

    doc.delete_zero_length_streams();
    doc.prune_objects();
    doc.renumber_objects();
    doc.adjust_zero_pages();
    let pages = doc.get_pages().len();
    if pages == 0 {
        bail!("Repair failed: resulting PDF has 0 pages.");
    }
    doc.compress();
    save_doc_atomic(&mut doc, output, cancel)?;
    Ok(pages)
}

/// Web-optimize a PDF using PDF 1.5+ object streams & compressed cross-reference streams.
#[allow(dead_code)]
pub fn web_optimize_pdf(input: &Path, output: &Path) -> Result<(u64, u64)> {
    web_optimize_pdf_cancellable(input, output, None)
}

pub fn web_optimize_pdf_cancellable(
    input: &Path,
    output: &Path,
    cancel: Option<&AtomicBool>,
) -> Result<(u64, u64)> {
    check_cancel(cancel)?;
    let before = fs::metadata(input)?.len();
    let mut doc = load_editable_pdf(input)?;
    doc.prune_objects();
    doc.delete_zero_length_streams();
    doc.renumber_objects();
    doc.compress();
    save_doc_modern_atomic(&mut doc, output, cancel)?;
    let after = fs::metadata(output)?.len();
    Ok((before, after))
}
