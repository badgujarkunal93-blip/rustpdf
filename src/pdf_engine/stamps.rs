use super::images::{add_image_xobject_to_doc, load_image_with_exif_orientation};
use super::*;

/// Overlay page 1 of `overlay_pdf` onto every page of `base_pdf`.
#[allow(dead_code)]
pub fn overlay_pdf(base_input: &Path, overlay_input: &Path, output: &Path) -> Result<usize> {
    overlay_pdf_cancellable(base_input, overlay_input, output, None)
}

pub fn overlay_pdf_cancellable(
    base_input: &Path,
    overlay_input: &Path,
    output: &Path,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    check_cancel(cancel)?;
    let mut base = load_editable_pdf(base_input)?;
    let mut ov = load_editable_pdf(overlay_input)?;

    let base_max = base
        .objects
        .keys()
        .map(|id| id.0)
        .max()
        .unwrap_or(0)
        .max(base.max_id);
    ov.renumber_objects_with(base_max + 1);
    let ov_max = ov
        .objects
        .keys()
        .map(|id| id.0)
        .max()
        .unwrap_or(0)
        .max(ov.max_id);
    // Prevent ObjectId collision when adding new objects to base
    base.max_id = base_max.max(ov_max);

    let ov_pages = ov.get_pages();
    let (_, ov_page_id) = ov_pages
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("Overlay PDF has no pages"))?;

    let ov_geom = get_page_geometry(&ov, ov_page_id).unwrap_or(PageGeometry {
        x0: 0.0,
        y0: 0.0,
        x1: 595.28,
        y1: 841.89,
        raw_w: 595.28,
        raw_h: 841.89,
        rotate: 0,
    });
    let (ov_vis_w, ov_vis_h) = ov_geom.visual_size();
    let ov_bytes =
        ov.get_page_content_with_limit(ov_page_id, lopdf::DEFAULT_MAX_DECOMPRESSED_SIZE)?;
    let ov_res = resolve_resources_chain(&ov, ov_page_id);
    let ov_mat = pdf_to_visual_ctm(ov_geom);

    for (id, obj) in ov.objects {
        base.objects.entry(id).or_insert(obj);
    }

    let form_id = base.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Form",
            "BBox" => vec![ov_geom.x0.into(), ov_geom.y0.into(), ov_geom.x1.into(), ov_geom.y1.into()],
            "Matrix" => vec![
                ov_mat[0].into(),
                ov_mat[1].into(),
                ov_mat[2].into(),
                ov_mat[3].into(),
                ov_mat[4].into(),
                ov_mat[5].into(),
            ],
            "Resources" => Object::Dictionary(ov_res),
        },
        ov_bytes,
    ));

    let base_pages = base.get_pages();
    let total = base_pages.len();
    for (_, page_id) in base_pages {
        check_cancel(cancel)?;
        let geom = get_page_geometry(&base, page_id).unwrap_or(PageGeometry {
            x0: 0.0,
            y0: 0.0,
            x1: ov_vis_w,
            y1: ov_vis_h,
            raw_w: ov_vis_w,
            raw_h: ov_vis_h,
            rotate: 0,
        });
        let (pw, ph) = geom.visual_size();
        let sx = pw / ov_vis_w.max(1.0);
        let sy = ph / ov_vis_h.max(1.0);
        let ctm = mul_ctm([sx, 0.0, 0.0, sy, 0.0, 0.0], visual_to_pdf_ctm(geom));
        let ops = vec![
            Operation::new("q", vec![]),
            ctm_to_ops(ctm),
            Operation::new("Do", vec![Object::Name(b"OvForm".to_vec())]),
            Operation::new("Q", vec![]),
        ];
        append_isolated_page_content(&mut base, page_id, ops)?;
        merge_into_page_resources(
            &mut base,
            page_id,
            b"XObject",
            vec![(b"OvForm".to_vec(), Object::Reference(form_id))],
        )?;
    }

    base.prune_objects();
    base.compress();
    save_doc_atomic(&mut base, output, cancel)?;
    Ok(total)
}

/// Overlay a text watermark and/or page numbers across all pages.
#[allow(dead_code)]
pub fn add_watermark_and_numbers(
    input: &Path,
    output: &Path,
    opts: &WatermarkOptions,
) -> Result<usize> {
    add_watermark_and_numbers_cancellable(input, output, opts, None)
}

