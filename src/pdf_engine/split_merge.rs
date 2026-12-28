use super::*;

/// Merge multiple PDFs in order into a single output PDF.
#[allow(dead_code)]
pub fn merge_pdfs(inputs: &[PathBuf], output: &Path) -> Result<usize> {
    merge_pdfs_cancellable(inputs, output, None)
}

pub fn merge_pdfs_cancellable(
    inputs: &[PathBuf],
    output: &Path,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    if inputs.is_empty() {
        bail!("Select at least one PDF file to merge.");
    }
    check_cancel(cancel)?;

    let mut docs = Vec::with_capacity(inputs.len());
    for p in inputs {
        check_cancel(cancel)?;
        let mut d = load_editable_pdf(p)?;
        // Materialize inherited page attributes per input doc before reparenting
        let page_ids: Vec<ObjectId> = d.get_pages().into_values().collect();
        if page_ids.is_empty() {
            bail!("PDF '{}' has no pages to merge.", p.display());
        }
        for pid in page_ids {
            materialize_page_inherited_attrs(&mut d, pid)?;
        }
        docs.push(d);
    }

    let mut next_id = 1u32;
    let mut ordered_page_ids: Vec<ObjectId> = Vec::new();
    let mut merged = Document::with_version("1.5");
    let mut catalog_template: Option<Dictionary> = None;

    for mut doc in docs {
        check_cancel(cancel)?;
        doc.renumber_objects_with(next_id);
        let max_seen = doc
            .objects
            .keys()
            .map(|id| id.0)
            .max()
            .unwrap_or(0)
            .max(doc.max_id);
        next_id = max_seen + 1;

        if catalog_template.is_none() {
            if let Ok(cat) = doc.catalog() {
                catalog_template = Some(cat.clone());
            }
        }

        // Preserve strict page order via get_pages() (BTreeMap keyed by 1-based page number)
        for (_, page_id) in doc.get_pages() {
            ordered_page_ids.push(page_id);
        }

        for (id, obj) in doc.objects {
            // Skip container/nav objects that will be rebuilt cleanly for merged doc
            let typ = obj.type_name().unwrap_or(b"");
            if matches!(
                typ,
                b"Catalog"
                    | b"Pages"
                    | b"Outlines"
                    | b"Outline"
                    | b"ObjStm"
                    | b"XRef"
                    | b"Linearized"
            ) {
                continue;
            }
            merged.objects.insert(id, obj);
        }
    }

    let total_pages = ordered_page_ids.len();
    if total_pages == 0 {
        bail!("No pages found across input PDFs.");
    }

    merged.max_id = merged.objects.keys().map(|id| id.0).max().unwrap_or(0);
    let pages_id = merged.new_object_id();

    let mut kids: Vec<Object> = Vec::with_capacity(total_pages);
    for page_id in &ordered_page_ids {
        if let Ok(Object::Dictionary(dict)) = merged.get_object_mut(*page_id) {
            dict.set("Parent", pages_id);
        }
        kids.push(Object::Reference(*page_id));
    }

    merged.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Count" => total_pages as u32,
            "Kids" => kids,
        }),
    );

    let mut catalog = catalog_template.unwrap_or_else(|| dictionary! { "Type" => "Catalog" });
    catalog.set("Type", "Catalog");
    catalog.set("Pages", pages_id);
    catalog.remove(b"Outlines");
    catalog.remove(b"AcroForm");
    catalog.remove(b"StructTreeRoot");
    catalog.remove(b"PageLabels");
    let catalog_id = merged.add_object(Object::Dictionary(catalog));

    merged.trailer.set("Root", catalog_id);
    merged.prune_objects();
    merged.renumber_objects();
    merged.adjust_zero_pages();
    merged.compress();
    save_doc_atomic(&mut merged, output, cancel)?;

    Ok(total_pages)
}

/// Extract selected pages into a single PDF, or burst every page into individual PDFs.
#[allow(dead_code)]
pub fn split_pdf(
    input: &Path,
    range_expr: &str,
    burst_all: bool,
    output_path_or_dir: &Path,
) -> Result<usize> {
    split_pdf_cancellable(input, range_expr, burst_all, output_path_or_dir, None)
}

