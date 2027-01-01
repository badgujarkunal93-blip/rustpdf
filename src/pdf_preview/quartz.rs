use super::{PreviewBundle, RenderedPage};
use anyhow::{ensure, Result};
use std::{ffi::c_void, os::unix::ffi::OsStrExt, path::Path};

type Document = *mut c_void;

extern "C" {
    fn rustpdf_open(path: *const u8, length: isize) -> Document;
    fn rustpdf_open_data(bytes: *const u8, length: isize) -> Document;
    fn CGPDFDocumentRelease(doc: Document);
    fn CGPDFDocumentIsUnlocked(doc: Document) -> bool;
    fn CGPDFDocumentGetNumberOfPages(doc: Document) -> usize;
    fn rustpdf_size(doc: Document, number: usize, w: *mut f64, h: *mut f64) -> i32;
    fn rustpdf_draw(doc: Document, number: usize, w: usize, h: usize, pixels: *mut u8) -> i32;
}

// Keep the document on its opening worker thread. Quartz page references are borrowed.
pub struct PdfSession {
    doc: Document,
    count: usize,
}

impl Drop for PdfSession {
    fn drop(&mut self) {
        // SAFETY: open transfers one retained reference to this session.
        unsafe { CGPDFDocumentRelease(self.doc) };
    }
}

impl PdfSession {
    pub fn open(path: &Path) -> Result<Self> {
        let path = path.canonicalize()?;
        let bytes = path.as_os_str().as_bytes();
        // SAFETY: CFURL copies the path bytes within the call.
        let doc = unsafe { rustpdf_open(bytes.as_ptr(), bytes.len() as isize) };
        Self::from_owned_document(doc)
    }

    fn from_owned_document(doc: Document) -> Result<Self> {
        ensure!(!doc.is_null(), "Cannot open PDF in Core Graphics");
        let mut session = Self { doc, count: 0 };
        // SAFETY: session owns a non-null document until Drop.
        unsafe {
            ensure!(
                CGPDFDocumentIsUnlocked(doc),
                "Document is password-protected; unlock it to preview."
            );
            session.count = CGPDFDocumentGetNumberOfPages(doc);
        }
        Ok(session)
    }

    fn size(&self, index: usize) -> Result<(f64, f64)> {
        ensure!(index < self.count, "Page index out of range");
        let (mut w, mut h) = (0., 0.);
        // SAFETY: valid one-based page number and two writable doubles.
        let ok = unsafe { rustpdf_size(self.doc, index + 1, &mut w, &mut h) };
        ensure!(
            ok != 0 && w.is_finite() && h.is_finite() && w > 0. && h > 0.,
            "Invalid PDF page size"
        );
        Ok((w, h))
    }

    pub fn page_sizes(&self) -> Result<Vec<(f32, f32)>> {
        (0..self.count)
            .map(|i| self.size(i).map(|(w, h)| (w as f32, h as f32)))
            .collect()
    }

    pub fn render_page(&self, index: usize, width: u32) -> Result<RenderedPage> {
        let (w, h) = self.size(index)?;
        let width = width.clamp(1, 4096) as f64;
        self.draw(index, width, width * h / w)
    }

    fn draw(&self, index: usize, w: f64, h: f64) -> Result<RenderedPage> {
        ensure!(
            index < self.count && w <= 8192. && h <= 8192.,
            "Rendered page exceeds 8192 pixels per side. Reduce the resolution."
        );
        let width = w.round().max(1.) as usize;
        let height = h.round().max(1.) as usize;
        let mut rgba = vec![255; width * height * 4];
        // SAFETY: dimensions are bounded, and the bitmap context releases the buffer before returning.
        let ok = unsafe { rustpdf_draw(self.doc, index + 1, width, height, rgba.as_mut_ptr()) };
        ensure!(ok != 0, "Core Graphics could not render page {}", index + 1);
        Ok(RenderedPage {
            width,
            height,
            rgba,
        })
    }
}

pub(crate) fn render_edited_page(bytes: &[u8], width: u32) -> Result<RenderedPage> {
    // SAFETY: CFDataCreate copies the complete single-page PDF during this call.
    let doc = unsafe { rustpdf_open_data(bytes.as_ptr(), bytes.len().try_into()?) };
    PdfSession::from_owned_document(doc)?.render_page(0, width)
}

pub fn render_at_dpi(path: &Path, index: usize, dpi: u32) -> Result<RenderedPage> {
    let session = PdfSession::open(path)?;
    let (w, h) = session.size(index)?;
    let scale = dpi as f64 / 72.;
    session.draw(index, w * scale, h * scale)
}

pub fn render_pdf_preview(path: &Path, width: u32, max_pages: usize) -> Result<PreviewBundle> {
    let session = PdfSession::open(path)?;
    let total_pages = session.count;
    let pages = (0..total_pages.min(max_pages))
        .map(|i| session.render_page(i, width))
        .collect::<Result<_>>()?;
    Ok(PreviewBundle { pages, total_pages })
}

pub fn render_single_pdf_page(path: &Path, index: usize, width: u32) -> Result<RenderedPage> {
    PdfSession::open(path)?.render_page(index, width)
}
