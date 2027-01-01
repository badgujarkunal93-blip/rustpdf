use anyhow::{anyhow, bail, Context, Result};
use image::{DynamicImage, GenericImageView, ImageDecoder, ImageReader, RgbImage};
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream, StringFormat};
use std::collections::{HashMap, HashSet};
use std::fs;
#[cfg(target_os = "android")]
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

// Android includes this file by path. Resolve sibling sources relative to this file.
#[path = "pdf_engine/compression.rs"]
mod compression;
#[path = "pdf_engine/export.rs"]
mod export;
#[path = "pdf_engine/flatten.rs"]
mod flatten;
#[path = "pdf_engine/images.rs"]
mod images;
#[path = "pdf_engine/maintenance.rs"]
mod maintenance;
#[path = "pdf_engine/pages.rs"]
mod pages;
#[path = "pdf_engine/security.rs"]
mod security;
#[path = "pdf_engine/split_merge.rs"]
mod split_merge;
#[path = "pdf_engine/stamps.rs"]
mod stamps;

pub use compression::*;
pub use export::*;
pub use flatten::*;
pub use images::*;
pub use maintenance::*;
pub use pages::*;
pub use security::*;
pub use split_merge::*;
pub use stamps::*;

pub type CancelFlag = Arc<AtomicBool>;

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Default)]
pub struct PdfMetadata {
    pub title: String,
    pub author: String,
    pub subject: String,
    pub keywords: String,
    pub creator: String,
    pub producer: String,
}

#[derive(Debug, Clone)]
pub struct PdfInfo {
    pub page_count: usize,
    pub version: String,
    pub file_size_bytes: u64,
    pub is_encrypted: bool,
    pub metadata: PdfMetadata,
    pub page_sizes_pt: Vec<(f32, f32)>,
    pub bookmarks: Vec<Bookmark>,
}

/// Hierarchical bookmark (outline) entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bookmark {
    pub title: String,
    pub page: u32,
    pub children: Vec<Bookmark>,
}

impl Bookmark {
    pub fn new(title: String, page: u32) -> Self {
        Self {
            title,
            page,
            children: Vec::new(),
        }
    }
}

