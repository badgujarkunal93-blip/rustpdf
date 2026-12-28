use super::*;

fn is_lossless_reencodable_image(filters: &[&[u8]]) -> bool {
    if filters.is_empty() {
        return true;
    }
    filters.iter().all(|f| {
        matches!(
            *f,
            b"FlateDecode" | b"Fl" | b"LZWDecode" | b"LZW" | b"RunLengthDecode" | b"RL"
        )
    })
}

fn encode_jpeg_bytes(raw: &[u8], w: u32, h: u32, channels: usize, quality: u8) -> Result<Vec<u8>> {
    let color_type = match channels {
        1 => image::ExtendedColorType::L8,
        3 => image::ExtendedColorType::Rgb8,
        _ => bail!("Unsupported channel count {}", channels),
    };
    let mut jpeg_buf = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg_buf, quality);
    encoder.encode(raw, w, h, color_type)?;
    Ok(jpeg_buf)
}

/// Compress PDF by pruning unused objects, renumbering, compressing streams, and
/// optionally re-encoding large lossless images in Medium/High modes.
#[allow(dead_code)]
pub fn compress_pdf(input: &Path, output: &Path, level: CompressionLevel) -> Result<(u64, u64)> {
    compress_pdf_cancellable(input, output, level, None)
}

pub fn compress_pdf_cancellable(
    input: &Path,
    output: &Path,
    level: CompressionLevel,
    cancel: Option<&AtomicBool>,
) -> Result<(u64, u64)> {
    check_cancel(cancel)?;
    let before = fs::metadata(input)?.len();
    let mut doc = load_editable_pdf(input)?;

    doc.prune_objects();
    doc.delete_zero_length_streams();

    if level == CompressionLevel::High {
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
                pdict.remove(b"Thumb");
            }
        }
    }

    if matches!(level, CompressionLevel::Medium | CompressionLevel::High) {
        let mask_ids = collect_mask_object_ids(&doc);
        let quality: u8 = if level == CompressionLevel::High {
            62
        } else {
            82
        };
        let image_ids: Vec<ObjectId> = doc
            .objects
            .iter()
            .filter_map(|(&id, obj)| {
                let s = obj.as_stream().ok()?;
                if s.dict.get(b"Subtype").ok().and_then(|o| o.as_name().ok()) == Some(b"Image") {
                    Some(id)
                } else {
                    None
                }
            })
            .collect();

        for id in image_ids {
            check_cancel(cancel)?;
            if mask_ids.contains(&id) {
                continue;
            }
            // Extract metadata without holding mutable borrow
            let Some(stream) = doc.objects.get(&id).and_then(|o| o.as_stream().ok()) else {
                continue;
            };
            if stream.dict.has(b"ImageMask")
                && stream
                    .dict
                    .get(b"ImageMask")
                    .ok()
                    .and_then(|o| o.as_bool().ok())
                    == Some(true)
            {
                continue;
            }
            // Never JPEG-reencode images with custom /Decode arrays
            if stream.dict.has(b"Decode") {
                continue;
            }
            let bpc = stream
                .dict
                .get(b"BitsPerComponent")
                .ok()
                .and_then(|o| obj_as_i32(&doc, o))
                .unwrap_or(0);
            if bpc != 8 {
                continue;
            }
            let Some((w, h)) = images::image_dimensions(&doc, stream) else {
                continue;
            };
            if (w as u64) * (h as u64) < 64 * 64 {
                continue;
            }
            let Some(channels) = stream
                .dict
                .get(b"ColorSpace")
                .ok()
                .and_then(|cs| color_space_channels(&doc, cs))
                .filter(|&c| c == 1 || c == 3)
            else {
                continue;
            };

            let has_mask = stream.dict.has(b"SMask") || stream.dict.has(b"Mask");
            let filters = stream.filters().unwrap_or_default();
            let orig_len = stream.content.len();

            if is_lossless_reencodable_image(&filters) {
                let Some(plain) = images::image_samples(stream, w, h) else {
                    continue;
                };
                let expected = (w as usize) * (h as usize) * channels;
                if plain.len() != expected {
                    continue;
                }

                // Only downscale if High AND image does NOT carry an external /SMask or /Mask
                // (downscaling without resizing an un-decodable CCITTFaxDecode mask would desync)
                let (out_w, out_h, out_raw) =
                    if level == CompressionLevel::High && !has_mask && w.max(h) > 1600 {
                        let scale = 1600.0_f32 / (w.max(h) as f32);
                        let nw = ((w as f32) * scale).round().max(1.0) as u32;
                        let nh = ((h as f32) * scale).round().max(1.0) as u32;
                        let resized = if channels == 3 {
                            RgbImage::from_raw(w, h, plain).map(|img| {
                                DynamicImage::ImageRgb8(img)
                                    .resize_exact(nw, nh, image::imageops::FilterType::Triangle)
                                    .to_rgb8()
                                    .into_raw()
                            })
                        } else {
                            image::GrayImage::from_raw(w, h, plain).map(|img| {
                                DynamicImage::ImageLuma8(img)
                                    .resize_exact(nw, nh, image::imageops::FilterType::Triangle)
                                    .to_luma8()
                                    .into_raw()
                            })
                        };
                        match resized {
                            Some(buf) => (nw, nh, buf),
                            None => continue,
                        }
                    } else {
                        (w, h, plain)
                    };

                let Ok(jpeg_buf) = encode_jpeg_bytes(&out_raw, out_w, out_h, channels, quality)
                else {
                    continue;
                };
                if jpeg_buf.len() < orig_len {
                    if let Some(Object::Stream(s_mut)) = doc.objects.get_mut(&id) {
                        s_mut.dict.set("Width", out_w as i64);
                        s_mut.dict.set("Height", out_h as i64);
                        s_mut.dict.set("Filter", "DCTDecode");
                        s_mut.dict.remove(b"DecodeParms");
                        s_mut.set_content(jpeg_buf);
                    }
                }
            } else if level == CompressionLevel::High
                && filters.as_slice() == [b"DCTDecode".as_slice()]
                && !has_mask
                && w.max(h) > 1600
            {
                let Some(dyn_img) = images::decode_jpeg(stream, w, h) else {
                    continue;
                };
                let scale = 1600.0_f32 / (w.max(h) as f32);
                let nw = ((w as f32) * scale).round().max(1.0) as u32;
                let nh = ((h as f32) * scale).round().max(1.0) as u32;
                let resized = dyn_img.resize_exact(nw, nh, image::imageops::FilterType::Triangle);
                let raw = if channels == 1 {
                    resized.to_luma8().into_raw()
                } else {
                    resized.to_rgb8().into_raw()
                };
                if let Ok(jpeg_buf) = encode_jpeg_bytes(&raw, nw, nh, channels, quality) {
                    if jpeg_buf.len() < orig_len {
                        if let Some(Object::Stream(s_mut)) = doc.objects.get_mut(&id) {
                            s_mut.dict.set("Width", nw as i64);
                            s_mut.dict.set("Height", nh as i64);
                            s_mut.dict.set("Filter", "DCTDecode");
                            s_mut.dict.remove(b"DecodeParms");
                            s_mut.set_content(jpeg_buf);
                        }
                    }
                }
            }
        }
    }

    doc.prune_objects();
    doc.delete_zero_length_streams();
    doc.renumber_objects();
    doc.compress();
    save_doc_atomic(&mut doc, output, cancel)?;

    let after = fs::metadata(output)?.len();
    Ok((before, after))
}

