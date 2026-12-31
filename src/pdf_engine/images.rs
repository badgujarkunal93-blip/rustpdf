use super::*;

pub(crate) fn load_image_with_exif_orientation(path: &Path) -> Result<DynamicImage> {
    let reader = ImageReader::open(path)
        .with_context(|| format!("Failed to open image {}", path.display()))?
        .with_guessed_format()
        .with_context(|| format!("Failed to detect format for {}", path.display()))?;
    let mut decoder = reader
        .into_decoder()
        .with_context(|| format!("Failed to decode image {}", path.display()))?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut dyn_img = DynamicImage::from_decoder(decoder)
        .with_context(|| format!("Failed to read pixels from {}", path.display()))?;
    dyn_img.apply_orientation(orientation);
    Ok(dyn_img)
}

/// Embed an image into `doc` as an Image XObject, preserving transparency cleanly via `/SMask`
/// (with white background replacement on fully transparent pixels so edges stay crisp).
pub(super) fn add_image_xobject_to_doc(
    doc: &mut Document,
    dyn_img: &DynamicImage,
) -> Result<(ObjectId, u32, u32)> {
    let (w_px, h_px) = dyn_img.dimensions();
    if w_px == 0 || h_px == 0 {
        bail!("Image has invalid 0x0 dimensions.");
    }

    let has_alpha_channel = dyn_img.color().has_alpha();
    if has_alpha_channel {
        let rgba = dyn_img.to_rgba8();
        let raw = rgba.as_raw();
        let mut any_transparent = false;
        let mut rgb_bytes = Vec::with_capacity((w_px as usize) * (h_px as usize) * 3);
        let mut alpha_bytes = Vec::with_capacity((w_px as usize) * (h_px as usize));

        for px in raw.as_chunks::<4>().0 {
            let (r, g, b, a) = (px[0], px[1], px[2], px[3]);
            if a < 255 {
                any_transparent = true;
            }
            if a == 0 {
                // Keep transparent RGB white to avoid dark haloing on JPEG/interpolation
                rgb_bytes.extend_from_slice(&[255, 255, 255]);
            } else {
                rgb_bytes.extend_from_slice(&[r, g, b]);
            }
            alpha_bytes.push(a);
        }

        let mut jpeg_buf = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg_buf, 92);
        encoder.encode(&rgb_bytes, w_px, h_px, image::ExtendedColorType::Rgb8)?;

        let mut img_dict = dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => w_px as i64,
            "Height" => h_px as i64,
            "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8,
            "Filter" => "DCTDecode",
        };

        if any_transparent {
            let mut smask_stream = Stream::new(
                dictionary! {
                    "Type" => "XObject",
                    "Subtype" => "Image",
                    "Width" => w_px as i64,
                    "Height" => h_px as i64,
                    "ColorSpace" => "DeviceGray",
                    "BitsPerComponent" => 8,
                },
                alpha_bytes,
            );
            let _ = smask_stream.compress();
            let smask_id = doc.add_object(smask_stream);
            img_dict.set("SMask", smask_id);
        }

        let img_id = doc.add_object(Stream::new(img_dict, jpeg_buf));
        return Ok((img_id, w_px, h_px));
    }

    let rgb = dyn_img.to_rgb8();
    let mut jpeg_buf = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg_buf, 90);
    encoder.encode(rgb.as_raw(), w_px, h_px, image::ExtendedColorType::Rgb8)?;

    let img_stream = Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => w_px as i64,
            "Height" => h_px as i64,
            "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8,
            "Filter" => "DCTDecode",
        },
        jpeg_buf,
    );
    let img_id = doc.add_object(img_stream);
    Ok((img_id, w_px, h_px))
}

/// Convert a list of images (PNG/JPG/WebP/BMP) into a multi-page PDF.
#[allow(dead_code)]
pub fn images_to_pdf(
    images: &[PathBuf],
    output: &Path,
    preset: PageSizePreset,
    margin_pt: f32,
) -> Result<usize> {
    images_to_pdf_cancellable(images, output, preset, margin_pt, None)
}