pub fn add_watermark_and_numbers_cancellable(
    input: &Path,
    output: &Path,
    opts: &WatermarkOptions,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    let wm_trimmed = opts.text.trim();
    if wm_trimmed.is_empty() && !opts.add_page_numbers {
        bail!("Enter watermark text or enable page numbers.");
    }
    check_cancel(cancel)?;
    let mut doc = load_editable_pdf(input)?;

    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica-Bold",
        "Encoding" => "WinAnsiEncoding",
    });

    let gs_id = doc.add_object(dictionary! {
        "Type" => "ExtGState",
        "ca" => opts.opacity.clamp(0.05, 1.0),
        "CA" => opts.opacity.clamp(0.05, 1.0),
    });

    let pages = doc.get_pages();
    let total = pages.len();
    let rad = opts.angle_deg.to_radians();
    let cos = rad.cos();
    let sin = rad.sin();
    let font_size = opts.font_size.max(10.0);
    let wm_bytes = encode_winansi_text(wm_trimmed);
    let wm_text_w = estimate_helvetica_bold_width(&wm_bytes, font_size);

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
        let (vis_w, vis_h) = geom.visual_size();
        let vis_ctm = visual_to_pdf_ctm(geom);
        let mut ops: Vec<Operation> = Vec::new();

        if !wm_bytes.is_empty() {
            // Center the rotated text baseline around visual page center
            let half_w = wm_text_w * 0.5;
            let half_h = font_size * 0.35;
            let tx = vis_w * 0.5 - (half_w * cos - half_h * sin);
            let ty = vis_h * 0.5 - (half_w * sin + half_h * cos);

            ops.push(Operation::new("q", vec![]));
            ops.push(ctm_to_ops(vis_ctm));
            ops.push(Operation::new("gs", vec![Object::Name(b"GSWm".to_vec())]));
            ops.push(Operation::new("BT", vec![]));
            ops.push(Operation::new(
                "rg",
                vec![0.5.into(), 0.5.into(), 0.5.into()],
            ));
            ops.push(Operation::new(
                "Tf",
                vec![Object::Name(b"FWm".to_vec()), font_size.into()],
            ));
            ops.push(Operation::new(
                "Tm",
                vec![
                    cos.into(),
                    sin.into(),
                    (-sin).into(),
                    cos.into(),
                    tx.into(),
                    ty.into(),
                ],
            ));
            ops.push(Operation::new(
                "Tj",
                vec![Object::String(wm_bytes.clone(), StringFormat::Literal)],
            ));
            ops.push(Operation::new("ET", vec![]));
            ops.push(Operation::new("Q", vec![]));
        }

        if opts.add_page_numbers {
            let label = format!("Page {} / {}", page_num, total);
            let label_bytes = encode_winansi_text(&label);
            let label_w = estimate_helvetica_bold_width(&label_bytes, 10.0);
            let nx = ((vis_w - label_w) * 0.5).max(12.0);
            ops.push(Operation::new("q", vec![]));
            ops.push(ctm_to_ops(vis_ctm));
            ops.push(Operation::new("BT", vec![]));
            ops.push(Operation::new(
                "rg",
                vec![0.25.into(), 0.25.into(), 0.25.into()],
            ));
            ops.push(Operation::new(
                "Tf",
                vec![Object::Name(b"FWm".to_vec()), 10.0.into()],
            ));
            ops.push(Operation::new("Td", vec![nx.into(), 22.0.into()]));
            ops.push(Operation::new(
                "Tj",
                vec![Object::String(label_bytes, StringFormat::Literal)],
            ));
            ops.push(Operation::new("ET", vec![]));
            ops.push(Operation::new("Q", vec![]));
        }

        if !ops.is_empty() {
            append_isolated_page_content(&mut doc, page_id, ops)?;
            merge_into_page_resources(
                &mut doc,
                page_id,
                b"Font",
                vec![(b"FWm".to_vec(), Object::Reference(font_id))],
            )?;
            merge_into_page_resources(
                &mut doc,
                page_id,
                b"ExtGState",
                vec![(b"GSWm".to_vec(), Object::Reference(gs_id))],
            )?;
        }
    }

    doc.compress();
    save_doc_atomic(&mut doc, output, cancel)?;
    Ok(total)
}

/// Stamp a signature image onto a specific 1-based page.
#[allow(dead_code)]
pub fn sign_pdf(
    input: &Path,
    sig_image: &Path,
    output: &Path,
    target_page: u32,
    x_pct: f32,
    y_pct: f32,
    width_pt: f32,
) -> Result<()> {
    sign_pdf_cancellable(
        input,
        sig_image,
        output,
        SignaturePlacement {
            target_page,
            x_pct,
            y_pct,
            width_pt,
        },
        None,
    )
}

