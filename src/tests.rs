use crate::app::{RustPdfApp, Tool};
use crate::icons;
use crate::pdf_engine::{
    self, add_watermark_and_numbers, compare_pdfs, compress_pdf, compress_pdf_cancellable,
    crop_pdf, edit_bookmarks, edit_metadata, extract_images_from_pdf, flatten_bookmarks,
    flatten_pdf, images_to_pdf, inspect_pdf, merge_pdfs, overlay_pdf, pages_per_sheet,
    parse_page_ranges, protect_pdf, remove_metadata, remove_pages, repair_pdf, resize_pdf_pages,
    rotate_pages_bulk, sign_pdf, sort_pages_mode, split_pdf, transform_pages, unlock_pdf,
    validate_extract_ranges, validate_remove_ranges, web_optimize_pdf, Bookmark, CompressionLevel,
    PageSizePreset, PageTransform, PdfInfo, PdfMetadata, SortMode, WatermarkOptions,
};
use crate::pdf_preview::{render_pdf_pages, render_pdf_preview};
use crate::theme::Palette;
use egui::Color32;
use image::{ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use lopdf::{dictionary, Document, Object, ObjectId, Stream, StringFormat};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

pub(crate) struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    pub(crate) fn new(label: &str) -> Self {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "rustpdf_m4_{}_{}_{}",
            label,
            std::process::id(),
            seq
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp test dir");
        Self { path }
    }

    pub(crate) fn join(&self, name: impl AsRef<Path>) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn write_solid_png(path: &Path, w: u32, h: u32, rgb: [u8; 3]) {
    let mut img = RgbImage::new(w, h);
    for px in img.pixels_mut() {
        *px = Rgb(rgb);
    }
    img.save_with_format(path, ImageFormat::Png)
        .expect("save png");
}

fn write_gradient_jpeg(path: &Path, w: u32, h: u32) {
    let mut img = RgbImage::new(w, h);
    for (x, y, px) in img.enumerate_pixels_mut() {
        *px = Rgb([(x % 255) as u8, (y % 255) as u8, ((x + y) % 255) as u8]);
    }
    img.save_with_format(path, ImageFormat::Jpeg)
        .expect("save jpeg");
}

fn write_transparent_rgba_png(path: &Path, w: u32, h: u32) {
    let mut img = RgbaImage::new(w, h);
    for (x, y, px) in img.enumerate_pixels_mut() {
        *px = if x < w / 2 {
            Rgba([0, 0, 0, 0])
        } else {
            Rgba([194, 94, 49, if y < h / 2 { 128 } else { 255 }])
        };
    }
    img.save_with_format(path, ImageFormat::Png)
        .expect("save rgba png");
}

/// Build a synthetic multi-page PDF with:
/// - Nested `/Pages` tree with inherited `/MediaBox [50 50 645 892]`, `/Rotate` (indirect ref on p1), `/Resources`
/// - Indirect `/Font` and `/XObject` dictionaries
/// - Lossless RGB `FlateDecode` image, `DCTDecode` JPEG image, `Indexed` 4x4 image, and `/SMask` stream
/// - Unbalanced `q` CTM in page 1 content stream
/// - AcroForm + Widget annotations: direct `/AP /N` stream AND `/AP /N` state sub-dictionary (`/Yes`/`/Off` with `/AS /Yes`)
/// - `/Outlines` with both `/Dest` and `/A << /S /GoTo /D ... >>`
fn build_complex_synthetic_pdf(path: &Path) {
    let mut doc = Document::with_version("1.5");

    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let font_dict_id = doc.add_object(dictionary! {
        "FExisting" => font_id,
    });
    let gs_existing_id = doc.add_object(dictionary! {
        "Type" => "ExtGState",
        "ca" => 0.9,
    });
    let gs_dict_id = doc.add_object(dictionary! {
        "GSExisting" => gs_existing_id,
    });
    let inherited_res_id = doc.add_object(dictionary! {
        "Font" => font_dict_id,
        "ExtGState" => gs_dict_id,
    });

    // 96x96 RGB lossless FlateDecode image with an 8-bit FlateDecode SMask
    let mut rgb_raw = Vec::with_capacity(96 * 96 * 3);
    let mut mask_raw = Vec::with_capacity(96 * 96);
    for y in 0..96u32 {
        for x in 0..96u32 {
            rgb_raw.extend_from_slice(&[((x * 3) % 256) as u8, ((y * 5) % 256) as u8, 180]);
            mask_raw.push(if x < 48 { 0 } else { 255 });
        }
    }
    let mut smask_stream = Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => 96,
            "Height" => 96,
            "ColorSpace" => "DeviceGray",
            "BitsPerComponent" => 8,
        },
        mask_raw,
    );
    let _ = smask_stream.compress();
    let smask_id = doc.add_object(smask_stream);

    let mut rgb_stream = Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => 96,
            "Height" => 96,
            "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8,
            "SMask" => smask_id,
        },
        rgb_raw,
    );
    let _ = rgb_stream.compress();
    let rgb_img_id = doc.add_object(rgb_stream);

    // Embedded JPEG (DCTDecode) image
    let mut jpeg_img = RgbImage::new(64, 64);
    for (x, y, p) in jpeg_img.enumerate_pixels_mut() {
        *p = Rgb([(x * 4) as u8, (y * 4) as u8, 90]);
    }
    let mut jpeg_buf = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg_buf, 85);
    enc.encode(jpeg_img.as_raw(), 64, 64, image::ExtendedColorType::Rgb8)
        .expect("encode jpeg");
    let dct_img_id = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => 64,
            "Height" => 64,
            "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8,
            "Filter" => "DCTDecode",
        },
        jpeg_buf,
    ));

    // Indexed 4x4 image
    let idx_lookup = vec![255u8, 0, 0, 0, 255, 0, 0, 0, 255];
    let idx_img_id = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => 4,
            "Height" => 4,
            "ColorSpace" => vec![
                Object::Name(b"Indexed".to_vec()),
                Object::Name(b"DeviceRGB".to_vec()),
                Object::Integer(2),
                Object::String(idx_lookup, StringFormat::Literal),
            ],
            "BitsPerComponent" => 8,
        },
        vec![0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2, 0],
    ));

    let xobj_dict_id = doc.add_object(dictionary! {
        "ImRgb" => rgb_img_id,
        "ImJpg" => dct_img_id,
        "ImIdx" => idx_img_id,
    });

    // Annotations with /AP /N + /AS state sub-dict AND direct /AP /N stream
    let ap_yes_id = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Form",
            "BBox" => vec![0.0.into(), 0.0.into(), 20.0.into(), 20.0.into()],
            "Matrix" => vec![1.0.into(), 0.0.into(), 0.0.into(), 1.0.into(), 0.0.into(), 0.0.into()],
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
    let ap_n_state_dict_id = doc.add_object(dictionary! {
        "Yes" => ap_yes_id,
        "Off" => ap_off_id,
    });
    let widget_checkbox_id = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Widget",
        "Rect" => vec![100.0.into(), 100.0.into(), 120.0.into(), 120.0.into()],
        "AS" => "Yes",
        "AP" => dictionary! { "N" => ap_n_state_dict_id },
    });

    let ap_text_id = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Form",
            "BBox" => vec![0.0.into(), 0.0.into(), 120.0.into(), 24.0.into()],
        },
        b"BT /FExisting 12 Tf 2 6 Td (Filled) Tj ET\n".to_vec(),
    ));
    let widget_text_id = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Widget",
        "Rect" => vec![140.0.into(), 100.0.into(), 260.0.into(), 124.0.into()],
        "AP" => dictionary! { "N" => ap_text_id },
    });

    // Page 1 intentionally leaves an unbalanced `q` + scaled CTM
    let c1 = doc.add_object(Stream::new(
        dictionary! {},
        b"q 2 0 0 2 10 10 cm /ImRgb Do\n".to_vec(),
    ));
    let c2 = doc.add_object(Stream::new(
        dictionary! {},
        b"BT /FExisting 12 Tf 70 70 Td (Page 2) Tj ET\n".to_vec(),
    ));
    let c3 = doc.add_object(Stream::new(
        dictionary! {},
        b"BT /FExisting 12 Tf 70 70 Td (Page 3) Tj ET\n".to_vec(),
    ));

    let indirect_rot_90_id = doc.add_object(Object::Integer(90));
    let indirect_mb_id = doc.add_object(vec![50.0.into(), 50.0.into(), 645.0.into(), 892.0.into()]);

    let sub_pages_id = doc.new_object_id();
    let root_pages_id = doc.new_object_id();

    let p1_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => sub_pages_id,
        "Rotate" => indirect_rot_90_id,
        "Resources" => dictionary! { "XObject" => xobj_dict_id },
        "Contents" => c1,
        "Annots" => vec![Object::Reference(widget_checkbox_id), Object::Reference(widget_text_id)],
    });
    let p2_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => sub_pages_id,
        "Contents" => c2,
    });
    let p3_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => sub_pages_id,
        "Rotate" => 180,
        "Contents" => c3,
    });

    doc.objects.insert(
        sub_pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Parent" => root_pages_id,
            "MediaBox" => indirect_mb_id,
            "Resources" => inherited_res_id,
            "Kids" => vec![Object::Reference(p1_id), Object::Reference(p2_id), Object::Reference(p3_id)],
            "Count" => 3,
        }),
    );
    doc.objects.insert(
        root_pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(sub_pages_id)],
            "Count" => 3,
        }),
    );

    // Outlines: item 1 uses direct /Dest, item 2 uses /A << /S /GoTo /D ... >>
    let outlines_id = doc.new_object_id();
    let item1_id = doc.new_object_id();
    let item2_id = doc.new_object_id();
    doc.objects.insert(
        item1_id,
        Object::Dictionary(dictionary! {
            "Title" => Object::string_literal("Direct Dest"),
            "Parent" => outlines_id,
            "Dest" => vec![Object::Reference(p1_id), Object::Name(b"Fit".to_vec())],
            "Next" => item2_id,
        }),
    );
    doc.objects.insert(
        item2_id,
        Object::Dictionary(dictionary! {
            "Title" => Object::string_literal("GoTo Action"),
            "Parent" => outlines_id,
            "Prev" => item1_id,
            "A" => dictionary! {
                "S" => "GoTo",
                "D" => vec![Object::Reference(p3_id), Object::Name(b"Fit".to_vec())],
            },
        }),
    );
    doc.objects.insert(
        outlines_id,
        Object::Dictionary(dictionary! {
            "Type" => "Outlines",
            "First" => item1_id,
            "Last" => item2_id,
            "Count" => 2,
        }),
    );

    let cat_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => root_pages_id,
        "Outlines" => outlines_id,
        "PieceInfo" => dictionary! { "App" => "Private" },
        "AcroForm" => dictionary! {
            "Fields" => vec![Object::Reference(widget_checkbox_id), Object::Reference(widget_text_id)],
        },
    });
    doc.trailer.set("Root", cat_id);
    doc.save(path).expect("save synthetic pdf");
}

fn build_simple_pdf(path: &Path, page_count: usize, width: f32, height: f32, tag: &str) {
    let mut doc = Document::with_version("1.5");
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let pages_id = doc.new_object_id();
    let mut kids = Vec::new();
    for i in 0..page_count {
        let content = Stream::new(
            dictionary! {},
            format!("BT /F1 14 Tf 40 40 Td ({}-P{}) Tj ET", tag, i + 1).into_bytes(),
        );
        let cid = doc.add_object(content);
        let pid = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.0.into(), 0.0.into(), width.into(), height.into()],
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id } },
            "Contents" => cid,
        });
        kids.push(Object::Reference(pid));
    }
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => page_count as u32,
        }),
    );
    let cat_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", cat_id);
    doc.save(path).expect("save simple pdf");
}

fn build_pdf_with_1bit_mask(path: &Path) {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    // 1-bit monochrome ImageMask (72x72) + 8-bit RGB image with custom /Decode
    let mask_data = vec![0xAAu8; (72 / 8) * 72];
    let mut mask_stream = Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => 72,
            "Height" => 72,
            "ImageMask" => true,
            "BitsPerComponent" => 1,
        },
        mask_data,
    );
    let _ = mask_stream.compress();
    let mask_id = doc.add_object(mask_stream);

    let mut base_stream = Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => 72,
            "Height" => 72,
            "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8,
            "Decode" => vec![1.0.into(), 0.0.into(), 1.0.into(), 0.0.into(), 1.0.into(), 0.0.into()],
            "Mask" => mask_id,
        },
        vec![140u8; 72 * 72 * 3],
    );
    let _ = base_stream.compress();
    let base_id = doc.add_object(base_stream);

    let cid = doc.add_object(Stream::new(
        dictionary! {},
        b"q 72 0 0 72 0 0 cm /Im1 Do Q".to_vec(),
    ));
    let pid = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.0.into(), 0.0.into(), 200.0.into(), 200.0.into()],
        "Resources" => dictionary! { "XObject" => dictionary! { "Im1" => base_id } },
        "Contents" => cid,
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(pid)],
            "Count" => 1,
        }),
    );
    let cat_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", cat_id);
    doc.save(path).expect("save masked pdf");
}