// Compress PDF (quality slider, target size, size estimate)

/// Fast heuristic estimate of compressed PDF size in bytes (offline, non-destructive).
pub fn estimate_compressed_size_bytes(input: &Path, quality: u8) -> u64 {
    let orig = fs::metadata(input).map(|m| m.len()).unwrap_or(0);
    if orig == 0 {
        return 0;
    }
    let q = quality.clamp(15, 95) as f64;
    let ratio = (0.35 + 0.60 * (q / 95.0)).clamp(0.32, 0.96);
    ((orig as f64) * ratio).round() as u64
}

fn recompress_doc_with_quality(
    doc: &mut Document,
    quality: u8,
    max_dim: Option<u32>,
    strip_metadata: bool,
    cancel: Option<&AtomicBool>,
) -> Result<()> {
    if strip_metadata {
        doc.trailer.remove(b"Info");
        if let Ok(catalog_id) = doc.trailer.get(b"Root").and_then(|o| o.as_reference()) {
            if let Ok(Object::Dictionary(cat)) = doc.get_object_mut(catalog_id) {
                cat.remove(b"Metadata");
                cat.remove(b"PieceInfo");
            }
        }
    }
    let mask_ids = collect_mask_object_ids(doc);
    let image_ids: Vec<ObjectId> = doc
        .objects
        .iter()
        .filter_map(|(&id, obj)| {
            let s = obj.as_stream().ok()?;
            if s.dict.get(b"Subtype").ok().and_then(|o| o.as_name().ok()) == Some(b"Image") {
                Some(id)
            } else {
                None
            }
        })
        .collect();

    for id in image_ids {
        check_cancel(cancel)?;
        if mask_ids.contains(&id) {
            continue;
        }
        let Some(stream) = doc.objects.get(&id).and_then(|o| o.as_stream().ok()) else {
            continue;
        };
        if stream
            .dict
            .get(b"ImageMask")
            .ok()
            .and_then(|o| o.as_bool().ok())
            == Some(true)
            || stream.dict.has(b"Decode")
        {
            continue;
        }
        let bpc = stream
            .dict
            .get(b"BitsPerComponent")
            .ok()
            .and_then(|o| obj_as_i32(doc, o))
            .unwrap_or(0);
        if bpc != 8 {
            continue;
        }
        let Some((w, h)) = images::image_dimensions(doc, stream) else {
            continue;
        };
        if (w as u64) * (h as u64) < 64 * 64 {
            continue;
        }
        let Some(channels) = stream
            .dict
            .get(b"ColorSpace")
            .ok()
            .and_then(|cs| color_space_channels(doc, cs))
            .filter(|&c| c == 1 || c == 3)
        else {
            continue;
        };
        let has_mask = stream.dict.has(b"SMask") || stream.dict.has(b"Mask");
        let filters = stream.filters().unwrap_or_default();
        let orig_len = stream.content.len();

        let decoded: Option<(u32, u32, Vec<u8>)> = if is_lossless_reencodable_image(&filters) {
            images::image_samples(stream, w, h).and_then(|plain| {
                if plain.len() == (w as usize) * (h as usize) * channels {
                    Some((w, h, plain))
                } else {
                    None
                }
            })
        } else if filters.as_slice() == [b"DCTDecode".as_slice()] {
            images::decode_jpeg(stream, w, h).map(|img| {
                let raw = if channels == 1 {
                    img.to_luma8().into_raw()
                } else {
                    img.to_rgb8().into_raw()
                };
                (w, h, raw)
            })
        } else {
            None
        };

        let Some((cur_w, cur_h, cur_raw)) = decoded else {
            continue;
        };

        let (out_w, out_h, out_raw) = if let Some(limit) = max_dim {
            if !has_mask && cur_w.max(cur_h) > limit {
                let scale = (limit as f32) / (cur_w.max(cur_h) as f32);
                let nw = ((cur_w as f32) * scale).round().max(1.0) as u32;
                let nh = ((cur_h as f32) * scale).round().max(1.0) as u32;
                let resized = if channels == 3 {
                    RgbImage::from_raw(cur_w, cur_h, cur_raw).map(|img| {
                        DynamicImage::ImageRgb8(img)
                            .resize_exact(nw, nh, image::imageops::FilterType::Triangle)
                            .to_rgb8()
                            .into_raw()
                    })
                } else {
                    image::GrayImage::from_raw(cur_w, cur_h, cur_raw).map(|img| {
                        DynamicImage::ImageLuma8(img)
                            .resize_exact(nw, nh, image::imageops::FilterType::Triangle)
                            .to_luma8()
                            .into_raw()
                    })
                };
                match resized {
                    Some(buf) => (nw, nh, buf),
                    None => continue,
                }
            } else {
                (cur_w, cur_h, cur_raw)
            }
        } else {
            (cur_w, cur_h, cur_raw)
        };

        if let Ok(jpeg_buf) = encode_jpeg_bytes(&out_raw, out_w, out_h, channels, quality) {
            if jpeg_buf.len() < orig_len {
                if let Some(Object::Stream(s_mut)) = doc.objects.get_mut(&id) {
                    s_mut.dict.set("Width", out_w as i64);
                    s_mut.dict.set("Height", out_h as i64);
                    s_mut.dict.set("Filter", "DCTDecode");
                    s_mut.dict.remove(b"DecodeParms");
                    s_mut.set_content(jpeg_buf);
                }
            }
        }
    }
    Ok(())
}