pub struct SignaturePlacement {
    pub target_page: u32,
    pub x_pct: f32,
    pub y_pct: f32,
    pub width_pt: f32,
}

pub fn sign_pdf_cancellable(
    input: &Path,
    sig_image: &Path,
    output: &Path,
    options: SignaturePlacement,
    cancel: Option<&AtomicBool>,
) -> Result<()> {
    let SignaturePlacement {
        target_page,
        x_pct,
        y_pct,
        width_pt,
    } = options;
    check_cancel(cancel)?;
    let mut doc = load_editable_pdf(input)?;
    let pages = doc.get_pages();
    let page_id = *pages.get(&target_page).ok_or_else(|| {
        anyhow!(
            "Page {} not found (PDF has {} pages)",
            target_page,
            pages.len()
        )
    })?;

    let dyn_img = load_image_with_exif_orientation(sig_image)?;
    let (img_id, w_px, h_px) = add_image_xobject_to_doc(&mut doc, &dyn_img)?;

    let geom = get_page_geometry(&doc, page_id).unwrap_or(PageGeometry {
        x0: 0.0,
        y0: 0.0,
        x1: 595.28,
        y1: 841.89,
        raw_w: 595.28,
        raw_h: 841.89,
        rotate: 0,
    });
    let (pw, ph) = geom.visual_size();
    let aspect = h_px as f32 / w_px.max(1) as f32;
    let draw_w = width_pt.max(20.0).min(pw).min(ph / aspect);
    let draw_h = draw_w * aspect;

    // Keep previous signatures intact when signing the same page again.
    let resources = get_or_create_page_resources(&mut doc, page_id)?;
    let images = doc
        .get_dictionary(resources)?
        .get(b"XObject")
        .ok()
        .and_then(|obj| deref_obj(&doc, obj))
        .and_then(|obj| obj.as_dict().ok());
    let mut name = b"SigImg".to_vec();
    let mut suffix = 1;
    while images.is_some_and(|dict| dict.has(&name)) {
        name = format!("SigImg{suffix}").into_bytes();
        suffix += 1;
    }
    let x = (pw - draw_w).max(0.0) * x_pct.clamp(0.0, 1.0);
    let y = (ph - draw_h).max(0.0) * y_pct.clamp(0.0, 1.0);

    let ctm = mul_ctm([draw_w, 0.0, 0.0, draw_h, x, y], visual_to_pdf_ctm(geom));
    let ops = vec![
        Operation::new("q", vec![]),
        ctm_to_ops(ctm),
        Operation::new("Do", vec![Object::Name(name.clone())]),
        Operation::new("Q", vec![]),
    ];
    append_isolated_page_content(&mut doc, page_id, ops)?;
    merge_into_page_resources(
        &mut doc,
        page_id,
        b"XObject",
        vec![(name, Object::Reference(img_id))],
    )?;

    doc.compress();
    save_doc_atomic(&mut doc, output, cancel)?;
    Ok(())
}

// Add Page Numbers (6 positions, 3 formats, start, font size, margin, range)

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageNumberPosition {
    BottomCenter,
    BottomLeft,
    BottomRight,
    TopCenter,
    TopLeft,
    TopRight,
}

impl PageNumberPosition {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            PageNumberPosition::BottomCenter => "Bottom Center",
            PageNumberPosition::BottomLeft => "Bottom Left",
            PageNumberPosition::BottomRight => "Bottom Right",
            PageNumberPosition::TopCenter => "Top Center",
            PageNumberPosition::TopLeft => "Top Left",
            PageNumberPosition::TopRight => "Top Right",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageNumberFormat {
    NumberOnly,
    PageN,
    OfTotal,
}

impl PageNumberFormat {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            PageNumberFormat::NumberOnly => "1",
            PageNumberFormat::PageN => "Page 1",
            PageNumberFormat::OfTotal => "1/N",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PageNumberOptions {
    pub position: PageNumberPosition,
    pub format: PageNumberFormat,
    pub start_number: u32,
    pub font_size: f32,
    pub margin_pt: f32,
    pub page_range: String,
}

impl Default for PageNumberOptions {
    fn default() -> Self {
        Self {
            position: PageNumberPosition::BottomCenter,
            format: PageNumberFormat::OfTotal,
            start_number: 1,
            font_size: 10.0,
            margin_pt: 22.0,
            page_range: String::new(),
        }
    }
}

pub fn add_page_numbers_advanced_cancellable(
    input: &Path,
    output: &Path,
    opts: &PageNumberOptions,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    check_cancel(cancel)?;
    let mut doc = load_editable_pdf(input)?;
    let pages = doc.get_pages();
    let total_pages = pages.len() as u32;
    if total_pages == 0 {
        bail!("PDF has no pages.");
    }

    let target_pages: HashSet<u32> = if opts.page_range.trim().is_empty() {
        (1..=total_pages).collect()
    } else {
        parse_page_ranges(&opts.page_range, total_pages)?
            .into_iter()
            .collect()
    };

    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica-Bold",
        "Encoding" => "WinAnsiEncoding",
    });