fn page_resources_merged(doc: &Document, page_id: ObjectId) -> lopdf::Dictionary {
    let mut out = lopdf::Dictionary::new();
    let mut chain = Vec::new();
    let mut cur = page_id;
    for _ in 0..32 {
        let Ok(d) = doc.get_dictionary(cur) else {
            break;
        };
        if let Ok(r) = d.get(b"Resources") {
            let resolved = match r {
                Object::Reference(id) => doc.get_dictionary(*id).ok().cloned(),
                Object::Dictionary(dict) => Some(dict.clone()),
                _ => None,
            };
            if let Some(dict) = resolved {
                chain.push(dict);
            }
        }
        let Ok(parent) = d.get(b"Parent").and_then(Object::as_reference) else {
            break;
        };
        cur = parent;
    }
    for d in chain.into_iter().rev() {
        for (k, v) in d.iter() {
            let sub_dict = match v {
                Object::Reference(id) => doc.get_dictionary(*id).ok().cloned(),
                Object::Dictionary(sd) => Some(sd.clone()),
                _ => None,
            };
            if let Some(src_sub) = sub_dict {
                let mut dst_sub = out
                    .get(k)
                    .ok()
                    .and_then(|o| o.as_dict().ok())
                    .cloned()
                    .unwrap_or_default();
                for (sk, sv) in src_sub.iter() {
                    dst_sub.set(sk.clone(), sv.clone());
                }
                out.set(k.clone(), Object::Dictionary(dst_sub));
            } else {
                out.set(k.clone(), v.clone());
            }
        }
    }
    out
}

// ===========================================================================
// 1. All 26 PDF Tools End-to-End Acceptance Tests
// ===========================================================================

#[test]
fn m4_tool_01_organize_preserves_inheritance_duplicates_and_rotations() {
    let dir = TempDirGuard::new("t01_organize");
    let src = dir.join("complex.pdf");
    build_complex_synthetic_pdf(&src);

    let out = dir.join("organized.pdf");
    let transforms = vec![
        PageTransform {
            original_page: 3,
            rotation_delta: 90,
        }, // 180 + 90 = 270 -> (842, 595)
        PageTransform {
            original_page: 1,
            rotation_delta: 0,
        }, // indirect 90 -> (842, 595)
        PageTransform {
            original_page: 1,
            rotation_delta: 90,
        }, // duplicate +90 = 180 -> (595, 842)
    ];
    assert_eq!(transform_pages(&src, &out, &transforms).unwrap(), 3);

    let info = inspect_pdf(&out).unwrap();
    assert_eq!(info.page_count, 3);
    assert!((info.page_sizes_pt[0].0 - 842.0).abs() < 0.5);
    assert!((info.page_sizes_pt[1].0 - 842.0).abs() < 0.5);
    assert!((info.page_sizes_pt[2].0 - 595.0).abs() < 0.5);

    // Inherited /Font from nested /Pages must be materialized onto page 1 (which came from p3)
    let doc = Document::load(&out).unwrap();
    let p1 = doc.get_pages()[&1];
    assert!(doc
        .get_page_fonts(p1)
        .unwrap()
        .contains_key(b"FExisting".as_slice()));

    // Empty transform list must fail cleanly
    assert!(transform_pages(&src, &dir.join("empty.pdf"), &[]).is_err());
}

#[test]
fn m4_tool_02_merge_preserves_strict_page_order_with_reversed_object_ids() {
    let dir = TempDirGuard::new("t02_merge");
    let a = dir.join("a.pdf");
    let b = dir.join("b.pdf");
    let c = dir.join("c.pdf");

    // Create a PDF whose page 1 has a HIGHER ObjectId than page 2 to catch ObjectId sorting bugs
    {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let c2 = doc.add_object(Stream::new(dictionary! {}, b"BT (Second) Tj ET".to_vec()));
        let p2 = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.0.into(), 0.0.into(), 300.0.into(), 400.0.into()],
            "Contents" => c2,
        });
        let c1 = doc.add_object(Stream::new(dictionary! {}, b"BT (First) Tj ET".to_vec()));
        let p1 = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.0.into(), 0.0.into(), 500.0.into(), 700.0.into()],
            "Contents" => c1,
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![Object::Reference(p1), Object::Reference(p2)],
                "Count" => 2,
            }),
        );
        let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", cat);
        doc.save(&a).unwrap();
    }
    build_complex_synthetic_pdf(&b);
    build_simple_pdf(&c, 1, 612.0, 792.0, "C");

    let out = dir.join("merged.pdf");
    assert_eq!(merge_pdfs(&[a, b, c], &out).unwrap(), 6);
    let info = inspect_pdf(&out).unwrap();
    assert_eq!(info.page_count, 6);
    assert!((info.page_sizes_pt[0].0 - 500.0).abs() < 0.5);
    assert!((info.page_sizes_pt[1].0 - 300.0).abs() < 0.5);
    // Page 3 from complex.pdf (p1 with Rotate 90 & inherited MediaBox [50 50 645 892]) -> (842, 595)
    assert!((info.page_sizes_pt[2].0 - 842.0).abs() < 0.5);
    // Page 6 from c.pdf -> Letter (612, 792)
    assert!((info.page_sizes_pt[5].0 - 612.0).abs() < 0.5);
    assert!(merge_pdfs(&[], &dir.join("empty_m.pdf")).is_err());
}

#[test]
fn m4_tool_03_and_04_split_burst_and_extract_pages() {
    let dir = TempDirGuard::new("t03_04_split_extract");
    let src = dir.join("src.pdf");
    build_complex_synthetic_pdf(&src);

    // Tool 3: Split (range + burst_all with collision-safe directory output)
    let split_out = dir.join("split_range.pdf");
    assert_eq!(split_pdf(&src, "1, 3", false, &split_out).unwrap(), 2);
    assert_eq!(inspect_pdf(&split_out).unwrap().page_count, 2);

    let burst_dir = dir.join("burst");
    assert_eq!(split_pdf(&src, "", true, &burst_dir).unwrap(), 3);
    assert_eq!(split_pdf(&src, "", true, &burst_dir).unwrap(), 3);
    let burst_files: Vec<_> = fs::read_dir(&burst_dir).unwrap().collect();
    assert_eq!(
        burst_files.len(),
        6,
        "Second burst must not overwrite first burst"
    );

    // Tool 4: ExtractPages validation + subset extraction
    assert!(validate_extract_ranges("", 3).is_err());
    assert!(validate_extract_ranges("0-2", 3).is_err());
    assert!(validate_extract_ranges("2-9", 3).is_err());
    let picked = validate_extract_ranges("2-3", 3).unwrap();
    assert_eq!(picked, vec![2, 3]);
    let extract_out = dir.join("extracted.pdf");
    assert_eq!(split_pdf(&src, "2-3", false, &extract_out).unwrap(), 2);
    let info = inspect_pdf(&extract_out).unwrap();
    assert_eq!(info.page_count, 2);
    // Page 2 in complex.pdf had inherited 595x842, Page 3 had Rotate 180 -> 595x842
    assert!((info.page_sizes_pt[0].0 - 595.0).abs() < 0.5);
}

#[test]
fn m4_tool_05_remove_pages_and_validation() {
    let dir = TempDirGuard::new("t05_remove");
    let src = dir.join("src.pdf");
    build_simple_pdf(&src, 4, 595.0, 842.0, "Rem");

    assert!(validate_remove_ranges("", 4).is_err());
    assert!(validate_remove_ranges("1-4", 4).is_err());
    assert!(remove_pages(&src, &dir.join("bad.pdf"), "1-4").is_err());

    let out = dir.join("removed.pdf");
    assert_eq!(remove_pages(&src, &out, "2, 4").unwrap(), 2);
    assert_eq!(inspect_pdf(&out).unwrap().page_count, 2);
}

#[test]
fn m4_tool_06_sort_pages_all_modes() {
    let dir = TempDirGuard::new("t06_sort");
    let src = dir.join("src.pdf");
    // Give each page distinct width (100, 200, 300, 400) so order is observable via inspect_pdf
    {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let mut kids = Vec::new();
        for w in [100.0_f32, 200.0, 300.0, 400.0] {
            let pid = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.0.into(), 0.0.into(), w.into(), 500.0.into()],
            });
            kids.push(Object::Reference(pid));
        }
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => kids,
                "Count" => 4,
            }),
        );
        let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", cat);
        doc.save(&src).unwrap();
    }

    let rev = dir.join("rev.pdf");
    sort_pages_mode(&src, &rev, SortMode::Reverse).unwrap();
    let rev_w: Vec<f32> = inspect_pdf(&rev)
        .unwrap()
        .page_sizes_pt
        .into_iter()
        .map(|s| s.0)
        .collect();
    assert_eq!(rev_w, vec![400.0, 300.0, 200.0, 100.0]);

    let odd = dir.join("odd.pdf");
    sort_pages_mode(&src, &odd, SortMode::OddFirst).unwrap();
    let odd_w: Vec<f32> = inspect_pdf(&odd)
        .unwrap()
        .page_sizes_pt
        .into_iter()
        .map(|s| s.0)
        .collect();
    assert_eq!(odd_w, vec![100.0, 300.0, 200.0, 400.0]);

    let even = dir.join("even.pdf");
    sort_pages_mode(&src, &even, SortMode::EvenFirst).unwrap();
    let even_w: Vec<f32> = inspect_pdf(&even)
        .unwrap()
        .page_sizes_pt
        .into_iter()
        .map(|s| s.0)
        .collect();
    assert_eq!(even_w, vec![200.0, 400.0, 100.0, 300.0]);
}

#[test]
fn m4_tool_07_rotate_pages_bulk_selective_and_indirect() {
    let dir = TempDirGuard::new("t07_rotate");
    let src = dir.join("complex.pdf");
    build_complex_synthetic_pdf(&src);

    let out = dir.join("rotated.pdf");
    // Page 1 starts at indirect Rotate=90 (842x595); +90 -> 180 (595x842)
    // Page 2 starts at 0 (595x842); untouched
    // Page 3 starts at 180 (595x842); +90 -> 270 (842x595)
    assert_eq!(rotate_pages_bulk(&src, &out, "1, 3", 90).unwrap(), 2);
    let info = inspect_pdf(&out).unwrap();
    assert_eq!(info.page_count, 3);
    assert!((info.page_sizes_pt[0].0 - 595.0).abs() < 0.5);
    assert!((info.page_sizes_pt[1].0 - 595.0).abs() < 0.5);
    assert!((info.page_sizes_pt[2].0 - 842.0).abs() < 0.5);

    // Empty range rotates all pages
    let out_all = dir.join("rot_all.pdf");
    assert_eq!(rotate_pages_bulk(&src, &out_all, "", 90).unwrap(), 3);
    let info_all = inspect_pdf(&out_all).unwrap();
    assert!((info_all.page_sizes_pt[1].0 - 842.0).abs() < 0.5);
}

#[test]
fn m4_tool_08_pages_per_sheet_2up_and_4up_preserve_resources() {
    let dir = TempDirGuard::new("t08_nup");
    let src = dir.join("complex.pdf");
    build_complex_synthetic_pdf(&src);

    let nup2 = dir.join("nup2.pdf");
    assert_eq!(pages_per_sheet(&src, &nup2, 2).unwrap(), 2);
    let info2 = inspect_pdf(&nup2).unwrap();
    assert_eq!(info2.page_count, 2);
    assert!((info2.page_sizes_pt[0].0 - 841.89).abs() < 0.5);

    // Verify Form XObjects inside N-up carry non-empty Resources (including FExisting / ImRgb)
    let doc2 = Document::load(&nup2).unwrap();
    let p1 = doc2.get_pages()[&1];
    let p1_res = page_resources_merged(&doc2, p1);
    let xobjs = p1_res.get(b"XObject").unwrap().as_dict().unwrap();
    let form_id = xobjs.get(b"P0").unwrap().as_reference().unwrap();
    let form_stream = doc2.get_object(form_id).unwrap().as_stream().unwrap();
    let form_res = form_stream
        .dict
        .get(b"Resources")
        .unwrap()
        .as_dict()
        .unwrap();
    assert!(
        form_res.has(b"Font") && form_res.has(b"XObject"),
        "Form XObject must preserve both inherited Font and direct XObject resources"
    );

    let nup4 = dir.join("nup4.pdf");
    assert_eq!(pages_per_sheet(&src, &nup4, 4).unwrap(), 1);
    assert_eq!(inspect_pdf(&nup4).unwrap().page_count, 1);
}