/// Flatten a tree of Bookmarks into a flat list of (title, page) tuples.
pub fn flatten_bookmarks(bookmarks: &[Bookmark]) -> Vec<(String, u32)> {
    let mut result = Vec::new();
    fn walk(bm: &Bookmark, out: &mut Vec<(String, u32)>) {
        out.push((bm.title.clone(), bm.page));
        for child in &bm.children {
            walk(child, out);
        }
    }
    for bm in bookmarks {
        walk(bm, &mut result);
    }
    result
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompressionLevel {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageSizePreset {
    FitToImage,
    A4,
    Letter,
}

#[derive(Debug, Clone)]
pub struct PageTransform {
    /// 1-based original page number
    pub original_page: u32,
    /// Additional clockwise rotation in degrees (0, 90, 180, 270)
    pub rotation_delta: i32,
}

#[derive(Debug, Clone)]
pub struct WatermarkOptions {
    pub text: String,
    pub font_size: f32,
    pub angle_deg: f32,
    pub opacity: f32,
    pub add_page_numbers: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortMode {
    Reverse,
    OddFirst,
    EvenFirst,
}

#[derive(Debug, Clone)]
pub struct PdfCompareReport {
    pub pages_a: usize,
    pub pages_b: usize,
    pub size_a: u64,
    pub size_b: u64,
    pub version_a: String,
    pub version_b: String,
    pub differences: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
struct PageGeometry {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    raw_w: f32,
    raw_h: f32,
    rotate: i32,
}

impl PageGeometry {
    fn visual_size(self) -> (f32, f32) {
        if self.rotate == 90 || self.rotate == 270 {
            (self.raw_h, self.raw_w)
        } else {
            (self.raw_w, self.raw_h)
        }
    }
}

/// Check an optional cancellation token and return an explicit cancellation error.
pub fn check_cancel(cancel: Option<&AtomicBool>) -> Result<()> {
    if let Some(flag) = cancel {
        if flag.load(Ordering::Relaxed) {
            bail!("Operation cancelled by user.");
        }
    }
    Ok(())
}

/// Format byte size into human-readable string.
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

#[path = "page_ranges.rs"]
mod page_ranges;
#[cfg(any(test, not(target_os = "android")))]
pub use page_ranges::validate_extract_ranges;
pub use page_ranges::{parse_page_ranges, validate_remove_ranges};

// ---------------------------------------------------------------------------
// Cross-cutting helpers: atomic save, encryption guard, text encoding,
// page-tree inheritance, resource merging, CTM isolation
// ---------------------------------------------------------------------------

#[path = "atomic_save.rs"]
mod atomic_save;
use atomic_save::save_with_writer;

fn save_doc_atomic(doc: &mut Document, output: &Path, cancel: Option<&AtomicBool>) -> Result<()> {
    save_with_writer(output, cancel, |w| {
        doc.save_to(w)
            .with_context(|| format!("Failed to serialize PDF to {}", output.display()))?;
        Ok(())
    })
}

fn save_doc_modern_atomic(
    doc: &mut Document,
    output: &Path,
    cancel: Option<&AtomicBool>,
) -> Result<()> {
    save_with_writer(output, cancel, |w| {
        doc.save_modern(w).with_context(|| {
            format!(
                "Failed to serialize web-optimized PDF to {}",
                output.display()
            )
        })?;
        Ok(())
    })
}

pub(crate) fn write_bytes_atomic(
    output: &Path,
    bytes: &[u8],
    cancel: Option<&AtomicBool>,
) -> Result<()> {
    save_with_writer(output, cancel, |w| {
        use std::io::Write;
        w.write_all(bytes)?;
        Ok(())
    })
}

fn unique_file_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let candidate = dir.join(format!("{}.{}", stem, ext));
    if !candidate.exists() {
        return candidate;
    }
    let mut idx = 1usize;
    loop {
        let next = dir.join(format!("{}_{}.{}", stem, idx, ext));
        if !next.exists() {
            return next;
        }
        idx += 1;
    }
}

/// Load a PDF for editing/export.
/// Note: lopdf automatically decrypts owner-only encrypted PDFs (empty user password) on load.
/// If the document remains encrypted (requires user password), tries silent `""` and otherwise
/// returns a clear user-facing error.
fn load_editable_pdf(path: &Path) -> Result<Document> {
    let mut doc =
        Document::load(path).with_context(|| format!("Failed to load {}", path.display()))?;
    ensure_doc_decrypted(&mut doc)?;
    Ok(doc)
}

fn ensure_doc_decrypted(doc: &mut Document) -> Result<()> {
    if doc.is_encrypted() && (doc.decrypt("").is_err() || doc.is_encrypted()) {
        bail!("PDF is password-protected. Unlock it first using Unlock PDF.");
    }
    doc.encryption_state = None;
    Ok(())
}

fn pdf_doc_encoding_char(b: u8) -> char {
    match b {
        0x80 => '\u{2022}', // bullet
        0x81 => '\u{2020}', // dagger
        0x82 => '\u{2021}', // double dagger
        0x83 => '\u{2026}', // ellipsis
        0x84 => '\u{2014}', // em dash
        0x85 => '\u{2013}', // en dash
        0x86 => '\u{0192}', // florin
        0x87 => '\u{2044}', // fraction slash
        0x88 => '\u{2039}', // single left angle quote
        0x89 => '\u{203A}', // single right angle quote
        0x8A => '\u{2212}', // minus sign
        0x8B => '\u{2030}', // per mille
        0x8C => '\u{201E}', // double low-9 quote
        0x8D => '\u{201C}', // left double quote
        0x8E => '\u{201D}', // right double quote
        0x8F => '\u{2018}', // left single quote
        0x90 => '\u{2019}', // right single quote
        0x91 => '\u{201A}', // single low-9 quote
        0x92 => '\u{2122}', // trademark
        0x93 => '\u{FB01}', // fi ligature
        0x94 => '\u{FB02}', // fl ligature
        0x95 => '\u{0141}', // L slash
        0x96 => '\u{0152}', // OE
        0x97 => '\u{0160}', // S caron
        0x98 => '\u{0178}', // Y diaeresis
        0x99 => '\u{017D}', // Z caron
        0x9A => '\u{0131}', // dotless i
        0x9B => '\u{0142}', // l slash
        0x9C => '\u{0153}', // oe
        0x9D => '\u{0161}', // s caron
        0x9E => '\u{017E}', // z caron
        0x9F => '\u{FFFD}',
        0xA0 => '\u{20AC}', // Euro
        _ => b as char,
    }
}

fn decode_pdf_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let mut units = Vec::with_capacity((bytes.len() - 2) / 2);
        for chunk in bytes[2..].as_chunks::<2>().0 {
            units.push(u16::from_be_bytes([chunk[0], chunk[1]]));
        }
        return String::from_utf16_lossy(&units)
            .trim_end_matches('\0')
            .to_string();
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let mut units = Vec::with_capacity((bytes.len() - 2) / 2);
        for chunk in bytes[2..].as_chunks::<2>().0 {
            units.push(u16::from_le_bytes([chunk[0], chunk[1]]));
        }
        return String::from_utf16_lossy(&units)
            .trim_end_matches('\0')
            .to_string();
    }
    if bytes.is_ascii() {
        return String::from_utf8_lossy(bytes).to_string();
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    bytes.iter().map(|&b| pdf_doc_encoding_char(b)).collect()
}

fn encode_pdf_text(s: &str) -> Object {
    if s.is_ascii() {
        Object::string_literal(s)
    } else {
        let mut out = Vec::with_capacity(2 + s.len() * 2);
        out.push(0xFE);
        out.push(0xFF);
        for unit in s.encode_utf16() {
            out.extend_from_slice(&unit.to_be_bytes());
        }
        Object::String(out, StringFormat::Literal)
    }
}

/// Encode Unicode text into single-byte WinAnsi (cp1252) codes for Type1 standard fonts.
fn encode_winansi_text(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for ch in s.chars() {
        let b = match ch {
            '\u{0020}'..='\u{007E}' => ch as u8,
            '\u{00A0}'..='\u{00FF}' => ch as u8,
            '\u{20AC}' => 0x80,
            '\u{201A}' => 0x82,
            '\u{0192}' => 0x83,
            '\u{201E}' => 0x84,
            '\u{2026}' => 0x85,
            '\u{2020}' => 0x86,
            '\u{2021}' => 0x87,
            '\u{02C6}' => 0x88,
            '\u{2030}' => 0x89,
            '\u{0160}' => 0x8A,
            '\u{2039}' => 0x8B,
            '\u{0152}' => 0x8C,
            '\u{017D}' => 0x8E,
            '\u{2018}' => 0x91,
            '\u{2019}' => 0x92,
            '\u{201C}' => 0x93,
            '\u{201D}' => 0x94,
            '\u{2022}' => 0x95,
            '\u{2013}' => 0x96,
            '\u{2014}' => 0x97,
            '\u{02DC}' => 0x98,
            '\u{2122}' => 0x99,
            '\u{0161}' => 0x9A,
            '\u{203A}' => 0x9B,
            '\u{0153}' => 0x9C,
            '\u{017E}' => 0x9E,
            '\u{0178}' => 0x9F,
            '\r' | '\n' | '\t' => b' ',
            _ => b'?',
        };
        out.push(b);
    }
    out
}

fn estimate_helvetica_bold_width(bytes: &[u8], font_size: f32) -> f32 {
    let total_units: f32 = bytes
        .iter()
        .map(|&b| match b {
            b'i' | b'l' | b'I' | b'.' | b',' | b':' | b';' | b'!' | b'|' | b'\'' => 0.28,
            b'f' | b'j' | b'r' | b't' | b' ' | b'-' | b'/' | b'(' | b')' => 0.34,
            b'm' | b'w' | b'M' | b'W' | b'@' => 0.84,
            b'A'..=b'Z' => 0.68,
            b'0'..=b'9' => 0.56,
            _ => 0.54,
        })
        .sum();
    total_units * font_size
}

fn deref_obj<'a>(doc: &'a Document, mut obj: &'a Object) -> Option<&'a Object> {
    let mut depth = 0usize;
    while let Object::Reference(id) = obj {
        depth += 1;
        if depth > 64 {
            return None;
        }
        obj = doc.objects.get(id)?;
    }
    Some(obj)
}

fn obj_as_f32(doc: &Document, obj: &Object) -> Option<f32> {
    let resolved = deref_obj(doc, obj)?;
    resolved.as_float().ok()
}

fn obj_as_i32(doc: &Document, obj: &Object) -> Option<i32> {
    let resolved = deref_obj(doc, obj)?;
    i32::try_from(resolved.as_i64().ok()?).ok()
}

fn parse_box_array(doc: &Document, obj: &Object) -> Option<[f32; 4]> {
    let arr = deref_obj(doc, obj)?.as_array().ok()?;
    if arr.len() != 4 {
        return None;
    }
    let a = obj_as_f32(doc, &arr[0])?;
    let b = obj_as_f32(doc, &arr[1])?;
    let c = obj_as_f32(doc, &arr[2])?;
    let d = obj_as_f32(doc, &arr[3])?;
    if ![a, b, c, d, c - a, d - b].into_iter().all(f32::is_finite) {
        return None;
    }
    let x0 = a.min(c);
    let y0 = b.min(d);
    let x1 = a.max(c);
    let y1 = b.max(d);
    if (x1 - x0) <= 0.0 || (y1 - y0) <= 0.0 {
        return None;
    }
    Some([x0, y0, x1, y1])
}

fn normalize_rotation(deg: i32) -> i32 {
    let r = deg.rem_euclid(360);
    match r {
        90 | 180 | 270 => r,
        _ => 0,
    }
}

fn find_inherited_attr<'a>(
    doc: &'a Document,
    start_id: ObjectId,
    key: &[u8],
) -> Option<&'a Object> {
    let mut cur_id = start_id;
    let mut seen = HashSet::new();
    for _ in 0..128 {
        if !seen.insert(cur_id) {
            break;
        }
        let dict = doc.get_dictionary(cur_id).ok()?;
        if let Ok(val) = dict.get(key) {
            return Some(val);
        }
        cur_id = dict.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

fn get_page_geometry(doc: &Document, page_id: ObjectId) -> Option<PageGeometry> {
    let media_box = find_inherited_attr(doc, page_id, b"MediaBox")
        .and_then(|o| parse_box_array(doc, o))
        .unwrap_or([0.0, 0.0, 595.28, 841.89]);

    let crop_box = find_inherited_attr(doc, page_id, b"CropBox")
        .and_then(|o| parse_box_array(doc, o))
        .map(|cb| {
            // Intersect CropBox with MediaBox per PDF spec (ISO 32000-1 §14.11.2)
            let ix0 = cb[0].max(media_box[0]);
            let iy0 = cb[1].max(media_box[1]);
            let ix1 = cb[2].min(media_box[2]);
            let iy1 = cb[3].min(media_box[3]);
            if ix1 > ix0 && iy1 > iy0 {
                [ix0, iy0, ix1, iy1]
            } else {
                cb
            }
        })
        .unwrap_or(media_box);

    let rotate = find_inherited_attr(doc, page_id, b"Rotate")
        .and_then(|o| obj_as_i32(doc, o))
        .map(normalize_rotation)
        .unwrap_or(0);

    Some(PageGeometry {
        x0: crop_box[0],
        y0: crop_box[1],
        x1: crop_box[2],
        y1: crop_box[3],
        raw_w: (crop_box[2] - crop_box[0]).abs().max(1.0),
        raw_h: (crop_box[3] - crop_box[1]).abs().max(1.0),
        rotate,
    })
}

fn get_page_size(doc: &Document, page_id: ObjectId) -> Option<(f32, f32)> {
    get_page_geometry(doc, page_id).map(|g| g.visual_size())
}

/// Matrix transforming raw PDF page coordinates [x0..x1, y0..y1] (with /Rotate)
/// into normalized visual coordinates [0..vis_w, 0..vis_h].
fn pdf_to_visual_ctm(g: PageGeometry) -> [f32; 6] {
    match g.rotate {
        90 => [0.0, -1.0, 1.0, 0.0, -g.y0, g.x0 + g.raw_w],
        180 => [-1.0, 0.0, 0.0, -1.0, g.x0 + g.raw_w, g.y0 + g.raw_h],
        270 => [0.0, 1.0, -1.0, 0.0, g.y0 + g.raw_h, -g.x0],
        _ => [1.0, 0.0, 0.0, 1.0, -g.x0, -g.y0],
    }
}

/// Matrix transforming normalized visual coordinates [0..vis_w, 0..vis_h]
/// into raw PDF page coordinates [x0..x1, y0..y1] so upright overlays render upright
/// after the viewer applies /Rotate.
fn visual_to_pdf_ctm(g: PageGeometry) -> [f32; 6] {
    match g.rotate {
        90 => [0.0, 1.0, -1.0, 0.0, g.x1, g.y0],
        180 => [-1.0, 0.0, 0.0, -1.0, g.x1, g.y1],
        270 => [0.0, -1.0, 1.0, 0.0, g.x0, g.y1],
        _ => [1.0, 0.0, 0.0, 1.0, g.x0, g.y0],
    }
}

fn mul_ctm(m1: [f32; 6], m2: [f32; 6]) -> [f32; 6] {
    // Applies m1 first, then m2 (i.e. m_total = m1 * m2 in row-vector convention)
    [
        m1[0] * m2[0] + m1[1] * m2[2],
        m1[0] * m2[1] + m1[1] * m2[3],
        m1[2] * m2[0] + m1[3] * m2[2],
        m1[2] * m2[1] + m1[3] * m2[3],
        m1[4] * m2[0] + m1[5] * m2[2] + m2[4],
        m1[4] * m2[1] + m1[5] * m2[3] + m2[5],
    ]
}

fn ctm_to_ops(m: [f32; 6]) -> Operation {
    Operation::new(
        "cm",
        vec![
            m[0].into(),
            m[1].into(),
            m[2].into(),
            m[3].into(),
            m[4].into(),
            m[5].into(),
        ],
    )
}

fn resolve_resources_chain(doc: &Document, page_id: ObjectId) -> Dictionary {
    let mut chain: Vec<Dictionary> = Vec::new();
    let mut cur_id = page_id;
    let mut seen = HashSet::new();

    for _ in 0..128 {
        if !seen.insert(cur_id) {
            break;
        }
        let Ok(dict) = doc.get_dictionary(cur_id) else {
            break;
        };
        if let Ok(res_obj) = dict.get(b"Resources") {
            if let Some(Object::Dictionary(res_dict)) = deref_obj(doc, res_obj) {
                chain.push(res_dict.clone());
            }
        }
        let Ok(parent_id) = dict.get(b"Parent").and_then(Object::as_reference) else {
            break;
        };
        cur_id = parent_id;
    }

    let mut merged = Dictionary::new();
    // Apply from furthest ancestor down to page so nearer entries win without losing sibling entries
    for res_dict in chain.into_iter().rev() {
        for (key, val) in res_dict.iter() {
            let is_subdict_category = matches!(
                key.as_slice(),
                b"Font"
                    | b"XObject"
                    | b"ExtGState"
                    | b"ColorSpace"
                    | b"Pattern"
                    | b"Shading"
                    | b"Properties"
            );
            if is_subdict_category {
                if let Some(Object::Dictionary(src_sub)) = deref_obj(doc, val) {
                    let mut dst_sub = merged
                        .get(key)
                        .ok()
                        .and_then(|o| o.as_dict().ok())
                        .cloned()
                        .unwrap_or_default();
                    for (sub_k, sub_v) in src_sub.iter() {
                        dst_sub.set(sub_k.clone(), sub_v.clone());
                    }
                    merged.set(key.clone(), Object::Dictionary(dst_sub));
                    continue;
                }
            }
            merged.set(key.clone(), val.clone());
        }
    }
    merged
}

/// Materialize inherited `/MediaBox`, `/CropBox`, `/Rotate`, `/Resources` directly onto `page_id`
/// before reparenting the page in `transform_pages` or `merge_pdfs`.
fn materialize_page_inherited_attrs(doc: &mut Document, page_id: ObjectId) -> Result<()> {
    let mb = find_inherited_attr(doc, page_id, b"MediaBox").and_then(|o| parse_box_array(doc, o));
    let cb = find_inherited_attr(doc, page_id, b"CropBox").and_then(|o| parse_box_array(doc, o));
    let rot = find_inherited_attr(doc, page_id, b"Rotate")
        .and_then(|o| obj_as_i32(doc, o))
        .map(normalize_rotation);

    let has_direct_res = doc
        .get_dictionary(page_id)
        .map(|d| d.has(b"Resources"))
        .unwrap_or(false);
    let inherited_res = if has_direct_res {
        None
    } else {
        let r = resolve_resources_chain(doc, page_id);
        if r.is_empty() {
            None
        } else {
            Some(r)
        }
    };

    if let Ok(Object::Dictionary(page_dict)) = doc.get_object_mut(page_id) {
        if !page_dict.has(b"MediaBox") {
            if let Some([x0, y0, x1, y1]) = mb {
                page_dict.set("MediaBox", vec![x0.into(), y0.into(), x1.into(), y1.into()]);
            }
        }
        if !page_dict.has(b"CropBox") {
            if let Some([x0, y0, x1, y1]) = cb {
                page_dict.set("CropBox", vec![x0.into(), y0.into(), x1.into(), y1.into()]);
            }
        }
        if !page_dict.has(b"Rotate") {
            if let Some(r) = rot {
                if r != 0 {
                    page_dict.set("Rotate", r);
                }
            }
        }
        if let Some(res) = inherited_res {
            page_dict.set("Resources", Object::Dictionary(res));
        }
    }
    Ok(())
}

/// Ensure the page has its own `/Resources` indirect dictionary (preserving inherited resources
/// if `/Resources` was absent on the page) and safely merge entries into `category`
/// (e.g. `b"Font"`, `b"XObject"`, `b"ExtGState"`), preserving any indirect or inline existing keys.
fn merge_into_page_resources(
    doc: &mut Document,
    page_id: ObjectId,
    category: &[u8],
    entries: Vec<(Vec<u8>, Object)>,
) -> Result<()> {
    let res_id = get_or_create_page_resources(doc, page_id)?;

    // Resolve existing sub-dictionary (may be inline or an indirect Object::Reference)
    let existing_sub = {
        let res_dict = doc.get_dictionary(res_id)?;
        match res_dict.get(category) {
            Ok(obj) => deref_obj(doc, obj)
                .and_then(|o| o.as_dict().ok())
                .cloned()
                .unwrap_or_default(),
            Err(_) => Dictionary::new(),
        }
    };

    let mut updated_sub = existing_sub;
    for (k, v) in entries {
        updated_sub.set(k, v);
    }

    if let Ok(Object::Dictionary(res_dict)) = doc.get_object_mut(res_id) {
        res_dict.set(category.to_vec(), Object::Dictionary(updated_sub));
    }
    Ok(())
}

fn get_or_create_page_resources(doc: &mut Document, page_id: ObjectId) -> Result<ObjectId> {
    let page_res_obj = doc.get_dictionary(page_id)?.get(b"Resources").ok().cloned();

    match page_res_obj {
        Some(Object::Reference(id)) => Ok(id),
        Some(Object::Dictionary(inline_dict)) => {
            let res_id = doc.add_object(Object::Dictionary(inline_dict));
            if let Ok(Object::Dictionary(page_dict)) = doc.get_object_mut(page_id) {
                page_dict.set("Resources", res_id);
            }
            Ok(res_id)
        }
        _ => {
            // Preserve inherited /Resources from ancestor /Pages nodes instead of shadowing with empty
            let inherited = resolve_resources_chain(doc, page_id);
            let res_id = doc.add_object(Object::Dictionary(inherited));
            if let Ok(Object::Dictionary(page_dict)) = doc.get_object_mut(page_id) {
                page_dict.set("Resources", res_id);
            }
            Ok(res_id)
        }
    }
}

/// Append operations onto a page while isolating any pre-existing page content inside `q ... Q`
/// so unbalanced or non-identity CTMs inside the original page never corrupt appended overlays.
fn append_isolated_page_content(
    doc: &mut Document,
    page_id: ObjectId,
    ops: Vec<Operation>,
) -> Result<()> {
    if ops.is_empty() {
        return Ok(());
    }
    let existing_ids = doc.get_page_contents(page_id);
    let new_bytes = Content { operations: ops }.encode()?;

    if existing_ids.is_empty() {
        let stream_id = doc.add_object(Stream::new(dictionary! {}, new_bytes));
        if let Ok(Object::Dictionary(page_dict)) = doc.get_object_mut(page_id) {
            page_dict.set("Contents", stream_id);
        }
        return Ok(());
    }

    let q_id = doc.add_object(Stream::new(dictionary! {}, b"q\n".to_vec()));
    let mut after_bytes = b"\nQ\n".to_vec();
    after_bytes.extend_from_slice(&new_bytes);
    let after_id = doc.add_object(Stream::new(dictionary! {}, after_bytes));

    let mut list = Vec::with_capacity(existing_ids.len() + 2);
    list.push(Object::Reference(q_id));
    for id in existing_ids {
        list.push(Object::Reference(id));
    }
    list.push(Object::Reference(after_id));

    if let Ok(Object::Dictionary(page_dict)) = doc.get_object_mut(page_id) {
        page_dict.set("Contents", list);
    }
    Ok(())
}

/// Wrap existing page content with a leading graphics-state + CTM prefix (`q ... cm\n`)
/// and trailing `\nQ\n`.
fn wrap_page_content_with_prefix(
    doc: &mut Document,
    page_id: ObjectId,
    prefix_ops: Vec<Operation>,
) -> Result<()> {
    let existing_ids = doc.get_page_contents(page_id);
    let mut full_prefix = b"q\n".to_vec();
    full_prefix.extend_from_slice(
        &Content {
            operations: prefix_ops,
        }
        .encode()?,
    );
    let prefix_id = doc.add_object(Stream::new(dictionary! {}, full_prefix));
    let suffix_id = doc.add_object(Stream::new(dictionary! {}, b"\nQ\n".to_vec()));

    let mut list = Vec::with_capacity(existing_ids.len() + 2);
    list.push(Object::Reference(prefix_id));
    for id in existing_ids {
        list.push(Object::Reference(id));
    }
    list.push(Object::Reference(suffix_id));

    if let Ok(Object::Dictionary(page_dict)) = doc.get_object_mut(page_id) {
        page_dict.set("Contents", list);
    }
    Ok(())
}

fn read_info_string(doc: &Document, info_dict: &Dictionary, key: &[u8]) -> String {
    let Ok(obj) = info_dict.get(key) else {
        return String::new();
    };
    let resolved = deref_obj(doc, obj).unwrap_or(obj);
    match resolved {
        Object::String(bytes, _) => decode_pdf_text(bytes),
        _ => String::new(),
    }
}

#[path = "bookmarks.rs"]
mod bookmarks;
use bookmarks::extract_bookmarks_from_doc;

// ---------------------------------------------------------------------------
// Public PDF inspection & manipulation functions
// ---------------------------------------------------------------------------

pub fn inspect_pdf(path: &Path) -> Result<PdfInfo> {
    let file_size_bytes = fs::metadata(path)
        .with_context(|| format!("Cannot read file metadata for {}", path.display()))?
        .len();
    let doc =
        Document::load(path).with_context(|| format!("Failed to load PDF {}", path.display()))?;

    let is_encrypted = doc.is_encrypted() || doc.was_encrypted();

    let mut metadata = PdfMetadata::default();
    if let Ok(info_obj) = doc.trailer.get(b"Info") {
        if let Some(Object::Dictionary(dict)) = deref_obj(&doc, info_obj) {
            metadata.title = read_info_string(&doc, dict, b"Title");
            metadata.author = read_info_string(&doc, dict, b"Author");
            metadata.subject = read_info_string(&doc, dict, b"Subject");
            metadata.keywords = read_info_string(&doc, dict, b"Keywords");
            metadata.creator = read_info_string(&doc, dict, b"Creator");
            metadata.producer = read_info_string(&doc, dict, b"Producer");
        }
    }

    // Walk actual pages without allocating a page map or trusting /Count.
    let mut page_sizes_pt = Vec::new();
    for pid in doc.page_iter() {
        page_sizes_pt.push(get_page_size(&doc, pid).unwrap_or((595.28, 841.89)));
    }
    let bookmarks = extract_bookmarks_from_doc(&doc);

    Ok(PdfInfo {
        page_count: page_sizes_pt.len(),
        version: doc.version.clone(),
        file_size_bytes,
        is_encrypted,
        metadata,
        page_sizes_pt,
        bookmarks,
    })
}

/// Collect all ObjectIds referenced as `/SMask` or `/Mask` on any Image XObject stream.
fn collect_mask_object_ids(doc: &Document) -> HashSet<ObjectId> {
    let mut mask_ids = HashSet::new();
    for obj in doc.objects.values() {
        let Ok(stream) = obj.as_stream() else {
            continue;
        };
        if stream
            .dict
            .get(b"Subtype")
            .ok()
            .and_then(|o| o.as_name().ok())
            != Some(b"Image")
        {
            continue;
        }
        if let Ok(Object::Reference(id)) = stream.dict.get(b"SMask") {
            mask_ids.insert(*id);
        }
        if let Ok(Object::Reference(id)) = stream.dict.get(b"Mask") {
            mask_ids.insert(*id);
        }
    }
    mask_ids
}

fn color_space_channels(doc: &Document, cs_obj: &Object) -> Option<usize> {
    let resolved = deref_obj(doc, cs_obj)?;
    match resolved {
        Object::Name(name) => match name.as_slice() {
            b"DeviceGray" | b"G" | b"CalGray" => Some(1),
            b"DeviceRGB" | b"RGB" | b"CalRGB" => Some(3),
            b"DeviceCMYK" | b"CMYK" => Some(4),
            _ => None,
        },
        Object::Array(arr) => {
            let first = arr
                .first()
                .and_then(|o| deref_obj(doc, o))
                .and_then(|o| o.as_name().ok())?;
            match first {
                b"DeviceGray" | b"CalGray" => Some(1),
                b"DeviceRGB" | b"CalRGB" => Some(3),
                b"DeviceCMYK" => Some(4),
                b"ICCBased" => {
                    let profile = arr
                        .get(1)
                        .and_then(|o| deref_obj(doc, o))
                        .and_then(|o| o.as_stream().ok())?;
                    let n = profile
                        .dict
                        .get(b"N")
                        .ok()
                        .and_then(|o| obj_as_i32(doc, o))?;
                    match n {
                        1 => Some(1),
                        3 => Some(3),
                        4 => Some(4),
                        _ => None,
                    }
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// Replace PDF bookmarks (/Outlines) with a flat list of (Title, 1-based Page) entries.
#[allow(dead_code)]
pub fn edit_bookmarks(input: &Path, output: &Path, bookmarks: &[(String, u32)]) -> Result<usize> {
    edit_bookmarks_cancellable(input, output, bookmarks, None)
}

pub fn edit_bookmarks_cancellable(
    input: &Path,
    output: &Path,
    bookmarks: &[(String, u32)],
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    check_cancel(cancel)?;
    let mut doc = load_editable_pdf(input)?;
    let pages = doc.get_pages();
    let total_pages = pages.len();

    let mut valid_items = Vec::new();
    for (title, page_num) in bookmarks {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            continue;
        }
        let &page_id = pages.get(page_num).ok_or_else(|| {
            anyhow!(
                "Bookmark '{}' references page {} (PDF has {} pages).",
                trimmed,
                page_num,
                total_pages
            )
        })?;
        valid_items.push((trimmed.to_string(), page_id));
    }

    let _ = doc.delete_outlines();
    let catalog_id = doc.trailer.get(b"Root")?.as_reference()?;
    if valid_items.is_empty() {
        if let Ok(Object::Dictionary(cat)) = doc.get_object_mut(catalog_id) {
            cat.remove(b"Outlines");
        }
        doc.prune_objects();
        doc.compress();
        save_doc_atomic(&mut doc, output, cancel)?;
        return Ok(0);
    }

    let outlines_id = doc.new_object_id();
    let item_ids: Vec<ObjectId> = (0..valid_items.len())
        .map(|_| doc.new_object_id())
        .collect();

    for (i, (title, page_id)) in valid_items.iter().enumerate() {
        let mut dict = dictionary! {
            "Title" => encode_pdf_text(title.as_str()),
            "Parent" => outlines_id,
            "Dest" => vec![Object::Reference(*page_id), Object::Name(b"Fit".to_vec())],
        };
        if i > 0 {
            dict.set("Prev", item_ids[i - 1]);
        }
        if i + 1 < item_ids.len() {
            dict.set("Next", item_ids[i + 1]);
        }
        doc.objects.insert(item_ids[i], Object::Dictionary(dict));
    }

    if let (Some(&first_id), Some(&last_id)) = (item_ids.first(), item_ids.last()) {
        doc.objects.insert(
            outlines_id,
            Object::Dictionary(dictionary! {
                "Type" => "Outlines",
                "First" => first_id,
                "Last" => last_id,
                "Count" => item_ids.len() as i64,
            }),
        );
    }

    if let Ok(Object::Dictionary(cat)) = doc.get_object_mut(catalog_id) {
        cat.set("Outlines", outlines_id);
    }
    doc.prune_objects();
    doc.compress();
    save_doc_atomic(&mut doc, output, cancel)?;
    Ok(valid_items.len())
}

/// Compare two PDFs and summarize differences.
pub fn compare_pdfs(path_a: &Path, path_b: &Path) -> Result<PdfCompareReport> {
    let info_a = inspect_pdf(path_a)?;
    let info_b = inspect_pdf(path_b)?;
    let doc_a = Document::load(path_a)?;
    let doc_b = Document::load(path_b)?;

    let mut differences = Vec::new();
    if info_a.version != info_b.version {
        differences.push(format!(
            "PDF version differs: {} vs {}",
            info_a.version, info_b.version
        ));
    }
    if info_a.is_encrypted != info_b.is_encrypted {
        differences.push(format!(
            "Encryption status differs: {} vs {}",
            if info_a.is_encrypted {
                "Encrypted"
            } else {
                "Unencrypted"
            },
            if info_b.is_encrypted {
                "Encrypted"
            } else {
                "Unencrypted"
            }
        ));
    }
    if info_a.page_count != info_b.page_count {
        differences.push(format!(
            "Page count differs: {} vs {}",
            info_a.page_count, info_b.page_count
        ));
    }
    if info_a.metadata.title != info_b.metadata.title {
        differences.push(format!(
            "Title differs: '{}' vs '{}'",
            info_a.metadata.title, info_b.metadata.title
        ));
    }
    if info_a.metadata.author != info_b.metadata.author {
        differences.push(format!(
            "Author differs: '{}' vs '{}'",
            info_a.metadata.author, info_b.metadata.author
        ));
    }
    if info_a.metadata.subject != info_b.metadata.subject {
        differences.push(format!(
            "Subject differs: '{}' vs '{}'",
            info_a.metadata.subject, info_b.metadata.subject
        ));
    }
    if info_a.metadata.keywords != info_b.metadata.keywords {
        differences.push(format!(
            "Keywords differ: '{}' vs '{}'",
            info_a.metadata.keywords, info_b.metadata.keywords
        ));
    }

    let pages_a = doc_a.get_pages();
    let pages_b = doc_b.get_pages();
    let ordered_a: Vec<(u32, ObjectId)> = pages_a.into_iter().collect();
    let ordered_b: Vec<(u32, ObjectId)> = pages_b.into_iter().collect();
    let common = ordered_a.len().min(ordered_b.len());

    for idx in 0..common {
        let (p_num, pid_a) = ordered_a[idx];
        let (_, pid_b) = ordered_b[idx];
        let ga = get_page_geometry(&doc_a, pid_a);
        let gb = get_page_geometry(&doc_b, pid_b);
        if let (Some(a), Some(b)) = (ga, gb) {
            let (wa, ha) = a.visual_size();
            let (wb, hb) = b.visual_size();
            if (wa - wb).abs() > 0.5 || (ha - hb).abs() > 0.5 || a.rotate != b.rotate {
                differences.push(format!(
                    "Page {} dimensions/rotation differ: {:.1}x{:.1} ({}°) vs {:.1}x{:.1} ({}°)",
                    p_num, wa, ha, a.rotate, wb, hb, b.rotate
                ));
            }
        }
        let ca = doc_a.get_page_content_with_limit(pid_a, lopdf::DEFAULT_MAX_DECOMPRESSED_SIZE)?;
        let cb = doc_b.get_page_content_with_limit(pid_b, lopdf::DEFAULT_MAX_DECOMPRESSED_SIZE)?;
        if ca != cb {
            differences.push(format!(
                "Page {} content stream differs ({} B vs {} B)",
                p_num,
                ca.len(),
                cb.len()
            ));
        }
    }

    if differences.is_empty() {
        differences.push("No structural or page-content differences detected.".to_string());
    }

    Ok(PdfCompareReport {
        pages_a: info_a.page_count,
        pages_b: info_b.page_count,
        size_a: info_a.file_size_bytes,
        size_b: info_b.file_size_bytes,
        version_a: info_a.version,
        version_b: info_b.version,
        differences,
    })
}

#[cfg(not(target_os = "android"))]
#[path = "redaction.rs"]
mod redaction;
#[cfg(not(target_os = "android"))]
pub use redaction::{redact_pdf_cancellable, RedactionRect};

// --- Item 16: Parallel Batch Processing ---

#[derive(Debug, Clone)]
pub enum BatchStatus {
    Pending,
    Running,
    Done(String),
    Failed(String),
}

#[allow(dead_code)]
pub fn run_batch_parallel<W, F>(files: &[PathBuf], worker: W, on_update: F)
where
    W: Fn(&Path) -> Result<String> + Send + Sync,
    F: Fn(usize, BatchStatus) + Send + Sync,
{
    run_batch_parallel_cancellable(files, Arc::new(AtomicBool::new(false)), worker, on_update);
}

/// Parallel batch runner that honors an `AtomicBool` cancellation flag.
/// Files not yet started when `cancel` is set are skipped and reported as failed("Cancelled").
pub fn run_batch_parallel_cancellable<W, F>(
    files: &[PathBuf],
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    worker: W,
    on_update: F,
) where
    W: Fn(&Path) -> Result<String> + Send + Sync,
    F: Fn(usize, BatchStatus) + Send + Sync,
{
    use rayon::prelude::*;
    use std::sync::atomic::Ordering;
    files.par_iter().enumerate().for_each(|(idx, path)| {
        if cancel.load(Ordering::Relaxed) {
            on_update(idx, BatchStatus::Failed("Cancelled".to_string()));
            return;
        }
        on_update(idx, BatchStatus::Running);
        // A panic ends this file's job only. Never retry a partially executed job.
        let status = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| worker(path))) {
            Ok(Ok(msg)) => BatchStatus::Done(msg),
            Ok(Err(err)) => BatchStatus::Failed(err.to_string()),
            Err(_) => BatchStatus::Failed("Processing stopped unexpectedly.".into()),
        };
        // A late cancellation cannot undo an already committed output.
        on_update(idx, status);
    });
}

#[cfg(test)]
#[path = "pdf_engine/tests.rs"]
mod tests;

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
#[path = "pdf_engine/editor.rs"]
pub(crate) mod editor;
