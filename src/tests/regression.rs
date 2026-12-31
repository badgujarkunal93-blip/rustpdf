use super::*;

fn page(original_page: u32, rotation_delta: i32) -> PageTransform {
    PageTransform {
        original_page,
        rotation_delta,
    }
}

#[test]
fn merge_reorder_split_and_export_keep_page_identity() {
    let dir = TempDirGuard::new("pipeline");
    let a = dir.join("a.pdf");
    let b = dir.join("b.pdf");
    build_simple_pdf(&a, 3, 300., 400., "A");
    build_simple_pdf(&b, 2, 500., 700., "B");
    let sources = [a, b];
    let originals = sources.each_ref().map(|p| fs::read(p).unwrap());
    let merged = dir.join("merged.pdf");
    let ordered = dir.join("ordered.pdf");
    let subset = dir.join("subset.pdf");
    let text = dir.join("pages.txt");
    assert_eq!(merge_pdfs(&sources, &merged).unwrap(), 5);
    assert_eq!(
        transform_pages(
            &merged,
            &ordered,
            &[page(5, 90), page(1, 0), page(3, -90), page(4, 0)]
        )
        .unwrap(),
        4
    );
    assert_eq!(split_pdf(&ordered, "1,3-4", false, &subset).unwrap(), 3);
    assert_eq!(
        inspect_pdf(&subset).unwrap().page_sizes_pt,
        [(700., 500.), (400., 300.), (500., 700.)]
    );
    assert_eq!(
        pdf_engine::pdf_to_text_cancellable(&subset, &text, None).unwrap(),
        (3, 12)
    );
    assert_eq!(
        fs::read_to_string(text).unwrap(),
        "=== Page 1 ===\nB-P2\n\n=== Page 2 ===\nA-P3\n\n=== Page 3 ===\nB-P1\n\n"
    );
    assert_eq!(sources.each_ref().map(|p| fs::read(p).unwrap()), originals);
}

#[test]
fn repeated_document_operations_concurrent_export_cancel_and_retry() {
    let dir = TempDirGuard::new("parallel_export");
    let input = dir.join("shared.pdf");
    build_simple_pdf(&input, 8, 300., 400., "Worker");
    let original = fs::read(&input).unwrap();
    let rounds = stress_rounds();
    std::thread::scope(|scope| {
        for worker in 0..4 {
            let input = &input;
            let output = dir.join(format!("worker-{worker}.txt"));
            scope.spawn(move || {
                fs::write(&output, b"original").unwrap();
                for round in 0..rounds {
                    let n = ((worker + round) % 8 + 1) as u32;
                    let selection = [page(n, 0), page(9 - n, 0)];
                    let before = fs::read(&output).unwrap();
                    let flag = AtomicBool::new(true);
                    let export = || {
                        pdf_engine::pdf_pages_to_text_cancellable(
                            input,
                            &output,
                            &selection,
                            Some(&flag),
                        )
                    };
                    assert!(export().is_err());
                    assert_eq!(fs::read(&output).unwrap(), before);
                    flag.store(false, Ordering::Relaxed);
                    assert_eq!(export().unwrap(), (2, 18));
                    let expected = [n, 9 - n]
                        .map(|p| format!("=== Page {p} ===\nWorker-P{p}\n\n"))
                        .concat();
                    assert_eq!(fs::read_to_string(&output).unwrap(), expected);
                }
            });
        }
    });
    assert_eq!(fs::read(&input).unwrap(), original);
    assert_eq!(fs::read_dir(input.parent().unwrap()).unwrap().count(), 5);
}