#[test]
fn m4_tool_09_images_to_pdf_alpha_jpeg_and_presets() {
    let dir = TempDirGuard::new("t09_img2pdf");
    let alpha_png = dir.join("alpha.png");
    let jpg = dir.join("grad.jpg");
    write_transparent_rgba_png(&alpha_png, 80, 40);
    write_gradient_jpeg(&jpg, 120, 60);

    for (preset, exp_w, exp_h) in [
        (PageSizePreset::A4, 595.28_f32, 841.89_f32),
        (PageSizePreset::Letter, 612.0_f32, 792.0_f32),
        (PageSizePreset::FitToImage, 100.0_f32, 60.0_f32),
    ] {
        let out = dir.join(format!("out_{:?}.pdf", preset));
        let count = images_to_pdf(&[alpha_png.clone(), jpg.clone()], &out, preset, 10.0).unwrap();
        assert_eq!(count, 2);
        let info = inspect_pdf(&out).unwrap();
        assert_eq!(info.page_count, 2);
        assert!((info.page_sizes_pt[0].0 - exp_w).abs() < 0.5);
        assert!((info.page_sizes_pt[0].1 - exp_h).abs() < 0.5);
    }

    // Verify transparent PNG emitted /SMask so alpha doesn't turn black
    let out_a4 = dir.join("out_A4.pdf");
    let d = Document::load(&out_a4).unwrap();
    let has_smask = d
        .objects
        .values()
        .any(|o| o.as_stream().map(|s| s.dict.has(b"SMask")).unwrap_or(false));
    assert!(has_smask, "Transparent PNG must attach /SMask");

    // 0x0 or empty list fails cleanly
    assert!(images_to_pdf(&[], &dir.join("empty.pdf"), PageSizePreset::A4, 0.0).is_err());
}

#[test]
fn m4_tool_10_extract_images_skips_smask_and_decodes_rgb_jpg_indexed() {
    let dir = TempDirGuard::new("t10_extract_imgs");
    let src = dir.join("complex.pdf");
    build_complex_synthetic_pdf(&src);

    let ex_dir = dir.join("extracted");
    let count = extract_images_from_pdf(&src, &ex_dir).unwrap();
    // Expect 3 images: ImRgb (with composed SMask RGBA PNG), ImJpg (DCTDecode JPG), ImIdx (Indexed PNG).
    // The SMask object itself MUST NOT be emitted as a 4th standalone image!
    assert_eq!(count, 3);
    let files: Vec<PathBuf> = fs::read_dir(&ex_dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(files.len(), 3);
    assert!(files
        .iter()
        .any(|p| p.extension().and_then(|e| e.to_str()) == Some("jpg")));
    assert_eq!(
        files
            .iter()
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("png"))
            .count(),
        2
    );

    // Also test 1-bit /Mask stream skipped cleanly and base image exported
    let masked_pdf = dir.join("masked.pdf");
    build_pdf_with_1bit_mask(&masked_pdf);
    let masked_ex = dir.join("masked_ex");
    assert_eq!(extract_images_from_pdf(&masked_pdf, &masked_ex).unwrap(), 1);
}

#[test]
fn m4_tool_11_and_12_watermark_and_page_numbers_preserve_fonts_ctm_and_winansi() {
    let dir = TempDirGuard::new("t11_12_wm_num");
    let src = dir.join("complex.pdf");
    build_complex_synthetic_pdf(&src);

    // Tool 11: Watermark
    let wm_out = dir.join("wm.pdf");
    let opts = WatermarkOptions {
        text: "CONFIDENTIAL — €2026".to_string(),
        font_size: 32.0,
        angle_deg: 35.0,
        opacity: 0.35,
        add_page_numbers: false,
    };
    assert_eq!(add_watermark_and_numbers(&src, &wm_out, &opts).unwrap(), 3);

    let d_wm = Document::load(&wm_out).unwrap();
    let p1 = d_wm.get_pages()[&1];
    let fonts = d_wm.get_page_fonts(p1).unwrap();
    assert!(
        fonts.contains_key(b"FExisting".as_slice()),
        "Indirect FExisting must survive"
    );
    assert!(
        fonts.contains_key(b"FWm".as_slice()),
        "FWm watermark font must be added"
    );
    let res1 = page_resources_merged(&d_wm, p1);
    assert!(res1
        .get(b"XObject")
        .unwrap()
        .as_dict()
        .unwrap()
        .has(b"ImRgb"));
    assert!(res1
        .get(b"ExtGState")
        .unwrap()
        .as_dict()
        .unwrap()
        .has(b"GSExisting"));
    assert!(res1
        .get(b"ExtGState")
        .unwrap()
        .as_dict()
        .unwrap()
        .has(b"GSWm"));
    // Content stream must wrap existing unbalanced content in q ... Q before appending watermark
    let c1_str = String::from_utf8_lossy(&d_wm.get_page_content(p1)).to_string();
    assert!(
        c1_str.contains("\nQ\n"),
        "Existing content must be isolated with Q"
    );

    // Empty watermark without page numbers must fail
    assert!(add_watermark_and_numbers(
        &src,
        &dir.join("empty_wm.pdf"),
        &WatermarkOptions {
            text: "   ".into(),
            font_size: 24.0,
            angle_deg: 0.0,
            opacity: 0.5,
            add_page_numbers: false,
        }
    )
    .is_err());

    // Tool 12: PageNumbers only (including rotated pages)
    let num_out = dir.join("num.pdf");
    let num_opts = WatermarkOptions {
        text: String::new(),
        font_size: 12.0,
        angle_deg: 0.0,
        opacity: 1.0,
        add_page_numbers: true,
    };
    assert_eq!(
        add_watermark_and_numbers(&src, &num_out, &num_opts).unwrap(),
        3
    );
    let d_num = Document::load(&num_out).unwrap();
    let p3 = d_num.get_pages()[&3];
    let c3_str = String::from_utf8_lossy(&d_num.get_page_content(p3)).to_string();
    assert!(c3_str.contains("Page 3 / 3"));
}

#[test]
fn m4_tool_13_overlay_no_object_collision_and_prunes_unused_pages() {
    let dir = TempDirGuard::new("t13_overlay");
    let base = dir.join("base.pdf");
    let ov = dir.join("ov.pdf");
    build_complex_synthetic_pdf(&base);
    // Multi-page overlay with indirect resources
    build_complex_synthetic_pdf(&ov);

    let out = dir.join("overlaid.pdf");
    assert_eq!(overlay_pdf(&base, &ov, &out).unwrap(), 3);

    let info = inspect_pdf(&out).unwrap();
    assert_eq!(info.page_count, 3);
    let doc = Document::load(&out).unwrap();
    let p1 = doc.get_pages()[&1];
    let res1 = page_resources_merged(&doc, p1);
    let xobjs = res1.get(b"XObject").unwrap().as_dict().unwrap();
    assert!(
        xobjs.has(b"ImRgb"),
        "Base XObject ImRgb must survive overlay"
    );
    assert!(xobjs.has(b"OvForm"), "OvForm XObject must be attached");
    let ov_form_id = xobjs.get(b"OvForm").unwrap().as_reference().unwrap();
    let ov_form = doc.get_object(ov_form_id).unwrap().as_stream().unwrap();
    assert!(ov_form
        .dict
        .get(b"Resources")
        .unwrap()
        .as_dict()
        .unwrap()
        .has(b"Font"));
}

#[test]
fn m4_tool_14_sign_preserves_alpha_and_existing_xobjects() {
    let dir = TempDirGuard::new("t14_sign");
    let src = dir.join("complex.pdf");
    let sig = dir.join("sig.png");
    build_complex_synthetic_pdf(&src);
    write_transparent_rgba_png(&sig, 60, 30);

    let out = dir.join("signed.pdf");
    sign_pdf(&src, &sig, &out, 1, 0.75, 0.2, 100.0).unwrap();

    let doc = Document::load(&out).unwrap();
    let p1 = doc.get_pages()[&1];
    let res1 = page_resources_merged(&doc, p1);
    let xobjs = res1.get(b"XObject").unwrap().as_dict().unwrap();
    assert!(xobjs.has(b"ImRgb"));
    let sig_id = xobjs.get(b"SigImg").unwrap().as_reference().unwrap();
    let sig_stream = doc.get_object(sig_id).unwrap().as_stream().unwrap();
    assert!(
        sig_stream.dict.has(b"SMask"),
        "Transparent signature PNG must keep /SMask"
    );

    // Out-of-bounds target page must error cleanly
    assert!(sign_pdf(&src, &sig, &dir.join("bad_sig.pdf"), 99, 0.5, 0.5, 80.0).is_err());
}

#[test]
fn m4_tool_15_and_16_protect_and_unlock_roundtrip_without_bloat() {
    let dir = TempDirGuard::new("t15_16_sec");
    let src = dir.join("complex.pdf");
    build_complex_synthetic_pdf(&src);
    let orig_size = fs::metadata(&src).unwrap().len();

    // Empty passwords rejected
    assert!(protect_pdf(&src, &dir.join("nopw.pdf"), "", "").is_err());

    let enc = dir.join("enc.pdf");
    protect_pdf(&src, &enc, "user_pw", "owner_pw").unwrap();
    let enc_size = fs::metadata(&enc).unwrap().len();
    assert!(
        enc_size < orig_size * 3 + 4096,
        "protect_pdf bloated file from {} to {}",
        orig_size,
        enc_size
    );
    assert!(inspect_pdf(&enc).unwrap().is_encrypted);

    // Already-encrypted PDF cannot be re-encrypted directly
    assert!(protect_pdf(&enc, &dir.join("reenc.pdf"), "a", "b").is_err());

    // Wrong password rejected cleanly
    assert!(unlock_pdf(&enc, &dir.join("wrong.pdf"), "wrong_pw").is_err());

    // Correct user password succeeds
    let unlocked = dir.join("unlocked.pdf");
    unlock_pdf(&enc, &unlocked, "user_pw").unwrap();
    let u_info = inspect_pdf(&unlocked).unwrap();
    assert!(!u_info.is_encrypted);
    assert_eq!(u_info.page_count, 3);

    // Unencrypted PDF handled cleanly by unlock_pdf
    let unenc_copy = dir.join("unenc_copy.pdf");
    unlock_pdf(&unlocked, &unenc_copy, "").unwrap();
    assert_eq!(inspect_pdf(&unenc_copy).unwrap().page_count, 3);
}

#[test]
fn m4_tool_17_flatten_bakes_ap_n_and_as_state_and_strips_acroform() {
    let dir = TempDirGuard::new("t17_flatten");
    let src = dir.join("complex.pdf");
    build_complex_synthetic_pdf(&src);

    let out = dir.join("flattened.pdf");
    assert_eq!(flatten_pdf(&src, &out).unwrap(), 3);

    let doc = Document::load(&out).unwrap();
    assert!(!doc.catalog().unwrap().has(b"AcroForm"));
    let p1 = doc.get_pages()[&1];
    assert!(!doc.get_dictionary(p1).unwrap().has(b"Annots"));
    let k0 = format!("FlatAnnot_{}_0", p1.0);
    let k1 = format!("FlatAnnot_{}_1", p1.0);
    let c1 = String::from_utf8_lossy(&doc.get_page_content(p1)).to_string();
    assert!(
        c1.contains(&k0),
        "Checkbox /AP /N /Yes must be baked as {}",
        k0
    );
    assert!(
        c1.contains(&k1),
        "Text widget /AP /N must be baked as {}",
        k1
    );

    let res1 = page_resources_merged(&doc, p1);
    let xobjs = res1.get(b"XObject").unwrap().as_dict().unwrap();
    let f0_id = xobjs.get(k0.as_bytes()).unwrap().as_reference().unwrap();
    let f0_bytes = doc
        .get_object(f0_id)
        .unwrap()
        .as_stream()
        .unwrap()
        .get_plain_content()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&f0_bytes), "0 0 20 20 re f\n");

    // Multi-page shared-/Resources regression: annotations on page 1 & page 2 must use
    // distinct per-page FlatAnnot_{page_id}_{idx} keys so neither overwrites the other.
    let shared_src = dir.join("shared_res_annots.pdf");
    {
        let mut sdoc = Document::with_version("1.5");
        let shared_res_id = sdoc.add_object(dictionary! {});
        let ap1 = sdoc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Form",
                "BBox" => vec![0.0.into(), 0.0.into(), 40.0.into(), 20.0.into()],
            },
            b"1 0 0 rg 0 0 40 20 re f\n".to_vec(),
        ));
        let ap2 = sdoc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Form",
                "BBox" => vec![0.0.into(), 0.0.into(), 40.0.into(), 20.0.into()],
            },
            b"0 0 1 rg 0 0 40 20 re f\n".to_vec(),
        ));
        let w1 = sdoc.add_object(dictionary! {
            "Type" => "Annot",
            "Subtype" => "Widget",
            "Rect" => vec![10.0.into(), 10.0.into(), 50.0.into(), 30.0.into()],
            "AP" => dictionary! { "N" => ap1 },
        });
        let w2 = sdoc.add_object(dictionary! {
            "Type" => "Annot",
            "Subtype" => "Widget",
            "Rect" => vec![20.0.into(), 20.0.into(), 60.0.into(), 40.0.into()],
            "AP" => dictionary! { "N" => ap2 },
        });
        let pages_id = sdoc.new_object_id();
        let sp1 = sdoc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.0.into(), 0.0.into(), 300.0.into(), 400.0.into()],
            "Resources" => shared_res_id,
            "Annots" => vec![Object::Reference(w1)],
        });
        let sp2 = sdoc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.0.into(), 0.0.into(), 300.0.into(), 400.0.into()],
            "Resources" => shared_res_id,
            "Annots" => vec![Object::Reference(w2)],
        });
        sdoc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![Object::Reference(sp1), Object::Reference(sp2)],
                "Count" => 2,
            }),
        );
        let cat = sdoc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
            "AcroForm" => dictionary! { "Fields" => vec![Object::Reference(w1), Object::Reference(w2)] },
        });
        sdoc.trailer.set("Root", cat);
        sdoc.save(&shared_src).unwrap();
    }
    let shared_out = dir.join("shared_flattened.pdf");
    assert_eq!(flatten_pdf(&shared_src, &shared_out).unwrap(), 2);
    let fdoc = Document::load(&shared_out).unwrap();
    let fp1 = fdoc.get_pages()[&1];
    let fp2 = fdoc.get_pages()[&2];
    let fk1 = format!("FlatAnnot_{}_0", fp1.0);
    let fk2 = format!("FlatAnnot_{}_0", fp2.0);
    assert_ne!(fk1, fk2);
    let fres1 = page_resources_merged(&fdoc, fp1);
    let fxobjs1 = fres1.get(b"XObject").unwrap().as_dict().unwrap();
    let s1_id = fxobjs1.get(fk1.as_bytes()).unwrap().as_reference().unwrap();
    let s2_id = fxobjs1.get(fk2.as_bytes()).unwrap().as_reference().unwrap();
    assert_eq!(
        String::from_utf8_lossy(
            &fdoc
                .get_object(s1_id)
                .unwrap()
                .as_stream()
                .unwrap()
                .get_plain_content()
                .unwrap()
        ),
        "1 0 0 rg 0 0 40 20 re f\n"
    );
    assert_eq!(
        String::from_utf8_lossy(
            &fdoc
                .get_object(s2_id)
                .unwrap()
                .as_stream()
                .unwrap()
                .get_plain_content()
                .unwrap()
        ),
        "0 0 1 rg 0 0 40 20 re f\n"
    );
}