pub fn images_to_pdf_cancellable(
    images: &[PathBuf],
    output: &Path,
    preset: PageSizePreset,
    margin_pt: f32,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    if images.is_empty() {
        bail!("Select at least one image file.");
    }
    check_cancel(cancel)?;

    let margin_pt = margin_pt.max(0.0);
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut page_ids = Vec::with_capacity(images.len());

    for (idx, img_path) in images.iter().enumerate() {
        check_cancel(cancel)?;
        let dyn_img = load_image_with_exif_orientation(img_path)?;
        let (img_id, w_px, h_px) = add_image_xobject_to_doc(&mut doc, &dyn_img)?;

        let (page_w, page_h) = match preset {
            PageSizePreset::FitToImage => {
                (w_px as f32 + margin_pt * 2.0, h_px as f32 + margin_pt * 2.0)
            }
            PageSizePreset::A4 => (595.28, 841.89),
            PageSizePreset::Letter => (612.0, 792.0),
        };

        let avail_w = (page_w - margin_pt * 2.0).max(10.0);
        let avail_h = (page_h - margin_pt * 2.0).max(10.0);
        let scale = (avail_w / w_px as f32).min(avail_h / h_px as f32);
        let draw_w = w_px as f32 * scale;
        let draw_h = h_px as f32 * scale;
        let x = (page_w - draw_w) / 2.0;
        let y = (page_h - draw_h) / 2.0;

        let img_name = format!("Im{}", idx);
        let content = Content {
            operations: vec![
                Operation::new("q", vec![]),
                Operation::new(
                    "cm",
                    vec![
                        draw_w.into(),
                        0.0.into(),
                        0.0.into(),
                        draw_h.into(),
                        x.into(),
                        y.into(),
                    ],
                ),
                Operation::new("Do", vec![Object::Name(img_name.as_bytes().to_vec())]),
                Operation::new("Q", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode()?));

        let resources = dictionary! {
            "XObject" => dictionary! {
                img_name.as_str() => img_id,
            }
        };

        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.0.into(), 0.0.into(), page_w.into(), page_h.into()],
            "Resources" => resources,
            "Contents" => content_id,
        });
        page_ids.push(Object::Reference(page_id));
    }

    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Count" => page_ids.len() as u32,
            "Kids" => page_ids.clone(),
        }),
    );

    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.compress();
    save_doc_atomic(&mut doc, output, cancel)?;

    Ok(page_ids.len())
}

// ---------------------------------------------------------------------------
// Image extraction helpers (walk pages in order, skip /SMask & /Mask, Indexed/CMYK/bit-unpack)
// ---------------------------------------------------------------------------

fn unpack_samples(data: &[u8], w: u32, h: u32, components: usize, bpc: u8) -> Option<Vec<u8>> {
    let w = w as usize;
    let h = h as usize;
    let total_samples = w.checked_mul(h)?.checked_mul(components)?;

    if bpc == 8 {
        return if data.len() >= total_samples {
            Some(data[..total_samples].to_vec())
        } else {
            None
        };
    }

    let bits_per_row = w.checked_mul(components)?.checked_mul(bpc as usize)?;
    let bytes_per_row = bits_per_row.div_ceil(8);
    if data.len() < bytes_per_row.checked_mul(h)? {
        return None;
    }

    let mut out = Vec::with_capacity(total_samples);
    let mask = ((1u16 << bpc) - 1) as u8;
    for row in 0..h {
        let row_bytes = &data[row * bytes_per_row..(row + 1) * bytes_per_row];
        let mut bit_pos = 0usize;
        for _ in 0..(w * components) {
            let byte_idx = bit_pos / 8;
            let bit_in_byte = bit_pos % 8;
            let shift = 8 - (bpc as usize) - bit_in_byte;
            let sample = (row_bytes[byte_idx] >> shift) & mask;
            out.push(sample);
            bit_pos += bpc as usize;
        }
    }
    Some(out)
}

fn scale_sample_to_u8(val: u8, bpc: u8) -> u8 {
    match bpc {
        1 => {
            if val != 0 {
                255
            } else {
                0
            }
        }
        2 => val * 85,
        4 => val * 17,
        8 => val,
        _ => val,
    }
}

fn cmyk_to_rgb(c: u8, m: u8, y: u8, k: u8) -> [u8; 3] {
    let c = c as f32 / 255.0;
    let m = m as f32 / 255.0;
    let y = y as f32 / 255.0;
    let k = k as f32 / 255.0;
    let r = ((1.0 - c) * (1.0 - k) * 255.0).round().clamp(0.0, 255.0) as u8;
    let g = ((1.0 - m) * (1.0 - k) * 255.0).round().clamp(0.0, 255.0) as u8;
    let b = ((1.0 - y) * (1.0 - k) * 255.0).round().clamp(0.0, 255.0) as u8;
    [r, g, b]
}