// Four solid quadrants give a platform-independent reference without font rasterization.
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod visual {
    use super::*;
    const RED: [u8; 3] = [255, 0, 0];
    const GREEN: [u8; 3] = [0, 255, 0];
    const BLUE: [u8; 3] = [0, 0, 255];
    const YELLOW: [u8; 3] = [255, 255, 0];

    fn fixture(dir: &TempDirGuard) -> PathBuf {
        let path = dir.join("colors.pdf");
        build_simple_pdf(&path, 1, 240., 160., "unused");
        let mut doc = Document::load(&path).unwrap();
        let stream = doc.add_object(Stream::new(
            dictionary! {},
            b"q
1 0 0 rg 0 80 120 80 re f
0 1 0 rg 120 80 120 80 re f
0 0 1 rg 0 0 120 80 re f
1 1 0 rg 120 0 120 80 re f
Q
"
                .to_vec(),
        ));
        let id = doc.get_pages()[&1];
        doc.get_dictionary_mut(id).unwrap().set("Contents", stream);
        doc.save(&path).unwrap();
        path
    }

    fn assert_layout(img: &RgbImage, rotation: i32, masked: bool) {
        let (w, h) = img.dimensions();
        let (aspect, colors) = match rotation {
            0 => (1.5, [RED, GREEN, BLUE, YELLOW]),
            90 => (2. / 3., [BLUE, RED, YELLOW, GREEN]),
            180 => (1.5, [YELLOW, BLUE, GREEN, RED]),
            270 => (2. / 3., [GREEN, YELLOW, RED, BLUE]),
            _ => unreachable!(),
        };
        assert!(
            (w as f32 / h as f32 - aspect).abs() < 0.02,
            "{rotation} degrees: {w}x{h}"
        );
        // Sample cell centers away from antialiased edges and JPEG boundaries.
        for row in 0..16 {
            for col in 0..16 {
                let expected = if masked && (2..6).contains(&col) && (10..14).contains(&row) {
                    [0; 3]
                } else {
                    colors[(row / 8 * 2 + col / 8) as usize]
                };
                let rgb = img
                    .get_pixel((2 * col + 1) * w / 32, (2 * row + 1) * h / 32)
                    .0;
                assert!(
                    rgb.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 20),
                    "{rotation} degrees at {col},{row}: expected {expected:?}, got {rgb:?}"
                );
            }
        }
    }

    fn render(path: &Path, index: usize) -> RgbImage {
        let p = crate::pdf_preview::render_single_pdf_page(path, index, 360).unwrap();
        let rgba = RgbaImage::from_raw(p.width as u32, p.height as u32, p.rgba).unwrap();
        image::DynamicImage::ImageRgba8(rgba).into_rgb8()
    }

    #[test]
    fn duplicate_pages_rotate_independently() {
        let dir = TempDirGuard::new("duplicate_rotation");
        let input = fixture(&dir);
        let out = dir.join("rotated.pdf");
        let angles = [90, 0, 180, 270];
        transform_pages(&input, &out, &angles.map(|a| page(1, a))).unwrap();
        for (idx, angle) in angles.into_iter().enumerate() {
            assert_layout(&render(&out, idx), angle, false);
        }
    }

    #[test]
    fn rotated_redaction_masks_only_selected_region() {
        let dir = TempDirGuard::new("redaction_grid");
        let input = fixture(&dir);
        let rotated = dir.join("rotated.pdf");
        let out = dir.join("masked.pdf");
        transform_pages(&input, &rotated, &[page(1, 90)]).unwrap();
        let mask = pdf_engine::RedactionRect {
            page: 1,
            x0: 0.125,
            y0: 0.625,
            x1: 0.375,
            y1: 0.875,
        };
        pdf_engine::redact_pdf_cancellable(&rotated, &out, &[mask], None).unwrap();
        assert_layout(&render(&out, 0), 90, true);
        assert_layout(&render(&rotated, 0), 90, false);
    }

    #[test]
    fn png_and_jpeg_exports_match_visual_orientation() {
        use pdf_engine::ImageExportFormat::{Jpg, Png};
        let dir = TempDirGuard::new("export_grid");
        let input = fixture(&dir);
        for (format, ext) in [(Png, "png"), (Jpg, "jpg")] {
            for angle in [0, 90, 180, 270] {
                let folder = dir.join(format!("{ext}-{angle}"));
                pdf_engine::pdf_pages_to_images_cancellable(
                    &input,
                    &folder,
                    &[page(1, angle)],
                    format,
                    96,
                    None,
                )
                .unwrap();
                let img = image::open(folder.join(format!("colors_page_001.{ext}")))
                    .unwrap()
                    .into_rgb8();
                assert_layout(&img, angle, false);
            }
        }
    }
}