#[test]
fn m4_tool_18_remove_metadata_strips_info_xmp_and_piece_info() {
    let dir = TempDirGuard::new("t18_rm_meta");
    let src = dir.join("complex.pdf");
    build_complex_synthetic_pdf(&src);
    let with_meta = dir.join("with_meta.pdf");
    edit_metadata(
        &src,
        &with_meta,
        &PdfMetadata {
            title: "Secret Title".into(),
            author: "Secret Author".into(),
            ..Default::default()
        },
    )
    .unwrap();

    let clean = dir.join("clean.pdf");
    remove_metadata(&with_meta, &clean).unwrap();
    let info = inspect_pdf(&clean).unwrap();
    assert!(info.metadata.title.is_empty());
    assert!(info.metadata.author.is_empty());

    let doc = Document::load(&clean).unwrap();
    assert!(!doc.trailer.has(b"Info"));
    assert!(!doc.catalog().unwrap().has(b"Metadata"));
    assert!(!doc.catalog().unwrap().has(b"PieceInfo"));
}

#[test]
fn m4_tool_19_compress_levels_and_mask_decode_guards() {
    let dir = TempDirGuard::new("t19_compress");
    let src = dir.join("complex.pdf");
    build_complex_synthetic_pdf(&src);

    let low = dir.join("low.pdf");
    let med = dir.join("med.pdf");
    let high = dir.join("high.pdf");
    let (b_low, a_low) = compress_pdf(&src, &low, CompressionLevel::Low).unwrap();
    let (_, a_med) = compress_pdf(&src, &med, CompressionLevel::Medium).unwrap();
    let (_, a_high) = compress_pdf(&src, &high, CompressionLevel::High).unwrap();
    assert!(b_low > 0 && a_low > 0 && a_med > 0 && a_high > 0);
    assert!(
        a_high <= a_med && a_med <= a_low,
        "Expected High <= Medium <= Low"
    );

    // Verify 1-bit /ImageMask and custom /Decode array are NOT corrupted by Medium/High
    let masked = dir.join("masked.pdf");
    build_pdf_with_1bit_mask(&masked);
    let masked_high = dir.join("masked_high.pdf");
    compress_pdf(&masked, &masked_high, CompressionLevel::High).unwrap();
    let d_mh = Document::load(&masked_high).unwrap();
    for obj in d_mh.objects.values() {
        if let Ok(s) = obj.as_stream() {
            if s.dict.get(b"Subtype").ok().and_then(|o| o.as_name().ok()) == Some(b"Image") {
                assert_ne!(
                    s.dict.get(b"Filter").ok().and_then(|o| o.as_name().ok()),
                    Some(b"DCTDecode".as_slice()),
                    "ImageMask or custom /Decode stream must never be JPEG-reencoded"
                );
            }
        }
    }
}

#[test]
fn m4_tool_20_web_optimize_produces_valid_modern_pdf() {
    let dir = TempDirGuard::new("t20_webopt");
    let src = dir.join("complex.pdf");
    build_complex_synthetic_pdf(&src);

    let out = dir.join("web.pdf");
    let (before, after) = web_optimize_pdf(&src, &out).unwrap();
    assert!(before > 0 && after > 0);
    let info = inspect_pdf(&out).unwrap();
    assert_eq!(info.page_count, 3);
}

#[test]
fn m4_tool_21_and_26_crop_and_page_size_on_nonzero_origin_and_rotated_pages() {
    let dir = TempDirGuard::new("t21_26_crop_resize");
    let src = dir.join("complex.pdf");
    build_complex_synthetic_pdf(&src);

    // Tool 21: Crop (page 1 has MediaBox [50 50 645 892] + Rotate 90 -> visual 842x595)
    let cropped = dir.join("cropped.pdf");
    assert_eq!(crop_pdf(&src, &cropped, 20.0, 10.0, 30.0, 15.0).unwrap(), 3);
    let c_info = inspect_pdf(&cropped).unwrap();
    assert!((c_info.page_sizes_pt[0].0 - (842.0 - 25.0)).abs() < 0.5);
    assert!((c_info.page_sizes_pt[0].1 - (595.0 - 50.0)).abs() < 0.5);
    assert!((c_info.page_sizes_pt[1].0 - (595.0 - 25.0)).abs() < 0.5);
    assert!((c_info.page_sizes_pt[1].1 - (842.0 - 50.0)).abs() < 0.5);
    assert!(crop_pdf(&src, &dir.join("too_small.pdf"), 400.0, 400.0, 250.0, 10.0).is_err());

    // Tool 26: PageSize (A4 and Letter)
    let letter = dir.join("letter.pdf");
    assert_eq!(
        resize_pdf_pages(&cropped, &letter, PageSizePreset::Letter).unwrap(),
        3
    );
    let l_info = inspect_pdf(&letter).unwrap();
    for (w, h) in &l_info.page_sizes_pt {
        assert!((w - 612.0).abs() < 0.5 && (h - 792.0).abs() < 0.5);
    }

    let a4 = dir.join("a4.pdf");
    assert_eq!(
        resize_pdf_pages(&letter, &a4, PageSizePreset::A4).unwrap(),
        3
    );
    let a4_info = inspect_pdf(&a4).unwrap();
    for (w, h) in &a4_info.page_sizes_pt {
        assert!((w - 595.28).abs() < 0.5 && (h - 841.89).abs() < 0.5);
    }
}

#[test]
fn m4_tool_22_repair_fixes_pages_count_and_damaged_xref() {
    let dir = TempDirGuard::new("t22_repair");
    let src = dir.join("complex.pdf");
    build_complex_synthetic_pdf(&src);

    // Corrupt xref keyword to force `LoadOptions::force_reconstruct`
    let damaged = dir.join("damaged.pdf");
    let mut raw = fs::read(&src).unwrap();
    if let Some(pos) = raw.windows(4).rposition(|w| w == b"xref") {
        raw[pos..pos + 4].copy_from_slice(b"XXXX");
    }
    fs::write(&damaged, &raw).unwrap();

    let repaired = dir.join("repaired.pdf");
    assert_eq!(repair_pdf(&damaged, &repaired).unwrap(), 3);
    assert_eq!(inspect_pdf(&repaired).unwrap().page_count, 3);
}

#[test]
fn m4_tool_22_repair_recovers_dangling_catalog_pages_ref() {
    let dir = TempDirGuard::new("t22_repair_dangling");
    let broken = dir.join("dangling_pages.pdf");
    {
        let mut doc = Document::with_version("1.5");
        let c1 = doc.add_object(Stream::new(dictionary! {}, b"BT (P1) Tj ET".to_vec()));
        let c2 = doc.add_object(Stream::new(dictionary! {}, b"BT (P2) Tj ET".to_vec()));
        let p1 = doc.add_object(dictionary! {
            "Type" => "Page",
            "MediaBox" => vec![0.0.into(), 0.0.into(), 595.0.into(), 842.0.into()],
            "Contents" => c1,
        });
        let p2 = doc.add_object(dictionary! {
            "Type" => "Page",
            "MediaBox" => vec![0.0.into(), 0.0.into(), 612.0.into(), 792.0.into()],
            "Contents" => c2,
        });
        // Point Catalog/Pages to a dangling ObjectId (999, 0) that does not exist in doc.objects
        let cat = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => Object::Reference((999, 0)),
        });
        doc.trailer.set("Root", cat);
        let _ = (p1, p2);
        doc.save(&broken).unwrap();
    }

    let repaired = dir.join("repaired_dangling.pdf");
    assert_eq!(repair_pdf(&broken, &repaired).unwrap(), 2);
    let info = inspect_pdf(&repaired).unwrap();
    assert_eq!(info.page_count, 2);
}

#[test]
fn m4_tool_23_compare_detects_diffs_and_handles_identical_and_sparse_pages() {
    let dir = TempDirGuard::new("t23_compare");
    let a = dir.join("a.pdf");
    let b = dir.join("b.pdf");
    build_complex_synthetic_pdf(&a);
    fs::copy(&a, &b).unwrap();

    let same = compare_pdfs(&a, &b).unwrap();
    assert_eq!(same.pages_a, 3);
    assert_eq!(same.pages_b, 3);
    assert_eq!(
        same.differences,
        vec!["No structural or page-content differences detected.".to_string()]
    );

    let c = dir.join("c.pdf");
    build_simple_pdf(&c, 2, 612.0, 792.0, "Diff");
    let c_meta = dir.join("c_meta.pdf");
    edit_metadata(
        &c,
        &c_meta,
        &PdfMetadata {
            title: "Changed".into(),
            author: "Tester".into(),
            subject: "Subj".into(),
            keywords: "kw".into(),
            ..Default::default()
        },
    )
    .unwrap();
    let diff = compare_pdfs(&a, &c_meta).unwrap();
    assert!(diff.differences.len() >= 5);
}

#[test]
fn m4_tool_24_and_25_edit_metadata_and_bookmarks_utf16be_and_goto() {
    let dir = TempDirGuard::new("t24_25_meta_bm");
    let src = dir.join("complex.pdf");
    build_complex_synthetic_pdf(&src);

    // Inspect reads both /Dest and /A /GoTo /D outlines from complex.pdf
    let init_info = inspect_pdf(&src).unwrap();
    assert_eq!(
        flatten_bookmarks(&init_info.bookmarks),
        vec![
            ("Direct Dest".to_string(), 1),
            ("GoTo Action".to_string(), 3)
        ]
    );

    // Tool 24: EditMetadata Unicode UTF-16BE round-trip
    let meta_out = dir.join("meta.pdf");
    let meta = PdfMetadata {
        title: "Café — 日本語 €100".into(),
        author: "José Ångström".into(),
        subject: "Subject".into(),
        keywords: "rust, pdf".into(),
        creator: "RustPDF".into(),
        producer: "RustPDF Engine".into(),
    };
    edit_metadata(&src, &meta_out, &meta).unwrap();
    let m_info = inspect_pdf(&meta_out).unwrap();
    assert_eq!(m_info.metadata.title, meta.title);
    assert_eq!(m_info.metadata.author, meta.author);
    assert_eq!(m_info.metadata.subject, meta.subject);
    assert_eq!(m_info.metadata.keywords, meta.keywords);

    // Tool 25: EditBookmarks (replace with Unicode, reject out-of-range, clear empty)
    let bm_out = dir.join("bm.pdf");
    assert_eq!(
        edit_bookmarks(
            &meta_out,
            &bm_out,
            &[("序章 — Intro".into(), 1), ("Final".into(), 3)],
        )
        .unwrap(),
        2
    );
    let b_info = inspect_pdf(&bm_out).unwrap();
    assert_eq!(
        flatten_bookmarks(&b_info.bookmarks),
        vec![("序章 — Intro".to_string(), 1), ("Final".to_string(), 3)]
    );
    assert!(edit_bookmarks(&bm_out, &dir.join("bad_bm.pdf"), &[("OOB".into(), 99)]).is_err());

    let bm_cleared = dir.join("bm_cleared.pdf");
    assert_eq!(edit_bookmarks(&bm_out, &bm_cleared, &[]).unwrap(), 0);
    assert!(inspect_pdf(&bm_cleared).unwrap().bookmarks.is_empty());
}

// ===========================================================================
// 2. Edge Cases, Reliability, UI State Seams & R4 Verification
// ===========================================================================