pub fn split_pdf_cancellable(
    input: &Path,
    range_expr: &str,
    burst_all: bool,
    output_path_or_dir: &Path,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    check_cancel(cancel)?;
    let mut base_doc = load_editable_pdf(input)?;
    let pages = base_doc.get_pages();
    let total_pages = pages.len() as u32;
    if total_pages == 0 {
        bail!("PDF has no pages");
    }

    if burst_all {
        fs::create_dir_all(output_path_or_dir)?;
        let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("page");

        // Materialize inherited attrs once before bursting so every single-page doc is self-contained
        for &pid in pages.values() {
            materialize_page_inherited_attrs(&mut base_doc, pid)?;
        }

        for p in 1..=total_pages {
            check_cancel(cancel)?;
            let mut doc = base_doc.clone();
            let to_delete: Vec<u32> = (1..=total_pages).filter(|&x| x != p).collect();
            doc.delete_pages(&to_delete);
            doc.prune_objects();
            doc.renumber_objects();
            doc.compress();
            let out_stem = format!("{}_page_{:03}", stem, p);
            let out_file = unique_file_path(output_path_or_dir, &out_stem, "pdf");
            save_doc_atomic(&mut doc, &out_file, cancel)?;
        }
        Ok(total_pages as usize)
    } else {
        let keep = parse_page_ranges(range_expr, total_pages)?;
        let keep_set: HashSet<u32> = keep.iter().copied().collect();
        let to_delete: Vec<u32> = (1..=total_pages)
            .filter(|p| !keep_set.contains(p))
            .collect();
        base_doc.delete_pages(&to_delete);
        base_doc.prune_objects();
        base_doc.renumber_objects();
        base_doc.compress();
        save_doc_atomic(&mut base_doc, output_path_or_dir, cancel)?;
        Ok(keep.len())
    }
}

// Split PDF (Ranges, Burst, Every N, By Size, By Bookmarks)

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum SplitMode {
    Ranges(String),
    BurstAll,
    EveryN(u32),
    BySizeKb(u64),
    ByBookmarks,
}

fn save_page_subset(
    base_doc: &Document,
    total_pages: u32,
    keep_pages: &[u32],
    out_file: &Path,
    cancel: Option<&AtomicBool>,
) -> Result<()> {
    let keep_set: HashSet<u32> = keep_pages.iter().copied().collect();
    let mut doc = base_doc.clone();
    let to_delete: Vec<u32> = (1..=total_pages)
        .filter(|p| !keep_set.contains(p))
        .collect();
    doc.delete_pages(&to_delete);
    doc.prune_objects();
    doc.renumber_objects();
    doc.compress();
    save_doc_atomic(&mut doc, out_file, cancel)
}

