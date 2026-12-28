use super::*;
use image::{Rgb, RgbImage};

#[test]
fn invalid_page_boxes_do_not_propagate_nonfinite_dimensions() {
    let doc = Document::new();
    for coords in [
        [f32::NAN, 0., 10., 20.],
        [0., 0., f32::INFINITY, 10.],
        [-f32::MAX, 0., f32::MAX, 10.],
    ] {
        let obj = Object::Array(coords.into_iter().map(|x| Object::Real(x.into())).collect());
        assert!(parse_box_array(&doc, &obj).is_none());
    }
}

fn create_test_png(path: &Path, color: [u8; 3]) {
    let mut img = RgbImage::new(64, 64);
    for pixel in img.pixels_mut() {
        *pixel = Rgb(color);
    }
    img.save(path).unwrap();
}

#[test]
fn test_parse_page_ranges() {
    assert_eq!(parse_page_ranges("1-3, 5", 10).unwrap(), vec![1, 2, 3, 5]);
    assert_eq!(parse_page_ranges("", 3).unwrap(), vec![1, 2, 3]);
    assert!(parse_page_ranges("0-2", 5).is_err());
    assert!(parse_page_ranges("4-2", 5).is_err());
    assert!(parse_page_ranges("1-6", 5).is_err());
    assert!(validate_remove_ranges("", 5).is_err());
    assert!(validate_remove_ranges("1-5", 5).is_err());
    assert_eq!(validate_remove_ranges("2,4", 5).unwrap(), vec![2, 4]);
    assert!(validate_extract_ranges("", 5).is_err());
    assert_eq!(validate_extract_ranges("1, 3", 5).unwrap(), vec![1, 3]);
}