#[test]
fn m4_edge_inplace_atomic_overwrite_and_cancellation() {
    let dir = TempDirGuard::new("edge_atomic_cancel");
    let target = dir.join("inplace.pdf");
    build_complex_synthetic_pdf(&target);

    // In-place atomic overwrite across multiple mutating tools
    rotate_pages_bulk(&target, &target, "2", 90).unwrap();
    compress_pdf(&target, &target, CompressionLevel::Medium).unwrap();
    edit_metadata(
        &target,
        &target,
        &PdfMetadata {
            title: "Inplace OK".into(),
            ..Default::default()
        },
    )
    .unwrap();
    let info = inspect_pdf(&target).unwrap();
    assert_eq!(info.page_count, 3);
    assert_eq!(info.metadata.title, "Inplace OK");

    // Cancellation token pre-set to true aborts cleanly without touching sentinel output
    let sentinel = dir.join("sentinel.pdf");
    fs::write(&sentinel, b"DO_NOT_OVERWRITE").unwrap();
    let cancel = Arc::new(AtomicBool::new(true));

    assert!(pdf_engine::check_cancel(Some(&cancel)).is_err());
    assert!(
        compress_pdf_cancellable(&target, &sentinel, CompressionLevel::Low, Some(&cancel)).is_err()
    );
    assert!(pdf_engine::merge_pdfs_cancellable(
        std::slice::from_ref(&target),
        &sentinel,
        Some(&cancel)
    )
    .is_err());
    assert!(
        pdf_engine::split_pdf_cancellable(&target, "1", false, &sentinel, Some(&cancel)).is_err()
    );
    assert_eq!(fs::read(&sentinel).unwrap(), b"DO_NOT_OVERWRITE");
}

#[test]
fn m4_edge_encrypted_pdf_guard_across_non_unlock_tools() {
    let dir = TempDirGuard::new("edge_enc_guard");
    let src = dir.join("plain.pdf");
    let enc = dir.join("locked.pdf");
    let sig = dir.join("sig.png");
    build_simple_pdf(&src, 2, 595.0, 842.0, "Enc");
    write_solid_png(&sig, 32, 32, [30, 36, 46]);
    protect_pdf(&src, &enc, "pass123", "own123").unwrap();
    let before_bytes = fs::read(&enc).unwrap();

    let out = dir.join("out.pdf");
    let out_dir = dir.join("out_dir");
    assert!(merge_pdfs(std::slice::from_ref(&enc), &out).is_err());
    assert!(split_pdf(&enc, "1", false, &out).is_err());
    assert!(compress_pdf(&enc, &out, CompressionLevel::Low).is_err());
    assert!(transform_pages(
        &enc,
        &out,
        &[PageTransform {
            original_page: 1,
            rotation_delta: 90
        }]
    )
    .is_err());
    assert!(extract_images_from_pdf(&enc, &out_dir).is_err());
    assert!(add_watermark_and_numbers(
        &enc,
        &out,
        &WatermarkOptions {
            text: "WM".into(),
            font_size: 24.0,
            angle_deg: 0.0,
            opacity: 0.5,
            add_page_numbers: true,
        }
    )
    .is_err());
    assert!(edit_metadata(&enc, &out, &PdfMetadata::default()).is_err());
    assert!(protect_pdf(&enc, &out, "x", "y").is_err());
    assert!(rotate_pages_bulk(&enc, &out, "1", 90).is_err());
    assert!(remove_pages(&enc, &out, "1").is_err());
    assert!(sort_pages_mode(&enc, &out, SortMode::Reverse).is_err());
    assert!(crop_pdf(&enc, &out, 10.0, 10.0, 10.0, 10.0).is_err());
    assert!(resize_pdf_pages(&enc, &out, PageSizePreset::A4).is_err());
    assert!(pages_per_sheet(&enc, &out, 2).is_err());
    assert!(overlay_pdf(&enc, &src, &out).is_err());
    assert!(sign_pdf(&enc, &sig, &out, 1, 0.5, 0.5, 50.0).is_err());
    assert!(flatten_pdf(&enc, &out).is_err());
    assert!(remove_metadata(&enc, &out).is_err());
    assert!(repair_pdf(&enc, &out).is_err());
    assert!(web_optimize_pdf(&enc, &out).is_err());
    assert!(edit_bookmarks(&enc, &out, &[("BM".into(), 1)]).is_err());

    assert_eq!(
        fs::read(&enc).unwrap(),
        before_bytes,
        "Encrypted input must remain untouched"
    );
}

#[test]
fn m4_app_state_seams_navigation_ingest_and_validation() {
    let dir = TempDirGuard::new("app_seams");
    let pdf1 = dir.join("one.pdf");
    let pdf2 = dir.join("two.pdf");
    let img1 = dir.join("pic.png");
    let bad_txt = dir.join("notes.txt");
    build_simple_pdf(&pdf1, 5, 595.0, 842.0, "One");
    build_simple_pdf(&pdf2, 2, 595.0, 842.0, "Two");
    write_solid_png(&img1, 40, 40, [194, 94, 49]);
    fs::write(&bad_txt, b"hello").unwrap();

    let mut app = RustPdfApp::new_for_test();
    assert_eq!(app.active_tool(), Tool::Home);
    assert!(!app.is_busy());

    // Unsupported drop on Home sets error and stays on Home
    app.ingest_paths(vec![bad_txt.clone()]);
    assert_eq!(app.active_tool(), Tool::Home);
    assert!(app.status_error().is_some());

    // History navigation: Home -> Compress -> Split -> Back -> Forward
    app.navigate_to(Tool::Compress);
    app.navigate_to(Tool::Split);
    assert_eq!(app.active_tool(), Tool::Split);
    assert_eq!(app.history_back(), &[Tool::Home, Tool::Compress]);
    app.go_back();
    assert_eq!(app.active_tool(), Tool::Compress);
    assert_eq!(app.history_forward(), &[Tool::Split]);
    app.go_forward();
    assert_eq!(app.active_tool(), Tool::Split);

    // Dropping multiple PDFs on Home switches to Merge
    app.navigate_to(Tool::Home);
    app.ingest_paths(vec![pdf1.clone(), pdf2.clone()]);
    assert_eq!(app.active_tool(), Tool::Merge);
    assert_eq!(app.merge_files().len(), 2);
    assert!(app.validate_for_save(Tool::Merge).is_ok());

    // Dropping images on Home switches to ImagesToPdf
    app.navigate_to(Tool::Home);
    app.ingest_paths(vec![img1.clone()]);
    assert_eq!(app.active_tool(), Tool::ImagesToPdf);
    assert_eq!(app.img2pdf_files().len(), 1);
    assert!(app.validate_for_save(Tool::ImagesToPdf).is_ok());

    // Dropping unsupported file on ImagesToPdf sets error
    app.ingest_paths(vec![pdf1.clone()]);
    assert!(app.status_error().is_some());

    // Dropping single PDF on Home opens View
    app.navigate_to(Tool::Home);
    app.ingest_paths(vec![pdf1.clone()]);
    assert_eq!(app.active_tool(), Tool::View);
    assert_eq!(app.single_pdf(), Some(&pdf1));

    // Attach inspect info via seam and validate all tool guards
    let info1 = inspect_pdf(&pdf1).unwrap();
    app.set_single_pdf_with_info(pdf1.clone(), info1);
    assert_eq!(app.organize_pages().len(), 5);
    assert_eq!(app.page_ranges(), "1-5");

    // ExtractPages: blank rejected, valid accepted
    app.set_page_ranges("");
    assert!(app.validate_for_save(Tool::ExtractPages).is_err());
    app.set_page_ranges("2-4");
    assert!(app.validate_for_save(Tool::ExtractPages).is_ok());

    // RemovePages: blank and all-pages rejected, subset accepted
    app.set_page_ranges("");
    assert!(app.validate_for_save(Tool::RemovePages).is_err());
    app.set_page_ranges("1-5");
    assert!(app.validate_for_save(Tool::RemovePages).is_err());
    app.set_page_ranges("2,4");
    assert!(app.validate_for_save(Tool::RemovePages).is_ok());

    // Watermark: empty rejected, non-empty accepted
    app.set_wm_text("   ");
    assert!(app.validate_for_save(Tool::Watermark).is_err());
    app.set_wm_text("DRAFT");
    assert!(app.validate_for_save(Tool::Watermark).is_ok());

    // Protect: empty passwords rejected, non-empty accepted, already-encrypted rejected
    app.set_passwords("", "", "");
    assert!(app.validate_for_save(Tool::Protect).is_err());
    app.set_passwords("secret", "", "");
    assert!(app.validate_for_save(Tool::Protect).is_ok());

    let enc_info = PdfInfo {
        page_count: 2,
        version: "1.5".into(),
        file_size_bytes: 1000,
        is_encrypted: true,
        metadata: PdfMetadata::default(),
        page_sizes_pt: vec![(595.0, 842.0); 2],
        bookmarks: vec![],
    };
    app.set_single_pdf_with_info(pdf1.clone(), enc_info);
    assert!(app.validate_for_save(Tool::Protect).is_err());

    // Restore unencrypted info and test Crop, Sign, Bookmarks, Split, Organize
    let info1_again = inspect_pdf(&pdf1).unwrap();
    app.set_single_pdf_with_info(pdf1.clone(), info1_again);
    assert!(app.validate_for_save(Tool::Crop).is_ok());
    assert!(app.validate_for_save(Tool::Organize).is_ok());
    app.set_page_ranges("1-2");
    assert!(app.validate_for_save(Tool::Split).is_ok());

    // Sign needs sig_image
    assert!(app.validate_for_save(Tool::Sign).is_err());
    app.navigate_to(Tool::Sign);
    app.ingest_paths(vec![img1.clone()]);
    assert_eq!(app.sig_image(), Some(&img1));
    assert_eq!(app.sig_page(), 1);
    assert!(app.validate_for_save(Tool::Sign).is_ok());

    // Overlay / Compare second_pdf ingestion
    app.navigate_to(Tool::Compare);
    app.ingest_paths(vec![pdf2.clone()]);
    assert_eq!(app.second_pdf(), Some(&pdf2));
    assert!(app.validate_for_save(Tool::Compare).is_ok());
    assert!(app.compare_report().is_none());

    // Bookmarks validation
    assert!(app.validate_for_save(Tool::Bookmarks).is_ok());
    assert!(app.bookmarks().is_empty());

    // clear_single_pdf resets single_pdf, single_info, organize_pages, bookmarks
    app.clear_single_pdf();
    assert!(app.single_pdf().is_none());
    assert!(app.single_info().is_none());
    assert!(app.organize_pages().is_empty());
    assert!(app.validate_for_save(Tool::Organize).is_err());
    assert!(app.status_success().is_none());

    // paths_match case-insensitivity on Windows
    #[cfg(windows)]
    {
        let upper = PathBuf::from(pdf1.to_string_lossy().to_uppercase());
        assert!(RustPdfApp::paths_match(&pdf1, &upper));
    }
}

#[test]
fn viewer_follows_active_pdf_and_bookmarks() {
    let dir = TempDirGuard::new("viewer_sync");
    let pdf = dir.join("active.pdf");
    build_simple_pdf(&pdf, 2, 595.0, 842.0, "Active");
    let bookmarks = vec![
        Bookmark::new("Intro".to_string(), 1),
        Bookmark::new("Details".to_string(), 2),
    ];
    let info = PdfInfo {
        page_count: 2,
        version: "1.5".into(),
        file_size_bytes: 1000,
        is_encrypted: false,
        metadata: PdfMetadata::default(),
        page_sizes_pt: vec![(595.0, 842.0); 2],
        bookmarks: bookmarks.clone(),
    };

    let mut app = RustPdfApp::new_for_test();
    app.navigate_to(Tool::View);
    app.sync_viewer_with_active_pdf();
    assert!(app.viewer_path().is_none());

    app.set_single_pdf_with_info(pdf.clone(), info);
    app.sync_viewer_with_active_pdf();
    assert_eq!(app.viewer_path(), Some(pdf.as_path()));
    assert_eq!(app.viewer_bookmarks(), bookmarks.as_slice());

    app.clear_single_pdf();
    app.sync_viewer_with_active_pdf();
    assert!(app.viewer_path().is_none());
    assert!(app.viewer_bookmarks().is_empty());
}

#[test]
fn m4_r4_theme_icons_and_ui_constraints_preserved() {
    // White Graph-Paper Studio colors (#F7F9FB, #E6ECF2, #FFFFFF)
    assert_eq!(Palette::BG_BASE, Color32::from_rgb(0xF7, 0xF9, 0xFB));
    assert_eq!(Palette::GRID_LINE, Color32::from_rgb(0xE6, 0xEC, 0xF2));
    assert_eq!(Palette::SURFACE_WHITE, Color32::from_rgb(0xFF, 0xFF, 0xFF));

    // Dual-tone icon library (#1E242E + #C25E31)
    assert_eq!(icons::INK, Color32::from_rgb(0x1E, 0x24, 0x2E));
    assert_eq!(icons::RUST, Color32::from_rgb(0xC2, 0x5E, 0x31));

    // Keep the same UI invariants across the app and its extracted modules.
    let mut app_src = String::from(include_str!("app.rs"));
    let modules = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app");
    for entry in fs::read_dir(modules).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "rs") {
            app_src.push('\n');
            app_src.push_str(&fs::read_to_string(path).unwrap());
        }
    }
    assert!(
        !app_src.contains("Event::Paste"),
        "Clipboard Paste feature must remain absent (R4)"
    );
    assert!(
        app_src.contains("pdf_live_scroll_preview"),
        "Scrollable all-pages live preview must remain intact (R4)"
    );
    assert!(
        !app_src.contains("Prev Page") && !app_src.contains("Next Page"),
        "Prev/Next preview pagination buttons must not be added (R4)"
    );
    assert!(
        !app_src.contains("244, 196, 78") && !app_src.contains("226, 220, 208"),
        "Forbidden Bauhaus yellow / warm cream overlays must remain removed (R4)"
    );
    assert!(
        pdf_engine::format_bytes(1024 * 1024).contains("MB"),
        "format_bytes sanity"
    );
    assert_eq!(parse_page_ranges("1,3-4", 5).unwrap(), vec![1, 3, 4]);
}