    let font_size = opts.font_size.clamp(6.0, 48.0);
    let margin = opts.margin_pt.clamp(6.0, 144.0);
    let display_total = opts
        .start_number
        .saturating_add(total_pages.saturating_sub(1));
    let mut stamped = 0usize;

    for (page_num, page_id) in pages {
        check_cancel(cancel)?;
        if !target_pages.contains(&page_num) {
            continue;
        }
        let geom = get_page_geometry(&doc, page_id).unwrap_or(PageGeometry {
            x0: 0.0,
            y0: 0.0,
            x1: 595.28,
            y1: 841.89,
            raw_w: 595.28,
            raw_h: 841.89,
            rotate: 0,
        });
        let (vis_w, vis_h) = geom.visual_size();
        let vis_ctm = visual_to_pdf_ctm(geom);
        let display_n = opts.start_number.saturating_add(page_num.saturating_sub(1));
        let label = match opts.format {
            PageNumberFormat::NumberOnly => format!("{}", display_n),
            PageNumberFormat::PageN => format!("Page {}", display_n),
            PageNumberFormat::OfTotal => format!("{}/{}", display_n, display_total),
        };
        let label_bytes = encode_winansi_text(&label);
        let label_w = estimate_helvetica_bold_width(&label_bytes, font_size);

        let nx = match opts.position {
            PageNumberPosition::BottomLeft | PageNumberPosition::TopLeft => margin,
            PageNumberPosition::BottomCenter | PageNumberPosition::TopCenter => {
                ((vis_w - label_w) * 0.5).max(margin * 0.5)
            }
            PageNumberPosition::BottomRight | PageNumberPosition::TopRight => {
                (vis_w - label_w - margin).max(margin * 0.5)
            }
        };
        let ny = match opts.position {
            PageNumberPosition::BottomLeft
            | PageNumberPosition::BottomCenter
            | PageNumberPosition::BottomRight => margin,
            PageNumberPosition::TopLeft
            | PageNumberPosition::TopCenter
            | PageNumberPosition::TopRight => (vis_h - margin - font_size).max(margin),
        };

        let ops = vec![
            Operation::new("q", vec![]),
            ctm_to_ops(vis_ctm),
            Operation::new("BT", vec![]),
            Operation::new("rg", vec![0.25.into(), 0.25.into(), 0.25.into()]),
            Operation::new("Tf", vec![Object::Name(b"FPn".to_vec()), font_size.into()]),
            Operation::new("Td", vec![nx.into(), ny.into()]),
            Operation::new(
                "Tj",
                vec![Object::String(label_bytes, StringFormat::Literal)],
            ),
            Operation::new("ET", vec![]),
            Operation::new("Q", vec![]),
        ];

        append_isolated_page_content(&mut doc, page_id, ops)?;
        merge_into_page_resources(
            &mut doc,
            page_id,
            b"Font",
            vec![(b"FPn".to_vec(), Object::Reference(font_id))],
        )?;
        stamped += 1;
    }

    doc.compress();
    save_doc_atomic(&mut doc, output, cancel)?;
    Ok(stamped)
}

// Advanced Watermark (image watermark, color, position/tile, page range)

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatermarkPosition {
    Center,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Tile,
}

impl WatermarkPosition {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            WatermarkPosition::Center => "Center",
            WatermarkPosition::TopLeft => "Top Left",
            WatermarkPosition::TopRight => "Top Right",
            WatermarkPosition::BottomLeft => "Bottom Left",
            WatermarkPosition::BottomRight => "Bottom Right",
            WatermarkPosition::Tile => "Tile (Grid)",
        }
    }
}

