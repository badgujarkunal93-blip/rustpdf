use super::*;
/// Normalized redaction box in visual page coordinates (origin top-left, `0.0..=1.0`).
#[derive(Debug, Clone, Copy)]
pub struct RedactionRect {
    pub page: u32, // 1-based page number
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl RedactionRect {
    pub fn normalized(self) -> Self {
        Self {
            page: self.page,
            x0: self.x0.min(self.x1).clamp(0.0, 1.0),
            y0: self.y0.min(self.y1).clamp(0.0, 1.0),
            x1: self.x0.max(self.x1).clamp(0.0, 1.0),
            y1: self.y0.max(self.y1).clamp(0.0, 1.0),
        }
    }
}

// RGB is narrower than RGBA, so the write cursor never overtakes unread pixels.
fn flatten_on_white(image: image::RgbaImage) -> Vec<u8> {
    let count = image.width() as usize * image.height() as usize;
    let mut bytes = image.into_raw();
    for pixel in 0..count {
        let src = pixel * 4;
        let dst = pixel * 3;
        let alpha = u32::from(bytes[src + 3]);
        if alpha == 255 {
            bytes.copy_within(src..src + 3, dst);
        } else {
            for channel in 0..3 {
                let value = u32::from(bytes[src + channel]);
                bytes[dst + channel] = ((value * alpha + 255 * (255 - alpha) + 127) / 255) as u8;
            }
        }
    }
    bytes.truncate(count * 3);
    bytes
}

pub fn redact_pdf_cancellable(
    input: &Path,
    output: &Path,
    rects: &[RedactionRect],
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    if rects.is_empty() {
        bail!("Draw at least one redaction box on the preview first.");
    }
    check_cancel(cancel)?;

    let source_stamp = || -> Result<_> {
        let meta = fs::metadata(input)?;
        Ok((meta.len(), meta.modified()?))
    };
    let original = source_stamp()?;
    let info = inspect_pdf(input)?;
    if info.is_encrypted || info.page_count == 0 || info.page_count != info.page_sizes_pt.len() {
        bail!("Redaction requires an unlocked PDF with readable pages.");
    }
    if input.canonicalize()? == output.canonicalize().unwrap_or_default() {
        bail!("Choose a different file to keep the original PDF.");
    }
    let mut boxes = HashMap::<u32, Vec<RedactionRect>>::new();
    for r in rects {
        if r.page == 0
            || r.page as usize > info.page_count
            || ![r.x0, r.x1, r.y0, r.y1]
                .iter()
                .all(|v| (0.0..=1.0).contains(v))
            || r.x0 == r.x1
            || r.y0 == r.y1
        {
            bail!("Invalid redaction area on page {}.", r.page);
        }
        boxes.entry(r.page).or_default().push(r.normalized());
    }
    let session = crate::pdf_preview::PdfSession::open(input)?;
    if session.page_sizes()?.len() != info.page_count {
        bail!("Page counts disagree. Reopen the PDF before redacting.");
    }
    // Import only masked pixels. Never copy source objects or metadata.
    let mut doc = Document::with_version("1.5");
    let pages = doc.new_object_id();
    let mut kids = Vec::<Object>::new();
    let mut bytes = 0usize;
    for (index, &(w, h)) in info.page_sizes_pt.iter().enumerate() {
        check_cancel(cancel)?;
        if !w.is_finite() || !h.is_finite() || w <= 0. || h <= 0. {
            bail!("Invalid dimensions on page {}", index + 1);
        }
        let scale = 2.0_f32.min(3000. / w.max(h));
        let width = (w * scale).round() as u32;
        if width < 1 || h * scale < 1. {
            bail!("Unsupported page aspect ratio.");
        }
        let page = session.render_page(index, width)?;
        let (pw, ph) = (page.width as u32, page.height as u32);
        if pw == 0
            || ph == 0
            || pw.max(ph) > 3200
            || ((pw as f32 * h) / (ph as f32 * w) - 1.).abs() > 0.02
        {
            bail!("Unexpected render dimensions on page {}", index + 1);
        }
        let mut rgba =
            image::RgbaImage::from_raw(pw, ph, page.rgba).context("Invalid page pixels")?;
        if let Some(regions) = boxes.get(&(index as u32 + 1)) {
            for b in regions {
                check_cancel(cancel)?;
                let left = (b.x0 * pw as f32).floor() as u32;
                let top = (b.y0 * ph as f32).floor() as u32;
                let right = (b.x1 * pw as f32).ceil() as u32;
                let bottom = (b.y1 * ph as f32).ceil() as u32;
                for y in top..bottom {
                    for x in left..right {
                        rgba.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
                    }
                }
            }
        }
        let rgb = flatten_on_white(rgba);
        let mut stream = Stream::new(
            dictionary! {
                "Type"=>"XObject","Subtype"=>"Image","Width"=>pw,"Height"=>ph,
                "ColorSpace"=>"DeviceRGB","BitsPerComponent"=>8
            },
            rgb,
        );
        stream.compress()?;
        bytes += stream.content.len();
        if bytes > 256 * 1024 * 1024 {
            bail!("Redacted output exceeds 256 MiB. Split the document first.");
        }
        let img = doc.add_object(stream);
        let content = Content {
            operations: vec![
                Operation::new(
                    "cm",
                    vec![w.into(), 0.into(), 0.into(), h.into(), 0.into(), 0.into()],
                ),
                Operation::new("Do", vec![Object::Name(b"PageImage".to_vec())]),
            ],
        };
        let contents = doc.add_object(Stream::new(dictionary! {}, content.encode()?));
        kids.push(doc.add_object(dictionary!{
            "Type"=>"Page","Parent"=>pages,"MediaBox"=>vec![0.into(),0.into(),w.into(),h.into()],
            "Resources"=>dictionary!{"XObject"=>dictionary!{"PageImage"=>img}},
            "Contents"=>contents
        }).into());
    }
    doc.objects.insert(
        pages,
        dictionary! {"Type"=>"Pages","Count"=>kids.len() as i64,"Kids"=>kids}.into(),
    );
    let root = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages});
    doc.trailer.set("Root", root);
    if source_stamp()? != original {
        bail!("Source changed during redaction. Reopen it and review all areas.");
    }
    save_doc_atomic(&mut doc, output, cancel)?;
    Ok(rects.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{p2_make_pdf, TempDirGuard};

    #[test]
    fn flattening_discards_hidden_colors_and_keeps_opaque_masks() {
        let image = image::RgbaImage::from_raw(
            2,
            2,
            vec![7, 42, 98, 0, 0, 0, 0, 255, 255, 0, 0, 128, 1, 2, 3, 255],
        )
        .unwrap();
        assert_eq!(
            flatten_on_white(image),
            [255, 255, 255, 0, 0, 0, 255, 127, 127, 1, 2, 3]
        );
    }

    #[test]
    fn partial_mask_is_baked_into_pixels_without_source_objects() {
        let dir = TempDirGuard::new("mask");
        let src = dir.join("source.pdf");
        let out = dir.join("copy.pdf");
        p2_make_pdf(&src, 1, "Sensitive content");
        let area = RedactionRect {
            page: 1,
            x0: 0.5,
            y0: 0.5,
            x1: 0.,
            y1: 0.,
        };
        redact_pdf_cancellable(&src, &out, &[area], None).unwrap();
        let doc = Document::load(&out).unwrap();
        assert!(doc.trailer.get(b"Info").is_err());
        let id = doc.get_pages()[&1];
        let ops = Content::decode(&doc.get_page_content(id)).unwrap();
        assert_eq!(
            ops.operations
                .iter()
                .map(|o| o.operator.as_str())
                .collect::<Vec<_>>(),
            ["cm", "Do"]
        );
        let images: Vec<_> = doc
            .objects
            .values()
            .filter_map(|o| o.as_stream().ok())
            .filter(|s| {
                s.dict
                    .get(b"Subtype")
                    .and_then(Object::as_name)
                    .is_ok_and(|n| n == b"Image")
            })
            .collect();
        assert_eq!(images.len(), 1);
        let img = images[0];
        let width = img.dict.get(b"Width").unwrap().as_i64().unwrap() as usize;
        let rgb = img.decompressed_content().unwrap();
        for row in rgb
            .chunks_exact(width * 3)
            .take((rgb.len() / (width * 3)).div_ceil(2))
        {
            assert!(row[..width.div_ceil(2) * 3].iter().all(|&v| v == 0));
        }
        assert!(rgb.ends_with(&[255, 255, 255]));
    }

    #[test]
    fn rotated_page_masks_match_visual_coordinates() {
        let dir = TempDirGuard::new("rotated_mask");
        let src = dir.join("source.pdf");
        let rotated = dir.join("rotated.pdf");
        let out = dir.join("copy.pdf");
        p2_make_pdf(&src, 1, "Visible");
        rotate_pages_bulk(&src, &rotated, "1", 90).unwrap();
        let area = RedactionRect {
            page: 1,
            x0: 0.9,
            y0: 0.9,
            x1: 0.6,
            y1: 0.6,
        };
        redact_pdf_cancellable(&rotated, &out, &[area], None).unwrap();
        let page = crate::pdf_preview::render_single_pdf_page(&out, 0, 400).unwrap();
        assert!(page.width > page.height);
        let pixel = |x, y| {
            let i: usize = (page.width * y + x) * 4;
            &page.rgba[i..i + 3]
        };
        assert_eq!(pixel(page.width * 3 / 4, page.height * 3 / 4), &[0, 0, 0]);
        crate::tests::assert_white_preview(pixel(page.width / 4, page.height / 4));
    }

    #[test]
    fn malformed_input_leaves_no_partial_output() {
        let dir = TempDirGuard::new("broken_redaction");
        let input = dir.join("broken.pdf");
        let output = dir.join("out.pdf");
        let area = RedactionRect {
            page: 1,
            x0: 0.,
            y0: 0.,
            x1: 1.,
            y1: 1.,
        };
        for sample in [
            b"".as_slice(),
            b"%PDF-1.7",
            b"%PDF-1.4\n1 0 obj << /Type /Catalog >> endobj\n%%EOF",
        ] {
            fs::write(&input, sample).unwrap();
            assert!(redact_pdf_cancellable(&input, &output, &[area], None).is_err());
            assert!(!output.exists());
        }
    }

    #[test]
    fn invalid_regions_and_cancellation_preserve_existing_files() {
        let dir = TempDirGuard::new("invalid");
        let src = dir.join("source.pdf");
        let out = dir.join("copy.pdf");
        p2_make_pdf(&src, 1, "Original");
        let original = fs::read(&src).unwrap();
        fs::write(&out, b"Previous").unwrap();
        let area = RedactionRect {
            page: 1,
            x0: 0.,
            y0: 0.,
            x1: 1.,
            y1: 1.,
        };
        for invalid in [
            RedactionRect { page: 2, ..area },
            RedactionRect {
                x0: f32::NAN,
                ..area
            },
            RedactionRect { y1: 0., ..area },
            RedactionRect { x1: 1.1, ..area },
        ] {
            assert!(redact_pdf_cancellable(&src, &out, &[area, invalid], None).is_err());
        }
        assert!(redact_pdf_cancellable(&src, &src, &[area], None).is_err());
        assert!(redact_pdf_cancellable(&src, &out, &[area], Some(&AtomicBool::new(true))).is_err());
        assert_eq!(fs::read(src).unwrap(), original);
        assert_eq!(fs::read(out).unwrap(), b"Previous");
    }
}