// ===========================================================================
// 3. Real-World Sample Verification Tests (Read-Only Inputs, Temp Outputs)
// ===========================================================================

fn workspace_parent_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace parent")
        .to_path_buf()
}

#[test]
#[ignore = "requires external samples in the workspace parent"]
fn m4_real_world_uhv_lab_test_reports_end_to_end() {
    let sample = workspace_parent_dir().join("UHV-II_Lab_Test_Reports.pdf");
    let sample_bytes = fs::metadata(&sample).unwrap().len();

    let dir = TempDirGuard::new("real_uhv");

    // 1. inspect_pdf & render_pdf_preview + render_pdf_pages
    let info = inspect_pdf(&sample).unwrap();
    assert_eq!(info.page_count, 11);
    assert!(!info.is_encrypted);
    assert_eq!(info.page_sizes_pt.len(), 11);

    let bundle = render_pdf_preview(&sample, 240, 11).unwrap();
    assert_eq!(bundle.total_pages, 11);
    assert_eq!(bundle.pages.len(), 11);
    for p in &bundle.pages {
        assert!(p.width > 0 && p.height > 0);
        assert_eq!(p.rgba.len(), p.width * p.height * 4);
    }
    assert_eq!(render_pdf_pages(&sample, 160, 2).unwrap().len(), 2);

    // 2. extract_images_from_pdf: 11 RGB images extracted, 1-bit CCITTFaxDecode /SMask skipped
    let ex_dir = dir.join("extracted_imgs");
    let ex_count = extract_images_from_pdf(&sample, &ex_dir).unwrap();
    assert_eq!(ex_count, 11);
    assert_eq!(fs::read_dir(&ex_dir).unwrap().count(), 11);

    // 3. compress_pdf Low / Medium / High
    let c_low = dir.join("c_low.pdf");
    let c_med = dir.join("c_med.pdf");
    let c_high = dir.join("c_high.pdf");
    let (_, a_low) = compress_pdf(&sample, &c_low, CompressionLevel::Low).unwrap();
    let (_, a_med) = compress_pdf(&sample, &c_med, CompressionLevel::Medium).unwrap();
    let (_, a_high) = compress_pdf(&sample, &c_high, CompressionLevel::High).unwrap();
    assert!(a_low > 0);
    assert!(
        a_med < sample_bytes,
        "Medium compression must shrink sample"
    );
    assert!(a_high <= a_med, "High compression must be <= Medium");

    // 4. protect_pdf (must stay near ~1.2 MB, NOT ~68 MB!) -> unlock_pdf
    let prot = dir.join("protected.pdf");
    protect_pdf(&sample, &prot, "uhv_user", "uhv_owner").unwrap();
    let prot_size = fs::metadata(&prot).unwrap().len();
    assert!(
        prot_size < sample_bytes * 2,
        "protect_pdf bloated sample from {} to {} bytes",
        sample_bytes,
        prot_size
    );
    let unlocked = dir.join("unlocked.pdf");
    unlock_pdf(&prot, &unlocked, "uhv_user").unwrap();
    let u_info = inspect_pdf(&unlocked).unwrap();
    assert!(!u_info.is_encrypted);
    assert_eq!(u_info.page_count, 11);

    // 5. split_pdf + merge_pdfs
    let part1 = dir.join("part1.pdf");
    let part2 = dir.join("part2.pdf");
    assert_eq!(split_pdf(&sample, "1-5", false, &part1).unwrap(), 5);
    assert_eq!(split_pdf(&sample, "6-11", false, &part2).unwrap(), 6);
    let merged = dir.join("remerged.pdf");
    assert_eq!(merge_pdfs(&[part1.clone(), part2], &merged).unwrap(), 11);
    assert_eq!(inspect_pdf(&merged).unwrap().page_count, 11);

    // 6. add_watermark_and_numbers + pages_per_sheet + crop_pdf + resize_pdf_pages
    let wm = dir.join("wm.pdf");
    assert_eq!(
        add_watermark_and_numbers(
            &part1,
            &wm,
            &WatermarkOptions {
                text: "LAB REPORT".into(),
                font_size: 40.0,
                angle_deg: 30.0,
                opacity: 0.25,
                add_page_numbers: true,
            }
        )
        .unwrap(),
        5
    );
    let nup = dir.join("nup4.pdf");
    assert_eq!(pages_per_sheet(&part1, &nup, 4).unwrap(), 2);

    let cropped = dir.join("cropped.pdf");
    assert_eq!(
        crop_pdf(&part1, &cropped, 20.0, 20.0, 20.0, 20.0).unwrap(),
        5
    );
    let resized = dir.join("resized.pdf");
    assert_eq!(
        resize_pdf_pages(&cropped, &resized, PageSizePreset::A4).unwrap(),
        5
    );

    // 7. web_optimize_pdf, compare_pdfs, edit_bookmarks, edit_metadata, remove_metadata, repair_pdf
    let web = dir.join("web.pdf");
    let (_, web_after) = web_optimize_pdf(&part1, &web).unwrap();
    assert!(web_after > 0);

    let cmp = compare_pdfs(&sample, &merged).unwrap();
    assert_eq!(cmp.pages_a, 11);
    assert_eq!(cmp.pages_b, 11);

    let bms = dir.join("bms.pdf");
    assert_eq!(
        edit_bookmarks(
            &part1,
            &bms,
            &[("Section 1".into(), 1), ("Section 2".into(), 4)]
        )
        .unwrap(),
        2
    );
    assert_eq!(inspect_pdf(&bms).unwrap().bookmarks.len(), 2);

    let meta = dir.join("meta.pdf");
    edit_metadata(
        &bms,
        &meta,
        &PdfMetadata {
            title: "UHV-II Lab Reports".into(),
            author: "Lab".into(),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        inspect_pdf(&meta).unwrap().metadata.title,
        "UHV-II Lab Reports"
    );

    let stripped = dir.join("stripped.pdf");
    remove_metadata(&meta, &stripped).unwrap();
    assert!(inspect_pdf(&stripped).unwrap().metadata.title.is_empty());

    let repaired = dir.join("repaired.pdf");
    assert_eq!(repair_pdf(&stripped, &repaired).unwrap(), 5);
}

#[test]
#[ignore = "requires external samples in the workspace parent"]
fn m4_real_world_screenshots_652_to_662_images_to_pdf_and_preview() {
    let parent = workspace_parent_dir();
    let shots: Vec<PathBuf> = (652..=662)
        .map(|n| parent.join(format!("Screenshot ({}).png", n)))
        .collect();
    let dir = TempDirGuard::new("real_screenshots");
    let out_pdf = dir.join("screenshots_11.pdf");
    let count = images_to_pdf(&shots, &out_pdf, PageSizePreset::FitToImage, 0.0).unwrap();
    assert_eq!(count, 11);

    let info = inspect_pdf(&out_pdf).unwrap();
    assert_eq!(info.page_count, 11);

    let bundle = render_pdf_preview(&out_pdf, 240, 11).unwrap();
    assert_eq!(bundle.total_pages, 11);
    assert_eq!(bundle.pages.len(), 11);
    for p in &bundle.pages {
        assert!(p.width > 0 && p.height > 0);
        assert_eq!(p.rgba.len(), p.width * p.height * 4);
    }
}

// =============================================================================
// Phase 2 Tests (Items 8–16)
// =============================================================================

pub(crate) fn p2_make_pdf(path: &Path, pages: u32, text: &str) {
    use lopdf::content::{Content, Operation};
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! {
            "F1" => font_id,
        },
    });
    let mut kids = Vec::new();
    for i in 1..=pages {
        let content = Content {
            operations: vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 14.into()]),
                Operation::new("Td", vec![72.into(), 720.into()]),
                Operation::new(
                    "Tj",
                    vec![Object::string_literal(format!("{} {}", text, i))],
                ),
                Operation::new("ET", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            "Resources" => resources_id,
            "Contents" => content_id,
        });
        kids.push(Object::Reference(page_id));
    }
    let pages_dict = dictionary! {
        "Type" => "Pages",
        "Kids" => kids,
        "Count" => pages as i64,
    };
    doc.objects.insert(pages_id, Object::Dictionary(pages_dict));
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.save(path).unwrap();
}

#[test]
fn selected_pages_export_preserves_order_rotation_and_selection() {
    use crate::pdf_engine::*;
    let dir = TempDirGuard::new("selected_export");
    let src = dir.join("sample.pdf");
    p2_make_pdf(&src, 4, "Selected Export");
    let transforms = vec![
        PageTransform {
            original_page: 3,
            rotation_delta: 90,
        },
        PageTransform {
            original_page: 1,
            rotation_delta: 0,
        },
    ];

    let pdf_out = dir.join("selected.pdf");
    let pdf_pages = transform_pages_cancellable(&src, &pdf_out, &transforms, None).unwrap();
    assert_eq!(pdf_pages, 2);
    assert_eq!(inspect_pdf(&pdf_out).unwrap().page_count, 2);

    let txt_out = dir.join("selected.txt");
    let (pages, chars) = pdf_pages_to_text_cancellable(&src, &txt_out, &transforms, None).unwrap();
    assert_eq!(pages, 2);
    assert!(chars > 0);
    let text = std::fs::read_to_string(&txt_out).unwrap();
    let p3 = text.find("=== Page 3 ===").unwrap();
    let p1 = text.find("=== Page 1 ===").unwrap();
    assert!(p3 < p1, "selected order must be kept");
    assert!(!text.contains("=== Page 2 ==="));
    assert!(!text.contains("=== Page 4 ==="));

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    {
        let img_dir = dir.join("selected_imgs");
        let exported = pdf_pages_to_images_cancellable(
            &src,
            &img_dir,
            &transforms,
            ImageExportFormat::Png,
            96,
            None,
        )
        .unwrap();
        assert_eq!(exported, 2);
        let rotated = image::open(img_dir.join("sample_page_003.png")).unwrap();
        let plain = image::open(img_dir.join("sample_page_001.png")).unwrap();
        assert!(rotated.width() > rotated.height());
        assert!(plain.height() > plain.width());
        assert!(!img_dir.join("sample_page_002.png").exists());
    }
}

#[test]
fn phase2_pdf_to_text_and_pdf_to_images() {
    use crate::pdf_engine::*;
    let dir = TempDirGuard::new("p2_convert");
    let src = dir.join("sample.pdf");
    p2_make_pdf(&src, 3, "Hello Phase Two");

    let txt_out = dir.join("out.txt");
    let (pages, chars) = pdf_to_text_cancellable(&src, &txt_out, None).unwrap();
    assert_eq!(pages, 3);
    assert!(chars > 0);
    let content = std::fs::read_to_string(&txt_out).unwrap();
    assert!(content.contains("Hello Phase Two"));

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    {
        let img_dir = dir.join("imgs");
        let n =
            pdf_to_images_cancellable(&src, &img_dir, ImageExportFormat::Png, 96, None).unwrap();
        assert_eq!(n, 3);
        let jpg_dir = dir.join("jpgs");
        let n2 =
            pdf_to_images_cancellable(&src, &jpg_dir, ImageExportFormat::Jpg, 96, None).unwrap();
        assert_eq!(n2, 3);
        for (dir, ext) in [(&img_dir, "png"), (&jpg_dir, "jpg")] {
            let read = |page| {
                image::open(dir.join(format!("sample_page_{page:03}.{ext}")))
                    .unwrap()
                    .to_rgb8()
            };
            let first = read(1);
            assert!(first.width() > 0 && first.height() > first.width());
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            assert_eq!(first.dimensions(), (816, 1056));
            assert!(first.pixels().any(|p| p[0] < 100));
            assert!(first != read(3), "different pages rendered identically");
            if ext == "jpg" {
                let reference = image::open(img_dir.join("sample_page_001.png"))
                    .unwrap()
                    .to_rgb8();
                assert_eq!(reference.dimensions(), first.dimensions());
                // Compare ink regions so a mostly white page cannot hide missing text.
                let mut ink = 0u64;
                let mut error = 0u64;
                for (a, b) in reference.pixels().zip(first.pixels()) {
                    if a[0].min(b[0]) < 180 {
                        ink += 1;
                        error += u64::from(a[0].abs_diff(b[0]));
                    }
                }
                assert!(ink > 0 && error < 25 * ink, "JPEG and PNG ink diverged");
            }
        }
    }
}