#[derive(Debug, Clone)]
pub struct WatermarkConfig {
    pub text: String,
    pub image_path: Option<PathBuf>,
    pub font_size: f32,
    pub angle_deg: f32,
    pub opacity: f32,
    pub color_rgb: [f32; 3],
    pub position: WatermarkPosition,
    pub page_range: String,
    pub image_scale: f32,
}

impl Default for WatermarkConfig {
    fn default() -> Self {
        Self {
            text: "CONFIDENTIAL".to_string(),
            image_path: None,
            font_size: 46.0,
            angle_deg: 38.0,
            opacity: 0.25,
            color_rgb: [0.45, 0.45, 0.45],
            position: WatermarkPosition::Center,
            page_range: String::new(),
            image_scale: 0.25,
        }
    }
}

pub fn add_watermark_advanced_cancellable(
    input: &Path,
    output: &Path,
    cfg: &WatermarkConfig,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    let wm_trimmed = cfg.text.trim();
    if wm_trimmed.is_empty() && cfg.image_path.is_none() {
        bail!("Enter watermark text or select a watermark image.");
    }
    check_cancel(cancel)?;
    let mut doc = load_editable_pdf(input)?;
    let pages = doc.get_pages();
    let total_pages = pages.len() as u32;
    if total_pages == 0 {
        bail!("PDF has no pages.");
    }

    let target_pages: HashSet<u32> = if cfg.page_range.trim().is_empty() {
        (1..=total_pages).collect()
    } else {
        parse_page_ranges(&cfg.page_range, total_pages)?
            .into_iter()
            .collect()
    };

    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica-Bold",
        "Encoding" => "WinAnsiEncoding",
    });

    let gs_id = doc.add_object(dictionary! {
        "Type" => "ExtGState",
        "ca" => cfg.opacity.clamp(0.05, 1.0),
        "CA" => cfg.opacity.clamp(0.05, 1.0),
    });

    // Optional image watermark XObject
    let img_xobj: Option<(ObjectId, f32, f32)> = if let Some(ref img_path) = cfg.image_path {
        let dyn_img = image::open(img_path)
            .with_context(|| format!("Failed to open watermark image {}", img_path.display()))?;
        let rgba = dyn_img.to_rgba8();
        let (w, h) = rgba.dimensions();
        let mut rgb_raw = Vec::with_capacity((w * h * 3) as usize);
        let mut alpha_raw = Vec::with_capacity((w * h) as usize);
        let mut has_alpha = false;
        for px in rgba.pixels() {
            rgb_raw.push(px[0]);
            rgb_raw.push(px[1]);
            rgb_raw.push(px[2]);
            alpha_raw.push(px[3]);
            if px[3] < 255 {
                has_alpha = true;
            }
        }
        let smask_id = if has_alpha {
            let mut smask_stream = Stream::new(
                dictionary! {
                    "Type" => "XObject",
                    "Subtype" => "Image",
                    "Width" => w as i64,
                    "Height" => h as i64,
                    "ColorSpace" => "DeviceGray",
                    "BitsPerComponent" => 8,
                },
                alpha_raw,
            );
            let _ = smask_stream.compress();
            Some(doc.add_object(smask_stream))
        } else {
            None
        };
        let mut dict = dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => w as i64,
            "Height" => h as i64,
            "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8,
        };
        if let Some(sid) = smask_id {
            dict.set("SMask", Object::Reference(sid));
        }
        let mut img_stream = Stream::new(dict, rgb_raw);
        let _ = img_stream.compress();
        Some((doc.add_object(img_stream), w as f32, h as f32))
    } else {
        None
    };

    let rad = cfg.angle_deg.to_radians();
    let cos = rad.cos();
    let sin = rad.sin();
    let font_size = cfg.font_size.max(10.0);
    let wm_bytes = encode_winansi_text(wm_trimmed);
    let wm_text_w = estimate_helvetica_bold_width(&wm_bytes, font_size);
    let [cr, cg, cb] = cfg.color_rgb;
    let mut stamped = 0usize;

    for (page_num, page_id) in pages {
        check_cancel(cancel)?;
        if !target_pages.contains(&page_num) {
            continue;
        }
        let geom = get_page_geometry(&doc, page_id).unwrap_or(PageGeometry {
            x0: 0.0,
            y0: 0.0,
            x1: 595.28,
            y1: 841.89,
            raw_w: 595.28,
            raw_h: 841.89,
            rotate: 0,
        });
        let (vis_w, vis_h) = geom.visual_size();
        let vis_ctm = visual_to_pdf_ctm(geom);
        let mut ops: Vec<Operation> = Vec::new();

        let anchor_points: Vec<(f32, f32)> = match cfg.position {
            WatermarkPosition::Center => vec![(vis_w * 0.5, vis_h * 0.5)],
            WatermarkPosition::TopLeft => vec![(vis_w * 0.22, vis_h * 0.80)],
            WatermarkPosition::TopRight => vec![(vis_w * 0.78, vis_h * 0.80)],
            WatermarkPosition::BottomLeft => vec![(vis_w * 0.22, vis_h * 0.20)],
            WatermarkPosition::BottomRight => vec![(vis_w * 0.78, vis_h * 0.20)],
            WatermarkPosition::Tile => {
                let mut pts = Vec::new();
                for gy in [0.2_f32, 0.5, 0.8] {
                    for gx in [0.25_f32, 0.75] {
                        pts.push((vis_w * gx, vis_h * gy));
                    }
                }
                pts
            }
        };

        if let Some((_, iw, ih)) = img_xobj {
            let draw_w = (vis_w * cfg.image_scale.clamp(0.05, 0.9)).max(24.0);
            let draw_h = draw_w * (ih / iw.max(1.0));
            for &(ax, ay) in &anchor_points {
                let tx = ax - draw_w * 0.5;
                let ty = ay - draw_h * 0.5;
                ops.push(Operation::new("q", vec![]));
                ops.push(ctm_to_ops(vis_ctm));
                ops.push(Operation::new("gs", vec![Object::Name(b"GSWm".to_vec())]));
                ops.push(Operation::new(
                    "cm",
                    vec![
                        draw_w.into(),
                        0.0.into(),
                        0.0.into(),
                        draw_h.into(),
                        tx.into(),
                        ty.into(),
                    ],
                ));
                ops.push(Operation::new("Do", vec![Object::Name(b"ImWm".to_vec())]));
                ops.push(Operation::new("Q", vec![]));
            }
        } else if !wm_bytes.is_empty() {
            let half_w = wm_text_w * 0.5;
            let half_h = font_size * 0.35;
            for &(ax, ay) in &anchor_points {
                let tx = ax - (half_w * cos - half_h * sin);
                let ty = ay - (half_w * sin + half_h * cos);
                ops.push(Operation::new("q", vec![]));
                ops.push(ctm_to_ops(vis_ctm));
                ops.push(Operation::new("gs", vec![Object::Name(b"GSWm".to_vec())]));
                ops.push(Operation::new("BT", vec![]));
                ops.push(Operation::new(
                    "rg",
                    vec![
                        cr.clamp(0.0, 1.0).into(),
                        cg.clamp(0.0, 1.0).into(),
                        cb.clamp(0.0, 1.0).into(),
                    ],
                ));
                ops.push(Operation::new(
                    "Tf",
                    vec![Object::Name(b"FWm".to_vec()), font_size.into()],
                ));
                ops.push(Operation::new(
                    "Tm",
                    vec![
                        cos.into(),
                        sin.into(),
                        (-sin).into(),
                        cos.into(),
                        tx.into(),
                        ty.into(),
                    ],
                ));
                ops.push(Operation::new(
                    "Tj",
                    vec![Object::String(wm_bytes.clone(), StringFormat::Literal)],
                ));
                ops.push(Operation::new("ET", vec![]));
                ops.push(Operation::new("Q", vec![]));
            }
        }

        if !ops.is_empty() {
            append_isolated_page_content(&mut doc, page_id, ops)?;
            merge_into_page_resources(
                &mut doc,
                page_id,
                b"Font",
                vec![(b"FWm".to_vec(), Object::Reference(font_id))],
            )?;
            merge_into_page_resources(
                &mut doc,
                page_id,
                b"ExtGState",
                vec![(b"GSWm".to_vec(), Object::Reference(gs_id))],
            )?;
            if let Some((img_id, _, _)) = img_xobj {
                merge_into_page_resources(
                    &mut doc,
                    page_id,
                    b"XObject",
                    vec![(b"ImWm".to_vec(), Object::Reference(img_id))],
                )?;
            }
            stamped += 1;
        }
    }

    doc.compress();
    save_doc_atomic(&mut doc, output, cancel)?;
    Ok(stamped)
}