pub fn split_pdf_advanced_cancellable(
    input: &Path,
    mode: SplitMode,
    output_path_or_dir: &Path,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    match mode {
        SplitMode::Ranges(expr) => {
            split_pdf_cancellable(input, &expr, false, output_path_or_dir, cancel)
        }
        SplitMode::BurstAll => split_pdf_cancellable(input, "", true, output_path_or_dir, cancel),
        SplitMode::EveryN(n) => {
            let chunk = n.max(1);
            check_cancel(cancel)?;
            let mut base_doc = load_editable_pdf(input)?;
            let pages = base_doc.get_pages();
            let total = pages.len() as u32;
            if total == 0 {
                bail!("PDF has no pages.");
            }
            for &pid in pages.values() {
                materialize_page_inherited_attrs(&mut base_doc, pid)?;
            }
            fs::create_dir_all(output_path_or_dir)?;
            let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("part");
            let mut parts = 0usize;
            let mut start = 1u32;
            while start <= total {
                check_cancel(cancel)?;
                let end = (start + chunk - 1).min(total);
                let keep: Vec<u32> = (start..=end).collect();
                parts += 1;
                let out_stem = format!("{}_part_{:03}_p{}-{}", stem, parts, start, end);
                let out_file = unique_file_path(output_path_or_dir, &out_stem, "pdf");
                save_page_subset(&base_doc, total, &keep, &out_file, cancel)?;
                start = end + 1;
            }
            Ok(parts)
        }
        SplitMode::BySizeKb(max_kb) => {
            let max_bytes = max_kb.max(32).saturating_mul(1024);
            check_cancel(cancel)?;
            let total_file_bytes = fs::metadata(input)?.len();
            let mut base_doc = load_editable_pdf(input)?;
            let pages = base_doc.get_pages();
            let total = pages.len() as u32;
            if total == 0 {
                bail!("PDF has no pages.");
            }
            for &pid in pages.values() {
                materialize_page_inherited_attrs(&mut base_doc, pid)?;
            }
            fs::create_dir_all(output_path_or_dir)?;
            let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("part");
            let est_per_page = (total_file_bytes / (total as u64)).max(1);
            let pages_per_part = (max_bytes / est_per_page).max(1) as u32;
            let mut parts = 0usize;
            let mut start = 1u32;
            while start <= total {
                check_cancel(cancel)?;
                let end = (start + pages_per_part - 1).min(total);
                let keep: Vec<u32> = (start..=end).collect();
                parts += 1;
                let out_stem = format!("{}_size_{:03}", stem, parts);
                let out_file = unique_file_path(output_path_or_dir, &out_stem, "pdf");
                save_page_subset(&base_doc, total, &keep, &out_file, cancel)?;
                start = end + 1;
            }
            Ok(parts)
        }
        SplitMode::ByBookmarks => {
            check_cancel(cancel)?;
            let info = inspect_pdf(input)?;
            // Flatten the bookmarks tree to get all page numbers
            let flat_bookmarks = flatten_bookmarks(&info.bookmarks);
            if flat_bookmarks.is_empty() {
                bail!("This PDF has no bookmarks/outlines to split by.");
            }
            let total = info.page_count as u32;
            let mut starts: Vec<u32> = flat_bookmarks
                .iter()
                .map(|(_, p)| (*p).clamp(1, total))
                .collect();
            starts.sort_unstable();
            starts.dedup();
            if starts.first().copied() != Some(1) {
                starts.insert(0, 1);
            }
            let mut base_doc = load_editable_pdf(input)?;
            let pages = base_doc.get_pages();
            for &pid in pages.values() {
                materialize_page_inherited_attrs(&mut base_doc, pid)?;
            }
            fs::create_dir_all(output_path_or_dir)?;
            let stem = input
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("chapter");
            let mut parts = 0usize;
            for (i, &start) in starts.iter().enumerate() {
                check_cancel(cancel)?;
                let end = starts
                    .get(i + 1)
                    .map(|s| s.saturating_sub(1))
                    .unwrap_or(total);
                if end < start {
                    continue;
                }
                let keep: Vec<u32> = (start..=end).collect();
                parts += 1;
                let out_stem = format!("{}_bm_{:03}_p{}-{}", stem, parts, start, end);
                let out_file = unique_file_path(output_path_or_dir, &out_stem, "pdf");
                save_page_subset(&base_doc, total, &keep, &out_file, cancel)?;
            }
            Ok(parts)
        }
    }
}

// Merge PDF with per-file page ranges

pub fn merge_pdfs_with_ranges_cancellable(
    inputs: &[(PathBuf, String)],
    output: &Path,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    if inputs.is_empty() {
        bail!("Select at least one PDF file to merge.");
    }
    let all_empty = inputs.iter().all(|(_, r)| r.trim().is_empty());
    if all_empty {
        let paths: Vec<PathBuf> = inputs.iter().map(|(p, _)| p.clone()).collect();
        return merge_pdfs_cancellable(&paths, output, cancel);
    }

    check_cancel(cancel)?;
    let mut temp_files: Vec<PathBuf> = Vec::new();
    let mut resolved_inputs: Vec<PathBuf> = Vec::with_capacity(inputs.len());
    let res = (|| -> Result<usize> {
        for (idx, (path, range_expr)) in inputs.iter().enumerate() {
            check_cancel(cancel)?;
            if range_expr.trim().is_empty() {
                resolved_inputs.push(path.clone());
            } else {
                #[cfg(target_os = "android")]
                let temp_dir = output
                    .parent()
                    .context("Missing output directory")?
                    .to_owned();
                #[cfg(not(target_os = "android"))]
                let temp_dir = std::env::temp_dir();
                let tmp = temp_dir.join(format!(
                    "rustpdf_merge_sub_{}_{}.pdf",
                    TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed),
                    idx
                ));
                split_pdf_cancellable(path, range_expr, false, &tmp, cancel)?;
                temp_files.push(tmp.clone());
                resolved_inputs.push(tmp);
            }
        }
        merge_pdfs_cancellable(&resolved_inputs, output, cancel)
    })();

    for t in temp_files {
        let _ = fs::remove_file(t);
    }
    res
}