#[test]
fn phase2_page_numbers_and_watermark_advanced() {
    use crate::pdf_engine::*;
    let dir = TempDirGuard::new("p2_stamp");
    let src = dir.join("src.pdf");
    p2_make_pdf(&src, 4, "Stamp Base");

    let numbered = dir.join("numbered.pdf");
    let pn_opts = PageNumberOptions {
        position: PageNumberPosition::TopRight,
        format: PageNumberFormat::PageN,
        start_number: 5,
        font_size: 12.0,
        margin_pt: 20.0,
        page_range: "2-4".to_string(),
    };
    assert_eq!(
        add_page_numbers_advanced_cancellable(&src, &numbered, &pn_opts, None).unwrap(),
        3
    );
    assert_eq!(inspect_pdf(&numbered).unwrap().page_count, 4);

    let wm_out = dir.join("watermarked.pdf");
    let wm_cfg = WatermarkConfig {
        text: "DRAFT COPY".to_string(),
        image_path: None,
        font_size: 36.0,
        angle_deg: 30.0,
        opacity: 0.3,
        color_rgb: [0.8, 0.2, 0.1],
        position: WatermarkPosition::Tile,
        page_range: "1,3".to_string(),
        image_scale: 0.25,
    };
    assert_eq!(
        add_watermark_advanced_cancellable(&numbered, &wm_out, &wm_cfg, None).unwrap(),
        2
    );
    assert_eq!(inspect_pdf(&wm_out).unwrap().page_count, 4);
}

#[test]
fn phase2_aes256_protect_and_unlock_roundtrip() {
    use crate::pdf_engine::*;
    let dir = TempDirGuard::new("p2_aes256");
    let src = dir.join("plain.pdf");
    p2_make_pdf(&src, 2, "Secret Content");

    let enc = dir.join("aes256.pdf");
    let perms = PdfPermissions {
        allow_print: true,
        allow_copy: false,
        allow_edit: false,
    };
    protect_pdf_aes256_cancellable(&src, &enc, "pass123", "owner456", perms, None).unwrap();
    let info = inspect_pdf(&enc).unwrap();
    assert!(info.is_encrypted);

    let dec = dir.join("unlocked.pdf");
    unlock_pdf_cancellable(&enc, &dec, "pass123", None).unwrap();
    let dec_info = inspect_pdf(&dec).unwrap();
    assert!(!dec_info.is_encrypted);
    assert_eq!(dec_info.page_count, 2);
}

#[test]
fn phase2_compress_advanced_redact_split_merge_and_batch() {
    use crate::pdf_engine::*;
    let dir = TempDirGuard::new("p2_multi");
    let src = dir.join("source.pdf");
    p2_make_pdf(&src, 6, "Sensitive Data Line");

    // Compress advanced + estimate
    let est = estimate_compressed_size_bytes(&src, 60);
    assert!(est > 0);
    let comp = dir.join("comp.pdf");
    let (before, after) =
        compress_pdf_advanced_cancellable(&src, &comp, 65, Some(1200), Some(100), true, None)
            .unwrap();
    assert!(before > 0 && after > 0);

    // Redact PDF
    let red = dir.join("redacted.pdf");
    let rects = vec![RedactionRect {
        page: 1,
        x0: 0.0,
        y0: 0.0,
        x1: 1.0,
        y1: 1.0,
    }];
    assert_eq!(redact_pdf_cancellable(&src, &red, &rects, None).unwrap(), 1);
    assert_eq!(inspect_pdf(&red).unwrap().page_count, 6);

    // Split EveryN & BySizeKb
    let every_dir = dir.join("every2");
    assert_eq!(
        split_pdf_advanced_cancellable(&src, SplitMode::EveryN(2), &every_dir, None).unwrap(),
        3
    );
    let size_dir = dir.join("bysize");
    assert!(
        split_pdf_advanced_cancellable(&src, SplitMode::BySizeKb(32), &size_dir, None).unwrap()
            >= 1
    );

    // Merge with per-file page ranges
    let src2 = dir.join("source2.pdf");
    p2_make_pdf(&src2, 4, "Second File");
    let merged = dir.join("merged_rng.pdf");
    let items = vec![
        (src.clone(), "1-2".to_string()),
        (src2.clone(), "3-4".to_string()),
    ];
    assert_eq!(
        merge_pdfs_with_ranges_cancellable(&items, &merged, None).unwrap(),
        4
    );
    assert_eq!(inspect_pdf(&merged).unwrap().page_count, 4);

    // Parallel batch runner
    let files = vec![src.clone(), src2.clone()];
    let done_count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let done_ref = done_count.clone();
    run_batch_parallel(
        &files,
        |p| {
            let out = p.with_file_name(format!(
                "{}_b.pdf",
                p.file_stem().unwrap().to_str().unwrap()
            ));
            remove_metadata_cancellable(p, &out, None)?;
            Ok("ok".into())
        },
        move |_idx, status| {
            if matches!(status, BatchStatus::Done(_)) {
                done_ref.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        },
    );
    assert_eq!(done_count.load(std::sync::atomic::Ordering::SeqCst), 2);
}

// =============================================================================
// Phase 3 Tests (Config persistence, friendly errors, settings)
// =============================================================================

#[test]
fn phase3_config_json_roundtrip_and_friendly_errors() {
    use crate::config::{friendly_error_message, AppConfig, PreviewQuality, ThemeMode};

    let cfg = AppConfig {
        theme_mode: ThemeMode::Dark,
        ask_before_overwrite: false,
        preview_quality: PreviewQuality::High,
        enable_local_log: false,
        first_run_dismissed: true,
        android_prompt_seen: true,
        window_width: 1280.0,
        window_height: 800.0,
        default_output_dir: Some(PathBuf::from(r"C:\Temp\Out")),
        last_used_dir: Some(PathBuf::from(r"C:\Temp\Last")),
        recent_files: vec![PathBuf::from(r"C:\Docs\my file.pdf")],
        ..Default::default()
    };

    let json = cfg.to_json();
    let parsed = AppConfig::from_json(&json);
    assert_eq!(parsed.theme_mode, ThemeMode::Dark);
    assert!(!parsed.ask_before_overwrite);
    assert_eq!(parsed.preview_quality, PreviewQuality::High);
    assert!(!parsed.enable_local_log);
    assert!(parsed.first_run_dismissed);
    assert!(parsed.android_prompt_seen);
    assert_eq!(parsed.window_width, 1280.0);
    assert_eq!(parsed.window_height, 800.0);
    assert_eq!(
        parsed.default_output_dir,
        Some(PathBuf::from(r"C:\Temp\Out"))
    );
    assert_eq!(parsed.last_used_dir, Some(PathBuf::from(r"C:\Temp\Last")));
    assert_eq!(
        parsed.recent_files,
        vec![PathBuf::from(r"C:\Docs\my file.pdf")]
    );

    // Legacy backward-compatibility: dark_theme=true maps to ThemeMode::Dark
    let legacy = AppConfig::from_json(r#"{ "dark_theme": true }"#);
    assert_eq!(legacy.theme_mode, ThemeMode::Dark);

    // Ensure test config dir is isolated from real APPDATA
    let cfg_dir = crate::config::app_data_dir();
    assert!(
        cfg_dir.to_string_lossy().contains("rustpdf_test_cfg_")
            || std::env::var("RUSTPDF_CONFIG_DIR").is_ok(),
        "Tests must not write to the user's real APPDATA directory: {}",
        cfg_dir.display()
    );

    assert!(friendly_error_message("Invalid password").contains("password-protected"));
    assert!(friendly_error_message("corrupt xref table").contains("Repair PDF"));
    assert!(friendly_error_message("os error 5 access denied").contains("another app"));
}

#[test]
fn redesign_batch_cancel_flag_skips_pending_items() {
    use crate::pdf_engine::{run_batch_parallel_cancellable, BatchStatus};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    let files = vec![
        PathBuf::from("a.pdf"),
        PathBuf::from("b.pdf"),
        PathBuf::from("c.pdf"),
    ];
    let cancel = Arc::new(AtomicBool::new(true));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen_cb = Arc::clone(&seen);
    run_batch_parallel_cancellable(
        &files,
        cancel,
        |_| -> anyhow::Result<String> { Ok("should not run".into()) },
        move |idx, status| {
            let mut g = seen_cb.lock().unwrap();
            g.push((
                idx,
                matches!(status, BatchStatus::Failed(ref m) if m == "Cancelled"),
            ));
        },
    );
    let results = seen.lock().unwrap();
    assert_eq!(results.len(), 3);
    assert!(results.iter().all(|(_, was_cancelled)| *was_cancelled));
    assert!(!Arc::new(AtomicBool::new(false)).load(Ordering::Relaxed));
}

#[test]
fn redesign_ingest_batch_and_merge_routes_cleanly() {
    let dir = TempDirGuard::new("redesign_ingest");
    let a = dir.join("one.pdf");
    let b = dir.join("two.pdf");
    p2_make_pdf(&a, 2, "A");
    p2_make_pdf(&b, 3, "B");

    let mut app = RustPdfApp::new_for_test();
    app.navigate_to(Tool::Batch);
    app.ingest_paths(vec![a.clone(), b.clone()]);
    assert_eq!(app.active_tool(), Tool::Batch);
    assert!(app.validate_for_save(Tool::Batch).is_ok());

    app.navigate_to(Tool::Merge);
    app.ingest_paths(vec![a.clone(), b.clone()]);
    assert_eq!(app.merge_files().len(), 2);
}

// =============================================================================
// Phase 4 Stress Tests (500-page PDF & Unicode filenames/paths)
// =============================================================================

pub(crate) fn assert_white_preview(rgb: &[u8]) {
    // Poppler can round neutral white down one level when scaling a raster page.
    if cfg!(target_os = "linux") && rgb == [254; 3] {
        return;
    }
    assert_eq!(rgb, &[255; 3]);
}

#[test]
fn repeated_document_operations_preserve_source_and_outputs() {
    use crate::pdf_engine::{redact_pdf_cancellable, RedactionRect};
    let dir = TempDirGuard::new("repeat");
    let source = dir.join("source.pdf");
    let output = dir.join("copy.pdf");
    p2_make_pdf(&source, 2, "Repeated export");
    let original = fs::read(&source).unwrap();
    let rounds = stress_rounds();
    let mut timings = Vec::with_capacity(rounds);
    for round in 0..rounds {
        let start = std::time::Instant::now();
        let page = (round % 2) + 1;
        let mask = RedactionRect {
            page: page as u32,
            x0: 0.25,
            y0: 0.25,
            x1: 0.75,
            y1: 0.75,
        };
        redact_pdf_cancellable(&source, &output, &[mask], None).unwrap();
        assert_eq!(inspect_pdf(&output).unwrap().page_count, 2);
        for index in 0..2 {
            let rendered = crate::pdf_preview::render_single_pdf_page(&output, index, 144).unwrap();
            let center = ((rendered.height / 2) * rendered.width + rendered.width / 2) * 4;
            let rgb = &rendered.rgba[center..center + 3];
            if index + 1 == page {
                assert_eq!(rgb, &[0; 3]);
            } else {
                assert_white_preview(rgb);
            }
        }
        assert_eq!(fs::read(&source).unwrap(), original);
        assert_eq!(fs::read_dir(source.parent().unwrap()).unwrap().count(), 2);
        timings.push(start.elapsed());
    }
    timings.sort_unstable();
    eprintln!(
        "Repeated export ({rounds} rounds) median {:?}, p95 {:?}",
        timings[rounds / 2],
        timings[(rounds * 95).div_ceil(100) - 1]
    );
}

#[test]
fn phase4_large_500_page_and_unicode_path() {
    use crate::pdf_engine::*;

    let dir = TempDirGuard::new("p4_stress");
    let unicode_dir = dir.join("दस्तावेज़_日本語_folder");
    std::fs::create_dir_all(&unicode_dir).unwrap();
    let src = unicode_dir.join("large_500_रिपोर्ट.pdf");

    p2_make_pdf(&src, 500, "Stress Page");
    let info = inspect_pdf(&src).unwrap();
    assert_eq!(info.page_count, 500);

    let split_out = unicode_dir.join("split_50.pdf");
    assert_eq!(
        split_pdf_cancellable(&src, "1-50", false, &split_out, None).unwrap(),
        50
    );
    assert_eq!(inspect_pdf(&split_out).unwrap().page_count, 50);

    let comp_out = unicode_dir.join("compressed_500.pdf");
    let (b, a) = compress_pdf_cancellable(&src, &comp_out, CompressionLevel::Low, None).unwrap();
    assert!(b > 0 && a > 0);
    assert_eq!(inspect_pdf(&comp_out).unwrap().page_count, 500);

    let stripped = unicode_dir.join("stripped_50.pdf");
    remove_metadata_cancellable(&split_out, &stripped, None).unwrap();
    let repaired = unicode_dir.join("repaired_50.pdf");
    assert_eq!(
        repair_pdf_cancellable(&stripped, &repaired, None).unwrap(),
        50
    );
}

#[test]
fn cli_launch_args_and_hotkey_config_roundtrip() {
    use crate::config::{AppConfig, QuickOpenHotkey};
    use crate::windows_integration::parse_launch_args;

    let a1 = parse_launch_args(["--view", r"C:\docs\guide.pdf"]);
    assert!(a1.open_in_viewer);
    assert_eq!(
        a1.path.as_deref().and_then(|p| p.to_str()),
        Some(r"C:\docs\guide.pdf")
    );

    let a2 = parse_launch_args([r"C:\docs\guide.pdf"]);
    assert!(!a2.open_in_viewer);
    assert_eq!(
        a2.path.as_deref().and_then(|p| p.to_str()),
        Some(r"C:\docs\guide.pdf")
    );

    let a3 = parse_launch_args(["--view", r"C:\docs\notes.txt"]);
    assert!(a3.open_in_viewer);
    assert!(a3.path.is_none());

    let cfg = AppConfig {
        quick_open_hotkey: QuickOpenHotkey::AltSpace,
        ..Default::default()
    };
    let json = cfg.to_json();
    let parsed = AppConfig::from_json(&json);
    assert_eq!(parsed.quick_open_hotkey, QuickOpenHotkey::AltSpace);
}

#[test]
fn bookmarks_preserve_children_under_header_without_dest() {
    use crate::pdf_engine::*;
    use lopdf::{dictionary, Document, Object};

    let dir = TempDirGuard::new("bm_header_nodest");
    let src = dir.join("base.pdf");
    p2_make_pdf(&src, 3, "Bookmark Test");

    let mut doc = Document::load(&src).unwrap();
    let pages: Vec<_> = doc.get_pages().into_values().collect();
    let catalog_id = doc.catalog().unwrap().clone();
    let _ = catalog_id;
    let root_id = doc.trailer.get(b"Root").unwrap().as_reference().unwrap();

    // Child bookmark pointing to page 2
    let child_id = doc.add_object(Object::Dictionary(dictionary! {
        "Title" => Object::string_literal("Child Section"),
        "Dest" => vec![Object::Reference(pages[1]), Object::Name(b"Fit".to_vec())],
    }));
    // Parent header bookmark with NO Dest or A action
    let header_id = doc.add_object(Object::Dictionary(dictionary! {
        "Title" => Object::string_literal("Unlinked Header"),
        "First" => child_id,
        "Last" => child_id,
        "Count" => 1_i64,
    }));
    let outlines_id = doc.add_object(Object::Dictionary(dictionary! {
        "Type" => "Outlines",
        "First" => header_id,
        "Last" => header_id,
        "Count" => 1_i64,
    }));
    if let Ok(Object::Dictionary(cat)) = doc.get_object_mut(root_id) {
        cat.set("Outlines", outlines_id);
    }
    doc.save(&src).unwrap();

    let info = inspect_pdf(&src).unwrap();
    let flat = flatten_bookmarks(&info.bookmarks);
    assert!(
        flat.iter()
            .any(|(title, page)| title == "Child Section" && *page == 2),
        "expected nested Child Section under destinationless header, got: {flat:?}"
    );
}

#[test]
fn truncated_pdf_does_not_replace_existing_export() {
    let dir = TempDirGuard::new("truncated");
    let input = dir.join("broken.pdf");
    let output = dir.join("existing.pdf");
    build_simple_pdf(&output, 1, 200., 300., "Keep this");
    let original = fs::read(&output).unwrap();
    for bytes in [b"".as_slice(), b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog"] {
        fs::write(&input, bytes).unwrap();
        assert!(inspect_pdf(&input).is_err());
        assert!(remove_metadata(&input, &output).is_err());
        assert_eq!(fs::read(&output).unwrap(), original);
    }
}

#[test]
fn tool_row_exposes_distinct_accessible_actions() {
    use crate::ui_kit::{tool_row, ToolRow};
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    ctx.enable_accesskit();
    for (is_fav, action) in [
        (false, "Add Merge PDF to Favorites"),
        (true, "Remove Merge PDF from Favorites"),
    ] {
        let output = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                tool_row(
                    ui,
                    "merge",
                    280.0,
                    ToolRow {
                        icon: icons::IconKind::Merge,
                        title: "Merge PDF",
                        description: "Combine files",
                        is_fav,
                        color: Color32::BLUE,
                    },
                );
            });
        });
        let tree = output.platform_output.accesskit_update.unwrap();
        for label in ["Merge PDF", action] {
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, node)| node.role() == egui::accesskit::Role::Button
                        && node.label() == Some(label)),
                "Missing button {label}"
            );
        }
    }
}

