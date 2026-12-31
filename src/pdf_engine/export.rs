use super::*;

// PDF to Images & PDF to Text

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageExportFormat {
    Png,
    Jpg,
}

impl ImageExportFormat {
    pub fn ext(self) -> &'static str {
        match self {
            ImageExportFormat::Png => "png",
            ImageExportFormat::Jpg => "jpg",
        }
    }
}

fn rotate_rgba_image(rgba: image::RgbaImage, rotation_delta: i32) -> image::RgbaImage {
    match rotation_delta.rem_euclid(360) {
        90 => image::imageops::rotate90(&rgba),
        180 => image::imageops::rotate180(&rgba),
        270 => image::imageops::rotate270(&rgba),
        _ => rgba,
    }
}

fn encode_exported_page(
    rgba: image::RgbaImage,
    rotation_delta: i32,
    format: ImageExportFormat,
    page_label: usize,
) -> Result<(Vec<u8>, &'static str)> {
    let rotated = rotate_rgba_image(rgba, rotation_delta);
    let mut buf = std::io::Cursor::new(Vec::new());
    match format {
        ImageExportFormat::Png => {
            image::DynamicImage::ImageRgba8(rotated)
                .write_to(&mut buf, image::ImageFormat::Png)
                .map_err(|e| anyhow!("Failed to encode page {}: {}", page_label, e))?;
        }
        ImageExportFormat::Jpg => {
            let rgb = image::DynamicImage::ImageRgba8(rotated).to_rgb8();
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 90);
            enc.encode_image(&rgb)
                .map_err(|e| anyhow!("Failed to encode page {}: {}", page_label, e))?;
        }
    }
    Ok((buf.into_inner(), format.ext()))
}

/// Export selected pages in organizer order, applying each page's extra rotation.
#[cfg(not(target_os = "android"))]
pub fn pdf_pages_to_images_cancellable(
    input: &Path,
    output_dir: &Path,
    transforms: &[PageTransform],
    format: ImageExportFormat,
    dpi: u32,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    check_cancel(cancel)?;
    if transforms.is_empty() {
        bail!("Select at least one page to export.");
    }
    let info = inspect_pdf(input)?;
    if info.is_encrypted {
        bail!("PDF is password-protected. Unlock it first before exporting images.");
    }
    fs::create_dir_all(output_dir)?;

    let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("page");
    let clamped_dpi = dpi.clamp(72, 300);
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let target_width_px = ((8.5_f32 * clamped_dpi as f32).round() as u32).clamp(600, 2600);

    let mut exported = 0usize;
    for t in transforms {
        check_cancel(cancel)?;
        if t.original_page == 0 || t.original_page as usize > info.page_count {
            bail!("Page {} not found", t.original_page);
        }
        let page_idx = t.original_page as usize - 1;
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let result = crate::pdf_preview::render_at_dpi(input, page_idx, clamped_dpi);
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let result = crate::pdf_preview::render_single_pdf_page(input, page_idx, target_width_px);
        let rendered =
            result.map_err(|e| anyhow!("Failed to render page {}: {}", page_idx + 1, e))?;
        let rgba = image::RgbaImage::from_raw(
            rendered.width as u32,
            rendered.height as u32,
            rendered.rgba,
        )
        .ok_or_else(|| anyhow!("Invalid image buffer for page {}", page_idx + 1))?;
        let (bytes, ext) = encode_exported_page(rgba, t.rotation_delta, format, page_idx + 1)?;
        let out_stem = format!("{}_page_{:03}", stem, t.original_page);
        let out_path = unique_file_path(output_dir, &out_stem, ext);
        write_bytes_atomic(&out_path, &bytes, cancel)?;
        exported += 1;
    }
    Ok(exported)
}