#[test]
fn test_full_pdf_pipeline() {
    let tmp = std::env::temp_dir().join("rustpdf_test_suite");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let img1 = tmp.join("a.png");
    let img2 = tmp.join("b.png");
    create_test_png(&img1, [20, 20, 20]);
    create_test_png(&img2, [220, 220, 220]);

    let pdf_a = tmp.join("a.pdf");
    let pdf_b = tmp.join("b.pdf");
    assert_eq!(
        images_to_pdf(
            &[img1.clone(), img2.clone()],
            &pdf_a,
            PageSizePreset::A4,
            16.0
        )
        .unwrap(),
        2
    );
    assert_eq!(
        images_to_pdf(&[img2], &pdf_b, PageSizePreset::FitToImage, 0.0).unwrap(),
        1
    );

    let merged = tmp.join("merged.pdf");
    assert_eq!(merge_pdfs(&[pdf_a.clone(), pdf_b], &merged).unwrap(), 3);
    let info = inspect_pdf(&merged).unwrap();
    assert_eq!(info.page_count, 3);
    assert_eq!(info.page_sizes_pt.len(), 3);

    let split_out = tmp.join("split.pdf");
    assert_eq!(split_pdf(&merged, "1, 3", false, &split_out).unwrap(), 2);
    assert_eq!(inspect_pdf(&split_out).unwrap().page_count, 2);

    let rotated = tmp.join("rotated.pdf");
    let transforms = vec![
        PageTransform {
            original_page: 2,
            rotation_delta: 90,
        },
        PageTransform {
            original_page: 1,
            rotation_delta: 180,
        },
    ];
    assert_eq!(
        transform_pages(&split_out, &rotated, &transforms).unwrap(),
        2
    );

    let compressed = tmp.join("compressed.pdf");
    let (before, after) = compress_pdf(&rotated, &compressed, CompressionLevel::High).unwrap();
    assert!(before > 0 && after > 0);

    let watermarked = tmp.join("watermarked.pdf");
    let wm_opts = WatermarkOptions {
        text: "TEST".to_string(),
        font_size: 36.0,
        angle_deg: 30.0,
        opacity: 0.3,
        add_page_numbers: true,
    };
    assert_eq!(
        add_watermark_and_numbers(&compressed, &watermarked, &wm_opts).unwrap(),
        2
    );

    let meta_out = tmp.join("meta.pdf");
    let meta = PdfMetadata {
        title: "RustPDF Test".into(),
        author: "RustPDF".into(),
        ..Default::default()
    };
    edit_metadata(&watermarked, &meta_out, &meta).unwrap();
    let meta_info = inspect_pdf(&meta_out).unwrap();
    assert_eq!(meta_info.metadata.title, "RustPDF Test");
    assert_eq!(meta_info.metadata.author, "RustPDF");

    let protected = tmp.join("protected.pdf");
    protect_pdf(&meta_out, &protected, "secret123", "owner123").unwrap();
    let unlocked = tmp.join("unlocked.pdf");
    unlock_pdf(&protected, &unlocked, "secret123").unwrap();
    let unlocked_info = inspect_pdf(&unlocked).unwrap();
    assert_eq!(
        unlocked_info.page_count, 2,
        "unlocked info: {:?}",
        unlocked_info
    );

    let extracted_dir = tmp.join("extracted");
    let img_count = extract_images_from_pdf(&unlocked, &extracted_dir).unwrap();
    assert!(img_count >= 1);

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_all_26_tools_and_edge_cases() {
    use image::{Rgba, RgbaImage};

    let tmp = std::env::temp_dir().join("rustpdf_m1_comprehensive");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    // 1. Transparent RGBA PNG -> images_to_pdf & sign_pdf (must preserve alpha via /SMask)
    let rgba_png = tmp.join("alpha_sig.png");
    {
        let mut img = RgbaImage::new(40, 20);
        for (x, _, px) in img.enumerate_pixels_mut() {
            *px = if x < 20 {
                Rgba([0, 0, 0, 0])
            } else {
                Rgba([194, 94, 49, 255])
            };
        }
        img.save(&rgba_png).unwrap();
    }
    let img_pdf = tmp.join("from_alpha.pdf");
    assert_eq!(
        images_to_pdf(
            std::slice::from_ref(&rgba_png),
            &img_pdf,
            PageSizePreset::A4,
            12.0
        )
        .unwrap(),
        1
    );
    // Verify /SMask was attached
    let d_img = Document::load(&img_pdf).unwrap();
    let has_smask = d_img
        .objects
        .values()
        .any(|o| o.as_stream().map(|s| s.dict.has(b"SMask")).unwrap_or(false));
    assert!(has_smask, "Transparent PNG should emit /SMask");

    // 2. Build a synthetic PDF with:
    //    - Nested /Pages tree with inherited /MediaBox [50 50 645 892], /Rotate 90, /Resources
    //    - Indirect /Font and /XObject dictionaries
    //    - AcroForm + Widget annotation with /AP /N state sub-dict (/Yes / /Off) + /AS /Yes
    let complex_pdf = tmp.join("complex.pdf");
    {
        let mut doc = Document::with_version("1.5");
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
        });
        let font_dict_id = doc.add_object(dictionary! {
            "FExisting" => font_id,
        });
        let res_id = doc.add_object(dictionary! {
            "Font" => font_dict_id,
        });

        // 20x20 RGB FlateDecode image + Indexed 4x4 image
        let rgb_bytes = vec![120u8; 20 * 20 * 3];
        let mut img_stream = Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => 20,
                "Height" => 20,
                "ColorSpace" => "DeviceRGB",
                "BitsPerComponent" => 8,
            },
            rgb_bytes,
        );
        let _ = img_stream.compress();
        let img_id = doc.add_object(img_stream);

        let idx_lookup = vec![255u8, 0, 0, 0, 255, 0];
        let idx_stream = Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => 4,
                "Height" => 4,
                "ColorSpace" => vec![
                    Object::Name(b"Indexed".to_vec()),
                    Object::Name(b"DeviceRGB".to_vec()),
                    Object::Integer(1),
                    Object::String(idx_lookup, StringFormat::Literal),
                ],
                "BitsPerComponent" => 8,
            },
            vec![0, 1, 0, 1, 1, 0, 1, 0, 0, 1, 0, 1, 1, 0, 1, 0],
        );
        let idx_id = doc.add_object(idx_stream);
        let xobj_dict_id = doc.add_object(dictionary! {
            "ImRgb" => img_id,
            "ImIdx" => idx_id,
        });

        let ap_yes_id = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Form",
                "BBox" => vec![0.0.into(), 0.0.into(), 20.0.into(), 20.0.into()],
            },
            b"0 0 20 20 re f\n".to_vec(),
        ));
        let ap_off_id = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Form",
                "BBox" => vec![0.0.into(), 0.0.into(), 20.0.into(), 20.0.into()],
            },
            b"0 0 20 20 re S\n".to_vec(),
        ));
        let ap_n_dict_id = doc.add_object(dictionary! {
            "Yes" => ap_yes_id,
            "Off" => ap_off_id,
        });
        let annot_id = doc.add_object(dictionary! {
            "Type" => "Annot",
            "Subtype" => "Widget",
            "Rect" => vec![100.0.into(), 100.0.into(), 120.0.into(), 120.0.into()],
            "AS" => "Yes",
            "AP" => dictionary! { "N" => ap_n_dict_id },
        });

        let c1 = doc.add_object(Stream::new(dictionary! {}, b"q 2 0 0 2 0 0 cm\n".to_vec()));
        let c2 = doc.add_object(Stream::new(
            dictionary! {},
            b"BT /FExisting 12 Tf 70 70 Td (P2) Tj ET\n".to_vec(),
        ));

        let sub_pages_id = doc.new_object_id();
        let root_pages_id = doc.new_object_id();

        let p1_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => sub_pages_id,
            "Resources" => dictionary! { "XObject" => xobj_dict_id },
            "Contents" => c1,
            "Annots" => vec![Object::Reference(annot_id)],
        });
        let p2_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => sub_pages_id,
            "Contents" => c2,
        });

        doc.objects.insert(
            sub_pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Parent" => root_pages_id,
                "MediaBox" => vec![50.0.into(), 50.0.into(), 645.0.into(), 892.0.into()],
                "Rotate" => 90,
                "Resources" => res_id,
                "Kids" => vec![Object::Reference(p1_id), Object::Reference(p2_id)],
                "Count" => 2,
            }),
        );
        doc.objects.insert(
            root_pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![Object::Reference(sub_pages_id)],
                "Count" => 2,
            }),
        );
        let cat_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => root_pages_id,
            "AcroForm" => dictionary! { "Fields" => vec![Object::Reference(annot_id)] },
        });
        doc.trailer.set("Root", cat_id);
        doc.save(&complex_pdf).unwrap();
    }

    // Inspect checks inherited MediaBox [50 50 645 892] (595x842) swapped by Rotate 90 -> (842, 595)
    let c_info = inspect_pdf(&complex_pdf).unwrap();
    assert_eq!(c_info.page_count, 2);
    assert!((c_info.page_sizes_pt[0].0 - 842.0).abs() < 0.5);
    assert!((c_info.page_sizes_pt[0].1 - 595.0).abs() < 0.5);

    // 3. Watermark + PageNumbers (WinAnsi non-ASCII + preserves indirect Font/XObject + CTM isolation)
    let wm_out = tmp.join("wm.pdf");
    add_watermark_and_numbers(
        &complex_pdf,
        &wm_out,
        &WatermarkOptions {
            text: "CONFIDENTIAL — €100".to_string(),
            font_size: 28.0,
            angle_deg: 45.0,
            opacity: 0.4,
            add_page_numbers: true,
        },
    )
    .unwrap();
    let d_wm = Document::load(&wm_out).unwrap();
    let p1_wm = d_wm.get_pages()[&1];
    assert!(
        d_wm.get_page_fonts(p1_wm)
            .unwrap()
            .contains_key(b"FWm".as_slice()),
        "FWm font must exist"
    );
    // Existing XObject ImRgb must NOT be wiped!
    let res_wm = resolve_resources_chain(&d_wm, p1_wm);
    assert!(res_wm
        .get(b"XObject")
        .unwrap()
        .as_dict()
        .unwrap()
        .has(b"ImRgb"));

    // 4. Sign with transparent PNG (preserves ImRgb XObject & adds SigImg with SMask)
    let signed = tmp.join("signed.pdf");
    sign_pdf(&wm_out, &rgba_png, &signed, 1, 0.8, 0.2, 80.0).unwrap();
    let d_sig = Document::load(&signed).unwrap();
    let res_sig = resolve_resources_chain(&d_sig, d_sig.get_pages()[&1]);
    let xobj_sig = res_sig.get(b"XObject").unwrap().as_dict().unwrap();
    assert!(xobj_sig.has(b"ImRgb"));
    assert!(xobj_sig.has(b"SigImg"));

    // 5. Flatten (bakes /AP /N /Yes into page content and strips /Annots & /AcroForm)
    let flattened = tmp.join("flattened.pdf");
    flatten_pdf(&signed, &flattened).unwrap();
    let d_flat = Document::load(&flattened).unwrap();
    assert!(!d_flat.catalog().unwrap().has(b"AcroForm"));
    let p1_flat = d_flat.get_pages()[&1];
    assert!(!d_flat.get_dictionary(p1_flat).unwrap().has(b"Annots"));
    let p1_flat_content = String::from_utf8_lossy(&d_flat.get_page_content(p1_flat)).to_string();
    assert!(p1_flat_content.contains(&format!("FlatAnnot_{}_0", p1_flat.0)));

    // 6. PagesPerSheet (2-up, non-empty Form XObject Resources)
    let nup_out = tmp.join("nup.pdf");
    assert_eq!(pages_per_sheet(&flattened, &nup_out, 2).unwrap(), 1);
    let d_nup = Document::load(&nup_out).unwrap();
    assert_eq!(d_nup.get_pages().len(), 1);

    // 7. Overlay (multi-page overlay onto complex PDF, no ObjectId collision, prunes dead pages)
    let ov_out = tmp.join("overlay.pdf");
    assert_eq!(overlay_pdf(&complex_pdf, &wm_out, &ov_out).unwrap(), 2);
    assert_eq!(inspect_pdf(&ov_out).unwrap().page_count, 2);

    // 8. Crop & PageSize on rotated/non-zero origin PDF
    let cropped = tmp.join("cropped.pdf");
    crop_pdf(&complex_pdf, &cropped, 20.0, 10.0, 30.0, 15.0).unwrap();
    let crop_info = inspect_pdf(&cropped).unwrap();
    assert!((crop_info.page_sizes_pt[0].0 - (842.0 - 25.0)).abs() < 0.5);
    assert!((crop_info.page_sizes_pt[0].1 - (595.0 - 50.0)).abs() < 0.5);
    assert!(crop_pdf(&complex_pdf, &cropped, 400.0, 400.0, 250.0, 10.0).is_err());

    let resized = tmp.join("resized.pdf");
    resize_pdf_pages(&cropped, &resized, PageSizePreset::Letter).unwrap();
    let r_info = inspect_pdf(&resized).unwrap();
    assert!((r_info.page_sizes_pt[0].0 - 612.0).abs() < 0.5);
    assert!((r_info.page_sizes_pt[0].1 - 792.0).abs() < 0.5);

    // 9. Organize duplicate page + SortPages + Rotate + RemovePages + Split burst
    let org_out = tmp.join("org.pdf");
    transform_pages(
        &complex_pdf,
        &org_out,
        &[
            PageTransform {
                original_page: 1,
                rotation_delta: 0,
            },
            PageTransform {
                original_page: 1,
                rotation_delta: 90,
            },
            PageTransform {
                original_page: 2,
                rotation_delta: 180,
            },
        ],
    )
    .unwrap();
    let org_info = inspect_pdf(&org_out).unwrap();
    assert_eq!(org_info.page_count, 3);
    // Page 1 rotated 0 delta stays 90 deg -> (842, 595); page 2 (dup of 1) +90 -> 180 deg -> (595, 842)
    assert!((org_info.page_sizes_pt[0].0 - 842.0).abs() < 0.5);
    assert!((org_info.page_sizes_pt[1].0 - 595.0).abs() < 0.5);

    let sorted = tmp.join("sorted.pdf");
    sort_pages_mode(&org_out, &sorted, SortMode::Reverse).unwrap();
    assert_eq!(inspect_pdf(&sorted).unwrap().page_count, 3);

    let rot_bulk = tmp.join("rot_bulk.pdf");
    assert_eq!(rotate_pages_bulk(&sorted, &rot_bulk, "1,3", 90).unwrap(), 2);

    let rem_out = tmp.join("removed.pdf");
    assert_eq!(remove_pages(&rot_bulk, &rem_out, "2").unwrap(), 1);
    assert_eq!(inspect_pdf(&rem_out).unwrap().page_count, 2);

    let burst_dir = tmp.join("burst");
    assert_eq!(split_pdf(&rem_out, "", true, &burst_dir).unwrap(), 2);
    // Second burst into same dir must not overwrite existing files
    assert_eq!(split_pdf(&rem_out, "", true, &burst_dir).unwrap(), 2);
    assert_eq!(fs::read_dir(&burst_dir).unwrap().count(), 4);

    // 10. Merge preserves page order even with reversed ObjectIds
    let m1 = tmp.join("m1.pdf");
    let m2 = tmp.join("m2.pdf");
    images_to_pdf(
        std::slice::from_ref(&rgba_png),
        &m1,
        PageSizePreset::A4,
        0.0,
    )
    .unwrap();
    images_to_pdf(
        std::slice::from_ref(&rgba_png),
        &m2,
        PageSizePreset::Letter,
        0.0,
    )
    .unwrap();
    let m_out = tmp.join("merged_order.pdf");
    merge_pdfs(&[m1.clone(), m2.clone()], &m_out).unwrap();
    let m_info = inspect_pdf(&m_out).unwrap();
    assert!((m_info.page_sizes_pt[0].0 - 595.28).abs() < 0.5);
    assert!((m_info.page_sizes_pt[1].0 - 612.0).abs() < 0.5);

    // 11. ExtractImages (RGB + Indexed + skips /SMask standalone)
    let ex_dir = tmp.join("ex_imgs");
    let ex_count = extract_images_from_pdf(&complex_pdf, &ex_dir).unwrap();
    assert_eq!(ex_count, 2);

    // 12. Metadata (Unicode UTF-16BE) + Bookmarks (Unicode UTF-16BE) + RemoveMetadata
    let meta_pdf = tmp.join("meta_u.pdf");
    edit_metadata(
        &m_out,
        &meta_pdf,
        &PdfMetadata {
            title: "Résumé — 测试 €".into(),
            author: "Ångström".into(),
            subject: "Subj".into(),
            keywords: "k1, k2".into(),
            creator: "Creator".into(),
            producer: "Producer".into(),
        },
    )
    .unwrap();
    let mi = inspect_pdf(&meta_pdf).unwrap();
    assert_eq!(mi.metadata.title, "Résumé — 测试 €");
    assert_eq!(mi.metadata.author, "Ångström");

    let bm_pdf = tmp.join("bm.pdf");
    edit_bookmarks(
        &meta_pdf,
        &bm_pdf,
        &[("Intro — 序章".into(), 1), ("Page Two".into(), 2)],
    )
    .unwrap();
    let bi = inspect_pdf(&bm_pdf).unwrap();
    assert_eq!(
        flatten_bookmarks(&bi.bookmarks),
        vec![("Intro — 序章".to_string(), 1), ("Page Two".to_string(), 2)]
    );
    assert!(edit_bookmarks(&meta_pdf, &bm_pdf, &[("Bad".into(), 99)]).is_err());

    let clean_pdf = tmp.join("clean.pdf");
    remove_metadata(&bm_pdf, &clean_pdf).unwrap();
    assert!(inspect_pdf(&clean_pdf).unwrap().metadata.title.is_empty());

    // 13. WebOptimize + Compare + Repair + Atomic in-place overwrite
    let web_pdf = tmp.join("web.pdf");
    let (wb, wa) = web_optimize_pdf(&complex_pdf, &web_pdf).unwrap();
    assert!(wb > 0 && wa > 0);
    let cmp = compare_pdfs(&complex_pdf, &meta_pdf).unwrap();
    assert!(cmp.differences.len() >= 2);

    // In-place atomic overwrite
    let inplace = tmp.join("inplace.pdf");
    fs::copy(&bm_pdf, &inplace).unwrap();
    rotate_pages_bulk(&inplace, &inplace, "1", 90).unwrap();
    assert_eq!(inspect_pdf(&inplace).unwrap().page_count, 2);

    // Repair damaged xref
    let damaged = tmp.join("damaged.pdf");
    let mut raw_bytes = fs::read(&bm_pdf).unwrap();
    if let Some(pos) = raw_bytes.windows(4).rposition(|w| w == b"xref") {
        raw_bytes[pos + 5] = b'X';
    }
    fs::write(&damaged, &raw_bytes).unwrap();
    let repaired = tmp.join("repaired.pdf");
    assert_eq!(repair_pdf(&damaged, &repaired).unwrap(), 2);

    // 14. Encryption guard + Protect/Unlock + CancelFlag
    let enc_pdf = tmp.join("enc.pdf");
    protect_pdf(&bm_pdf, &enc_pdf, "pass123", "own123").unwrap();
    assert!(protect_pdf(&enc_pdf, &tmp.join("enc2.pdf"), "a", "b").is_err());
    assert!(compress_pdf(&enc_pdf, &tmp.join("c_enc.pdf"), CompressionLevel::Low).is_err());
    assert!(unlock_pdf(&enc_pdf, &tmp.join("bad_unlock.pdf"), "wrong").is_err());
    let unl_pdf = tmp.join("unl.pdf");
    unlock_pdf(&enc_pdf, &unl_pdf, "pass123").unwrap();
    assert!(!inspect_pdf(&unl_pdf).unwrap().is_encrypted);

    let cancel = Arc::new(AtomicBool::new(true));
    let sentinel = tmp.join("should_not_change.pdf");
    fs::write(&sentinel, b"ORIGINAL").unwrap();
    assert!(
        compress_pdf_cancellable(&bm_pdf, &sentinel, CompressionLevel::Low, Some(&cancel)).is_err()
    );
    assert_eq!(fs::read(&sentinel).unwrap(), b"ORIGINAL");

    // 15. Real-world UHV-II_Lab_Test_Reports.pdf check if present in parent dir
    let sample = Path::new("..").join("UHV-II_Lab_Test_Reports.pdf");
    if sample.exists() {
        let s_info = inspect_pdf(&sample).unwrap();
        assert_eq!(s_info.page_count, 11);

        let sample_ex = tmp.join("sample_ex");
        let n_ex = extract_images_from_pdf(&sample, &sample_ex).unwrap();
        assert_eq!(
            n_ex, 11,
            "Expected 11 RGB images (CCITTFaxDecode SMasks skipped)"
        );

        let s_prot = tmp.join("sample_prot.pdf");
        protect_pdf(&sample, &s_prot, "u123", "o123").unwrap();
        let prot_size = fs::metadata(&s_prot).unwrap().len();
        assert!(
            prot_size < s_info.file_size_bytes * 2,
            "protect_pdf bloated sample to {} bytes",
            prot_size
        );
        let s_unl = tmp.join("sample_unl.pdf");
        unlock_pdf(&s_prot, &s_unl, "u123").unwrap();
        assert_eq!(inspect_pdf(&s_unl).unwrap().page_count, 11);

        let s_comp_med = tmp.join("sample_med.pdf");
        let (sb, sa_med) = compress_pdf(&sample, &s_comp_med, CompressionLevel::Medium).unwrap();
        assert!(
            sa_med < sb,
            "Medium compression should shrink sample ({} -> {})",
            sb,
            sa_med
        );
    }

    let _ = fs::remove_dir_all(&tmp);
}