// Limit the expanded RGBA buffer independently of the compressed stream size.
const MAX_IMAGE_BYTES: usize = 256 * 1024 * 1024;

pub(super) fn image_dimensions(doc: &Document, stream: &Stream) -> Option<(u32, u32)> {
    let dimension = |key: &[u8]| {
        u32::try_from(obj_as_i32(doc, stream.dict.get(key).ok()?)?)
            .ok()
            .filter(|v| *v > 0)
    };
    let (w, h) = (dimension(b"Width")?, dimension(b"Height")?);
    (u64::from(w) * u64::from(h) <= (MAX_IMAGE_BYTES / 4) as u64).then_some((w, h))
}

pub(super) fn decode_jpeg(stream: &Stream, w: u32, h: u32) -> Option<DynamicImage> {
    let decoder = ImageReader::with_format(
        std::io::Cursor::new(&stream.content),
        image::ImageFormat::Jpeg,
    )
    .into_decoder()
    .ok()?;
    if decoder.dimensions() != (w, h) || decoder.total_bytes() > MAX_IMAGE_BYTES as u64 {
        return None;
    }
    DynamicImage::from_decoder(decoder).ok()
}

pub(super) fn image_samples(stream: &Stream, w: u32, h: u32) -> Option<Vec<u8>> {
    // Allow row padding and intermediate predictor data, but bound tiny images too.
    let limit = ((w as usize).checked_mul(4)?.checked_add(1)?)
        .checked_mul(h as usize)?
        .clamp(64 * 1024, MAX_IMAGE_BYTES);
    stream.get_plain_content_with_limit(limit).ok()
}

fn decode_image_stream_to_dynamic(doc: &Document, stream: &Stream) -> Option<DynamicImage> {
    let (w, h) = image_dimensions(doc, stream)?;
    let filters = stream.filters().unwrap_or_default();
    if filters.as_slice() == [b"DCTDecode".as_slice()] {
        return decode_jpeg(stream, w, h);
    }

    let is_image_mask = stream
        .dict
        .get(b"ImageMask")
        .ok()
        .and_then(|o| o.as_bool().ok())
        == Some(true);
    let bpc = match stream.dict.get(b"BitsPerComponent") {
        Ok(value) => u8::try_from(obj_as_i32(doc, value)?).ok()?,
        Err(_) if is_image_mask => 1,
        Err(_) => 8,
    };
    if !matches!(bpc, 1 | 2 | 4 | 8) {
        return None;
    }

    let plain = image_samples(stream, w, h)?;
    if is_image_mask {
        let samples = unpack_samples(&plain, w, h, 1, bpc)?;
        let gray: Vec<u8> = samples
            .into_iter()
            .map(|s| scale_sample_to_u8(s, bpc))
            .collect();
        return image::GrayImage::from_raw(w, h, gray).map(DynamicImage::ImageLuma8);
    }

    let cs_obj = stream
        .dict
        .get(b"ColorSpace")
        .ok()
        .and_then(|o| deref_obj(doc, o));
    match cs_obj {
        Some(Object::Array(arr)) => {
            let cs_name = arr
                .first()
                .and_then(|o| deref_obj(doc, o))
                .and_then(|o| o.as_name().ok())?;
            if cs_name == b"Indexed" && arr.len() >= 4 {
                let base_channels = color_space_channels(doc, &arr[1]).unwrap_or(3);
                let lookup_bytes = match deref_obj(doc, &arr[3])? {
                    Object::String(b, _) => b.clone(),
                    Object::Stream(s) => s.get_plain_content_with_limit(64 * 1024).ok()?,
                    _ => return None,
                };
                let indices = unpack_samples(&plain, w, h, 1, bpc)?;
                let mut rgb = Vec::with_capacity(indices.len() * 3);
                for idx in indices {
                    let base_off = (idx as usize) * base_channels;
                    match base_channels {
                        1 => {
                            let g = *lookup_bytes.get(base_off).unwrap_or(&0);
                            rgb.extend_from_slice(&[g, g, g]);
                        }
                        3 => {
                            let r = *lookup_bytes.get(base_off).unwrap_or(&0);
                            let g = *lookup_bytes.get(base_off + 1).unwrap_or(&0);
                            let b = *lookup_bytes.get(base_off + 2).unwrap_or(&0);
                            rgb.extend_from_slice(&[r, g, b]);
                        }
                        4 => {
                            let c = *lookup_bytes.get(base_off).unwrap_or(&0);
                            let m = *lookup_bytes.get(base_off + 1).unwrap_or(&0);
                            let y = *lookup_bytes.get(base_off + 2).unwrap_or(&0);
                            let k = *lookup_bytes.get(base_off + 3).unwrap_or(&0);
                            rgb.extend_from_slice(&cmyk_to_rgb(c, m, y, k));
                        }
                        _ => return None,
                    }
                }
                return RgbImage::from_raw(w, h, rgb).map(DynamicImage::ImageRgb8);
            }
            let cs = cs_obj?;
            let channels = color_space_channels(doc, cs)?;
            samples_to_dynamic_image(&plain, w, h, channels, bpc)
        }
        Some(cs) => {
            let channels = color_space_channels(doc, cs)?;
            samples_to_dynamic_image(&plain, w, h, channels, bpc)
        }
        None => {
            // Fallback heuristic when ColorSpace is omitted
            if plain.len() == (w as usize) * (h as usize) * 3 {
                samples_to_dynamic_image(&plain, w, h, 3, 8)
            } else if plain.len() == (w as usize) * (h as usize) {
                samples_to_dynamic_image(&plain, w, h, 1, 8)
            } else {
                None
            }
        }
    }
}