pub fn compress_pdf_advanced_cancellable(
    input: &Path,
    output: &Path,
    quality: u8,
    max_dim: Option<u32>,
    target_size_kb: Option<u64>,
    strip_metadata: bool,
    cancel: Option<&AtomicBool>,
) -> Result<(u64, u64)> {
    check_cancel(cancel)?;
    let before = fs::metadata(input)?.len();

    let attempts: Vec<(u8, Option<u32>)> = if target_size_kb.is_some() {
        let mut list = vec![(quality.clamp(15, 95), max_dim)];
        for (q, d) in [
            (60u8, Some(1600u32)),
            (45, Some(1280)),
            (30, Some(1024)),
            (20, Some(800)),
        ] {
            if q < quality {
                list.push((q, d));
            }
        }
        list
    } else {
        vec![(quality.clamp(15, 95), max_dim)]
    };

    let target_bytes = target_size_kb.map(|kb| kb.saturating_mul(1024));
    let mut best_after = before;

    for (attempt_q, attempt_dim) in attempts {
        check_cancel(cancel)?;
        let mut doc = load_editable_pdf(input)?;
        doc.prune_objects();
        doc.delete_zero_length_streams();
        recompress_doc_with_quality(&mut doc, attempt_q, attempt_dim, strip_metadata, cancel)?;
        doc.compress();
        save_doc_atomic(&mut doc, output, cancel)?;
        let after = fs::metadata(output)?.len();
        best_after = after;
        if let Some(target) = target_bytes {
            if after <= target {
                break;
            }
        } else {
            break;
        }
    }

    Ok((before, best_after))
}