#[cfg(test)]
mod recovery_tests {
    use super::*;
    use std::io::Write;
    use std::sync::Mutex;

    #[test]
    fn batch_panic_cleans_partial_output_and_finishes_other_files() {
        let dir = crate::tests::TempDirGuard::new("batch_panic");
        let files = [dir.join("bad.pdf"), dir.join("good.pdf")];
        fs::write(&files[0], b"original").unwrap();
        let states = Mutex::new(vec![BatchStatus::Pending; 2]);
        run_batch_parallel(
            &files,
            |path| {
                save_with_writer(path, None, |writer| {
                    writer.write_all(b"new")?;
                    writer.flush()?;
                    if path == files[0] {
                        panic!("simulated failure");
                    }
                    Ok(())
                })?;
                Ok("saved".into())
            },
            |i, status| states.lock().unwrap()[i] = status,
        );
        let states = states.into_inner().unwrap();
        assert!(matches!(states[0], BatchStatus::Failed(_)));
        assert!(matches!(states[1], BatchStatus::Done(_)));
        assert_eq!(fs::read(&files[0]).unwrap(), b"original");
        assert_eq!(fs::read(&files[1]).unwrap(), b"new");
        assert_eq!(fs::read_dir(files[0].parent().unwrap()).unwrap().count(), 2);
    }

    #[test]
    fn cancellation_after_commit_keeps_completed_status() {
        let cancel = Arc::new(AtomicBool::new(false));
        let state = Mutex::new(BatchStatus::Pending);
        run_batch_parallel_cancellable(
            &[PathBuf::from("done.pdf")],
            cancel.clone(),
            |_| {
                cancel.store(true, Ordering::Relaxed);
                Ok("saved".into())
            },
            |_, status| *state.lock().unwrap() = status,
        );
        assert!(matches!(state.into_inner().unwrap(), BatchStatus::Done(_)));
    }
}