fn samples_to_dynamic_image(
    plain: &[u8],
    w: u32,
    h: u32,
    channels: usize,
    bpc: u8,
) -> Option<DynamicImage> {
    let raw = unpack_samples(plain, w, h, channels, bpc)?;
    let scaled: Vec<u8> = if bpc == 8 {
        raw
    } else {
        raw.into_iter()
            .map(|s| scale_sample_to_u8(s, bpc))
            .collect()
    };
    match channels {
        1 => image::GrayImage::from_raw(w, h, scaled).map(DynamicImage::ImageLuma8),
        3 => RgbImage::from_raw(w, h, scaled).map(DynamicImage::ImageRgb8),
        4 => {
            let mut rgb = Vec::with_capacity((w as usize) * (h as usize) * 3);
            for cmyk in scaled.as_chunks::<4>().0 {
                rgb.extend_from_slice(&cmyk_to_rgb(cmyk[0], cmyk[1], cmyk[2], cmyk[3]));
            }
            RgbImage::from_raw(w, h, rgb).map(DynamicImage::ImageRgb8)
        }
        _ => None,
    }
}

fn try_decode_smask_alpha(
    doc: &Document,
    smask_obj: &Object,
    target_w: u32,
    target_h: u32,
) -> Option<Vec<u8>> {
    let stream = deref_obj(doc, smask_obj)?.as_stream().ok()?;
    let dyn_mask = decode_image_stream_to_dynamic(doc, stream)?;
    let gray = if dyn_mask.width() != target_w || dyn_mask.height() != target_h {
        dyn_mask
            .resize_exact(target_w, target_h, image::imageops::FilterType::Triangle)
            .to_luma8()
    } else {
        dyn_mask.to_luma8()
    };
    Some(gray.into_raw())
}

fn xobjects<'a>(doc: &'a Document, resources: &'a Dictionary) -> Option<&'a Dictionary> {
    deref_obj(doc, resources.get(b"XObject").ok()?)?
        .as_dict()
        .ok()
}