#[test]
fn streamed_text_export_preserves_output_on_late_invalid_page() {
    let dir = TempDirGuard::new("text_atomic");
    let input = dir.join("input.pdf");
    let output = dir.join("out.txt");
    build_simple_pdf(&input, 2, 200., 300., "Sample");
    fs::write(&output, b"existing").unwrap();
    let page = |original_page| PageTransform {
        original_page,
        rotation_delta: 0,
    };
    assert!(
        pdf_engine::pdf_pages_to_text_cancellable(&input, &output, &[page(1), page(3)], None)
            .is_err()
    );
    assert_eq!(fs::read(&output).unwrap(), b"existing");
    let result =
        pdf_engine::pdf_pages_to_text_cancellable(&input, &output, &[page(2), page(1)], None)
            .unwrap();
    assert_eq!(result.0, 2);
    let text = fs::read_to_string(&output).unwrap();
    assert!(text.starts_with("=== Page 2 ===\n"));
    assert!(text.contains("\n\n=== Page 1 ===\n"));
}

#[test]
fn large_text_export_matches_page_order_and_counts() {
    let dir = TempDirGuard::new("large_text");
    let input = dir.join("input.pdf");
    let output = dir.join("output.txt");
    let count = 1000;
    build_simple_pdf(&input, count, 612., 792., "Report");
    let start = std::time::Instant::now();
    let info = inspect_pdf(&input).unwrap();
    let inspection = start.elapsed();
    assert_eq!(info.page_count, count);
    let start = std::time::Instant::now();
    let result = pdf_engine::pdf_to_text_cancellable(&input, &output, None).unwrap();
    eprintln!(
        "{count} pages: inspection {inspection:?}, text export {:?}",
        start.elapsed()
    );
    let mut expected = String::new();
    let mut chars = 0;
    for page in 1..=count {
        let text = format!("Report-P{page}");
        chars += text.len();
        expected.push_str(&format!("=== Page {page} ===\n{text}\n\n"));
    }
    assert_eq!(result, (count, chars));
    assert_eq!(fs::read_to_string(output).unwrap(), expected);
}

#[test]
fn text_export_keeps_nested_resources_rotation_and_duplicate_pages() {
    let dir = TempDirGuard::new("nested_text");
    let input = dir.join("input.pdf");
    let output = dir.join("selected.txt");
    build_simple_pdf(&input, 2, 612., 792., "Nested");
    let mut doc = Document::load(&input).unwrap();
    let root = doc
        .catalog()
        .unwrap()
        .get(b"Pages")
        .unwrap()
        .as_reference()
        .unwrap();
    let ids = doc.get_pages();
    let resources = doc
        .get_dictionary_mut(ids[&2])
        .unwrap()
        .remove(b"Resources")
        .unwrap();
    let branch = doc.add_object(dictionary! {
        "Type"=>"Pages", "Parent"=>root, "Count"=>1, "Kids"=>vec![Object::Reference(ids[&2])],
        "Resources"=>resources, "CropBox"=>vec![0.into(),0.into(),240.into(),300.into()]
    });
    let leaf = doc.get_dictionary_mut(ids[&2]).unwrap();
    leaf.set("Parent", branch);
    leaf.remove(b"MediaBox");
    let tree = doc.get_dictionary_mut(root).unwrap();
    tree.set(
        "Kids",
        vec![Object::Reference(ids[&1]), Object::Reference(branch)],
    );
    tree.set("Rotate", 90);
    tree.set("MediaBox", vec![0.into(), 0.into(), 400.into(), 600.into()]);
    doc.save(&input).unwrap();
    let original = fs::read(&input).unwrap();
    assert_eq!(inspect_pdf(&input).unwrap().page_sizes_pt[1], (300., 240.));
    let transforms = [2, 1, 2].map(|original_page| PageTransform {
        original_page,
        rotation_delta: 0,
    });
    pdf_engine::pdf_pages_to_text_cancellable(&input, &output, &transforms, None).unwrap();
    assert_eq!(
        fs::read_to_string(output).unwrap(),
        "=== Page 2 ===\nNested-P2\n\n=== Page 1 ===\nNested-P1\n\n=== Page 2 ===\nNested-P2\n\n"
    );
    assert_eq!(fs::read(input).unwrap(), original);
}

mod regression;

fn stress_rounds() -> usize {
    let rounds = std::env::var("RUSTPDF_STRESS_ROUNDS")
        .map(|value| value.parse::<usize>().expect("invalid stress round count"))
        .unwrap_or(2);
    assert!((1..=1000).contains(&rounds));
    rounds
}

#[test]
fn accessibility_control_states() {
    use crate::ui_kit as kit;
    use egui::accesskit::{Role, Toggled};
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    ctx.enable_accesskit();
    let output = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            kit::primary_button(ui, "Export", true, false);
            kit::secondary_button(ui, "Cancel", false);
            kit::ghost_button(ui, "Undo", false, true);
            kit::danger_button(ui, "Delete", true);
            kit::toggle_switch(ui, "Ask before overwriting", &mut true, true);
            kit::segmented_control(ui, "quality", &["Low", "High"], &mut 1usize);
            kit::file_row(
                ui,
                0,
                2,
                kit::FileRow {
                    name: "report.pdf",
                    full_path: "C:/report.pdf",
                    meta: "1 page",
                    badge: None,
                    reorderable: true,
                },
            );
        });
    });
    let tree = output.platform_output.accesskit_update.unwrap();
    let find = |label: &str| {
        tree.nodes
            .iter()
            .map(|(_, node)| node)
            .find(|node| node.label() == Some(label))
            .unwrap_or_else(|| panic!("Missing {label}"))
    };
    for label in [
        "Export",
        "Undo",
        "Delete",
        "Remove report.pdf",
        "Move report.pdf down",
    ] {
        assert_eq!(find(label).role(), Role::Button);
        assert!(!find(label).is_disabled());
    }
    assert!(find("Cancel").is_disabled());
    assert!(find("Move report.pdf up").is_disabled());
    assert_eq!(find("Ask before overwriting").role(), Role::CheckBox);
    assert_eq!(
        find("Ask before overwriting").toggled(),
        Some(Toggled::True)
    );
    assert_eq!(find("High").role(), Role::RadioButton);
    assert_eq!(find("High").toggled(), Some(Toggled::True));
    assert_eq!(find("Low").toggled(), Some(Toggled::False));
}

#[test]
fn accessibility_keyboard_skips_disabled_and_activates_toggle() {
    use crate::ui_kit as kit;
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut checked = false;
    let mut frame = |key: Option<egui::Key>| {
        let mut input = egui::RawInput::default();
        if let Some(key) = key {
            input.events.push(egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
        let mut result = (false, false, false);
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let first = kit::primary_button(ui, "Save", true, false);
                if key.is_none() {
                    first.request_focus();
                }
                kit::secondary_button(ui, "Unavailable", false);
                let toggle = kit::toggle_switch(ui, "Ask before overwriting", &mut checked, true);
                result = (toggle.has_focus(), toggle.changed(), checked);
            });
        });
        result
    };
    frame(None);
    assert!(frame(Some(egui::Key::Tab)).0);
    assert_eq!(frame(Some(egui::Key::Space)), (true, true, true));
}

#[test]
fn merge_arrow_clicks_do_not_start_drag() {
    use crate::ui_kit::{merge_file_row, FileRow};
    use egui::{Event, PointerButton, Pos2, Rect, Vec2};
    for width in [420.0, 880.0] {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut range = String::from("1-2");
        let mut frame = |events| {
            let mut result = None;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 480.0))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let (row, drag) = merge_file_row(
                        ui,
                        1,
                        3,
                        FileRow {
                            name: "report.pdf",
                            full_path: "report.pdf",
                            meta: "2 pages",
                            badge: None,
                            reorderable: true,
                        },
                        &mut range,
                    );
                    assert!(!drag.drag_started());
                    result = Some(row);
                });
            });
            result.unwrap()
        };
        let rect = frame(vec![]).rect;
        for (offset, up) in [(94.0, true), (60.0, false)] {
            let pos = Pos2::new(rect.right() - offset, rect.top() + 32.0);
            let button = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            frame(vec![Event::PointerMoved(pos), button(true)]);
            let row = frame(vec![button(false)]);
            assert_eq!((row.move_up, row.move_down, row.remove), (up, !up, false));
        }
        assert_eq!(range, "1-2");
    }
}

#[test]
fn single_line_values_and_hints_are_vertically_centered() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    for dark in [false, true] {
        crate::theme::apply_studio_theme(&ctx, dark);
        for value in ["", "1-3, 5"] {
            let mut field = egui::Rect::NOTHING;
            let mut input = value.to_string();
            let output = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    field = crate::ui_kit::text_input(
                        ui,
                        "Pages",
                        &mut input,
                        "e.g. 2, 4-6",
                        None,
                        Some("Check the range"),
                    )
                    .rect;
                });
            });
            let expected = if value.is_empty() {
                "e.g. 2, 4-6"
            } else {
                value
            };
            let center = output
                .shapes
                .iter()
                .find_map(|item| match &item.shape {
                    egui::Shape::Text(text) if text.galley.text() == expected => {
                        Some(text.pos.y + text.galley.size().y * 0.5)
                    }
                    _ => None,
                })
                .expect("text field rendered");
            assert!((field.center().y - center).abs() <= 1.0);
        }
    }
}