/// Export every page of a PDF to PNG or JPG images in `output_dir` at the given DPI.
#[cfg(not(target_os = "android"))]
pub fn pdf_to_images_cancellable(
    input: &Path,
    output_dir: &Path,
    format: ImageExportFormat,
    dpi: u32,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    check_cancel(cancel)?;
    let info = inspect_pdf(input)?;
    if info.is_encrypted {
        bail!("PDF is password-protected. Unlock it first before exporting images.");
    }
    if info.page_count == 0 {
        bail!("PDF has no pages to export.");
    }
    fs::create_dir_all(output_dir)?;

    let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("page");
    let clamped_dpi = dpi.clamp(72, 300);
    // Estimate pixel width from standard Letter width (8.5") scaled by DPI
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let target_width_px = ((8.5_f32 * clamped_dpi as f32).round() as u32).clamp(600, 2600);

    let mut exported = 0usize;
    for page_idx in 0..info.page_count {
        check_cancel(cancel)?;
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let result = crate::pdf_preview::render_at_dpi(input, page_idx, clamped_dpi);
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let result = crate::pdf_preview::render_single_pdf_page(input, page_idx, target_width_px);
        let rendered =
            result.map_err(|e| anyhow!("Failed to render page {}: {}", page_idx + 1, e))?;
        let out_stem = format!("{}_page_{:03}", stem, page_idx + 1);
        let out_path = unique_file_path(output_dir, &out_stem, format.ext());
        let rgba = image::RgbaImage::from_raw(
            rendered.width as u32,
            rendered.height as u32,
            rendered.rgba,
        )
        .ok_or_else(|| anyhow!("Invalid image buffer for page {}", page_idx + 1))?;

        save_with_writer(&out_path, cancel, |w| {
            match format {
                ImageExportFormat::Png => {
                    let mut buf = std::io::Cursor::new(Vec::new());
                    image::DynamicImage::ImageRgba8(rgba)
                        .write_to(&mut buf, image::ImageFormat::Png)
                        .map_err(|e| anyhow!("Failed to encode page {}: {}", page_idx + 1, e))?;
                    use std::io::Write;
                    w.write_all(&buf.into_inner())?;
                }
                ImageExportFormat::Jpg => {
                    let rgb = image::DynamicImage::ImageRgba8(rgba).to_rgb8();
                    let mut buf = std::io::Cursor::new(Vec::new());
                    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 90);
                    enc.encode_image(&rgb)
                        .map_err(|e| anyhow!("Failed to encode page {}: {}", page_idx + 1, e))?;
                    use std::io::Write;
                    w.write_all(&buf.into_inner())?;
                }
            }
            Ok(())
        })?;
        exported += 1;
    }
    Ok(exported)
}

/// Extract text from selected pages in organizer order into a `.txt` file.
pub fn pdf_pages_to_text_cancellable(
    input: &Path,
    output_txt: &Path,
    transforms: &[PageTransform],
    cancel: Option<&AtomicBool>,
) -> Result<(usize, usize)> {
    check_cancel(cancel)?;
    if transforms.is_empty() {
        bail!("Select at least one page to extract text from.");
    }
    write_text_pages(
        load_editable_pdf(input)?,
        output_txt,
        Some(transforms),
        cancel,
    )
}

/// Extract text from every page of a PDF and write atomically to a `.txt` file.
pub fn pdf_to_text_cancellable(
    input: &Path,
    output_txt: &Path,
    cancel: Option<&AtomicBool>,
) -> Result<(usize, usize)> {
    check_cancel(cancel)?;
    write_text_pages(load_editable_pdf(input)?, output_txt, None, cancel)
}

fn write_text_pages(
    mut doc: Document,
    output: &Path,
    selection: Option<&[PageTransform]>,
    cancel: Option<&AtomicBool>,
) -> Result<(usize, usize)> {
    use std::io::Write;
    let mut pages = Vec::new();
    for id in doc.page_iter() {
        check_cancel(cancel)?;
        pages.push(id);
    }
    if pages.is_empty() {
        bail!("PDF has no pages.");
    }
    // lopdf rebuilds the entire page index on each extract_text call. Present
    // one page at a time in this private, never-saved document. Keep each
    // original Parent chain intact so inherited fonts remain resolvable.
    let root = doc.catalog()?.get(b"Pages")?.as_reference()?;
    let total = selection.map_or(pages.len(), <[_]>::len);
    doc.get_dictionary_mut(root)?.set("Count", 1);
    let mut chars = 0;
    save_with_writer(output, cancel, |writer| {
        for index in 0..total {
            check_cancel(cancel)?;
            let page = selection.map_or((index + 1) as u32, |items| items[index].original_page);
            if page == 0 || page as usize > pages.len() {
                bail!("Page {} not found", page);
            }
            let tree = doc.get_dictionary_mut(root)?;
            tree.set("Kids", vec![Object::Reference(pages[page as usize - 1])]);
            let text = match doc.extract_text_with_limit(&[1], lopdf::DEFAULT_MAX_DECOMPRESSED_SIZE)
            {
                Ok(text) => text,
                // Preserve whole-document recovery for unreadable pages, but never
                // report a successful export after hitting the resource limit.
                Err(lopdf::Error::Decompress(lopdf::DecompressError::MemoryLimitExceeded {
                    ..
                })) => bail!("Page {page} exceeds the text extraction memory limit"),
                Err(_) if selection.is_none() => String::new(),
                Err(err) => bail!("Failed to extract text from page {page}: {err}"),
            };
            let trimmed = text.trim();
            write!(writer, "=== Page {page} ===\n{trimmed}\n\n")?;
            chars += trimmed.chars().count();
        }
        Ok(())
    })?;
    Ok((total, chars))
}