fn collect_xobject_images_from_resources(
    doc: &Document,
    res_dict: &Dictionary,
    visited_forms: &mut HashSet<ObjectId>,
    visited_imgs: &mut HashSet<ObjectId>,
    out: &mut Vec<ObjectId>,
    cancel: Option<&AtomicBool>,
) -> Result<()> {
    let Some(root) = xobjects(doc, res_dict) else {
        return Ok(());
    };
    // Keep depth-first extraction order without recursing on the native stack.
    let mut stack = vec![root.iter()];
    while let Some(entries) = stack.last_mut() {
        check_cancel(cancel)?;
        let Some((_, val)) = entries.next() else {
            stack.pop();
            continue;
        };
        let Ok(id) = val.as_reference() else {
            continue;
        };
        let Ok(stream) = doc.get_object(id).and_then(Object::as_stream) else {
            continue;
        };
        match stream
            .dict
            .get(b"Subtype")
            .ok()
            .and_then(|o| o.as_name().ok())
        {
            Some(b"Image") => {
                if visited_imgs.insert(id) {
                    out.push(id);
                }
            }
            Some(b"Form") if visited_forms.insert(id) => {
                if let Ok(sub_res) = stream.dict.get(b"Resources") {
                    if let Some(Object::Dictionary(d)) = deref_obj(doc, sub_res) {
                        if let Some(children) = xobjects(doc, d) {
                            stack.push(children.iter());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Extract embedded raster images from a PDF into `output_dir`.
#[allow(dead_code)]
pub fn extract_images_from_pdf(input: &Path, output_dir: &Path) -> Result<usize> {
    extract_images_from_pdf_cancellable(input, output_dir, None)
}

pub fn extract_images_from_pdf_cancellable(
    input: &Path,
    output_dir: &Path,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    check_cancel(cancel)?;
    let doc = load_editable_pdf(input)?;
    fs::create_dir_all(output_dir)?;

    let mask_ids = collect_mask_object_ids(&doc);
    let mut visited_forms = HashSet::new();
    let mut visited_imgs = HashSet::new();
    let mut ordered_img_ids = Vec::new();

    for (_, page_id) in doc.get_pages() {
        check_cancel(cancel)?;
        let res = resolve_resources_chain(&doc, page_id);
        collect_xobject_images_from_resources(
            &doc,
            &res,
            &mut visited_forms,
            &mut visited_imgs,
            &mut ordered_img_ids,
            cancel,
        )?;
    }

    // Fallback: if a document has image objects not wired cleanly via page XObject dicts,
    // include any remaining non-mask Image streams in deterministic ObjectId order.
    for (&id, obj) in &doc.objects {
        if let Ok(stream) = obj.as_stream() {
            if stream
                .dict
                .get(b"Subtype")
                .ok()
                .and_then(|o| o.as_name().ok())
                == Some(b"Image")
                && visited_imgs.insert(id)
            {
                ordered_img_ids.push(id);
            }
        }
    }

    let mut count = 0usize;
    for id in ordered_img_ids {
        check_cancel(cancel)?;
        if mask_ids.contains(&id) {
            continue;
        }
        let Ok(stream) = doc.get_object(id).and_then(Object::as_stream) else {
            continue;
        };
        let filters = stream.filters().unwrap_or_default();
        let smask_obj = stream.dict.get(b"SMask").ok();

        if filters.as_slice() == [b"DCTDecode".as_slice()] {
            if let Some(sm_obj) = smask_obj {
                if let Some(base_img) = decode_image_stream_to_dynamic(&doc, stream) {
                    if let Some(alpha) =
                        try_decode_smask_alpha(&doc, sm_obj, base_img.width(), base_img.height())
                    {
                        let mut rgba = base_img.to_rgba8();
                        for (px, a) in rgba.pixels_mut().zip(alpha) {
                            px.0[3] = a;
                        }
                        count += 1;
                        let out = unique_file_path(
                            output_dir,
                            &format!("image_{:03}_obj{}", count, id.0),
                            "png",
                        );
                        save_with_writer(&out, cancel, |writer| {
                            rgba.write_to(writer, image::ImageFormat::Png)?;
                            Ok(())
                        })?;
                        continue;
                    }
                }
            }
            count += 1;
            let out = unique_file_path(
                output_dir,
                &format!("image_{:03}_obj{}", count, id.0),
                "jpg",
            );
            write_bytes_atomic(&out, &stream.content, cancel)?;
            continue;
        }

        if let Some(base_img) = decode_image_stream_to_dynamic(&doc, stream) {
            if let Some(sm_obj) = smask_obj {
                if let Some(alpha) =
                    try_decode_smask_alpha(&doc, sm_obj, base_img.width(), base_img.height())
                {
                    let mut rgba = base_img.to_rgba8();
                    for (px, a) in rgba.pixels_mut().zip(alpha) {
                        px.0[3] = a;
                    }
                    count += 1;
                    let out = unique_file_path(
                        output_dir,
                        &format!("image_{:03}_obj{}", count, id.0),
                        "png",
                    );
                    save_with_writer(&out, cancel, |writer| {
                        rgba.write_to(writer, image::ImageFormat::Png)?;
                        Ok(())
                    })?;
                    continue;
                }
            }
            // Graceful fallback (e.g. when /SMask is CCITTFaxDecode): export base image cleanly
            count += 1;
            let out = unique_file_path(
                output_dir,
                &format!("image_{:03}_obj{}", count, id.0),
                "png",
            );
            save_with_writer(&out, cancel, |writer| {
                base_img.write_to(writer, image::ImageFormat::Png)?;
                Ok(())
            })?;
        }
    }

    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_invalid_raster_metadata_before_decoding() {
        let doc = Document::new();
        let mut stream = Stream::new(
            dictionary! {
                "Width" => 1, "Height" => 1, "ColorSpace" => "DeviceRGB",
            },
            vec![10, 20, 30],
        );
        assert!(decode_image_stream_to_dynamic(&doc, &stream).is_some());
        for width in [0i64, -1, 4_294_967_297, i64::MAX] {
            stream.dict.set("Width", width);
            assert!(image_dimensions(&doc, &stream).is_none());
        }
        stream.dict.set("Width", 8192);
        stream.dict.set("Height", 8193);
        assert!(image_dimensions(&doc, &stream).is_none());
        stream.dict.set("Width", 1);
        stream.dict.set("Height", 1);
        for bits in [0i64, 3, 264, -248, i64::MAX] {
            stream.dict.set("BitsPerComponent", bits);
            assert!(decode_image_stream_to_dynamic(&doc, &stream).is_none());
        }
    }

    #[test]
    fn bound_raw_and_compressed_samples_by_declared_size() {
        let mut stream = Stream::new(dictionary! {}, vec![0; 128 * 1024]);
        assert!(image_samples(&stream, 1, 1).is_none());
        stream.compress().unwrap();
        assert!(stream.content.len() < 65536);
        assert!(image_samples(&stream, 1, 1).is_none());
        assert_eq!(image_samples(&stream, 512, 256).unwrap().len(), 128 * 1024);
    }

    #[test]
    fn jpeg_header_must_match_declared_dimensions() {
        let mut data = std::io::Cursor::new(Vec::new());
        DynamicImage::new_rgb8(4, 3)
            .write_to(&mut data, image::ImageFormat::Jpeg)
            .unwrap();
        let stream = Stream::new(dictionary! {}, data.into_inner());
        assert!(decode_jpeg(&stream, 4, 3).is_some());
        assert!(decode_jpeg(&stream, 3, 4).is_none());
    }

    #[test]
    fn deep_cyclic_forms_preserve_order_and_observe_cancellation() {
        let mut doc = Document::new();
        let first = doc.add_object(Stream::new(dictionary! {"Subtype"=>"Image"}, vec![]));
        let last = doc.add_object(Stream::new(dictionary! {"Subtype"=>"Image"}, vec![]));
        let mut child = first;
        for _ in 0..4096 {
            child = doc.add_object(Stream::new(
                dictionary! {
                    "Subtype"=>"Form", "Resources"=>dictionary!{
                        "XObject"=>dictionary!{"Child"=>child}
                    }
                },
                vec![],
            ));
        }
        let root =
            dictionary! {"XObject"=>dictionary!{"Form"=>child,"Duplicate"=>first,"Last"=>last}};
        let cycle = doc.add_object(Stream::new(
            dictionary! {"Subtype"=>"Form","Resources"=>root.clone()},
            vec![],
        ));
        let mut resources = root.clone();
        resources
            .get_mut(b"XObject")
            .unwrap()
            .as_dict_mut()
            .unwrap()
            .set("Cycle", cycle);
        doc.get_object_mut(cycle)
            .unwrap()
            .as_stream_mut()
            .unwrap()
            .dict
            .set("Resources", resources.clone());
        let collect = |cancel| {
            let mut ids = Vec::new();
            collect_xobject_images_from_resources(
                &doc,
                &resources,
                &mut HashSet::new(),
                &mut HashSet::new(),
                &mut ids,
                cancel,
            )?;
            Ok::<_, anyhow::Error>(ids)
        };
        let flag = AtomicBool::new(true);
        assert_eq!(collect(None).unwrap(), [first, last]);
        assert!(collect(Some(&flag)).is_err());
    }
}
