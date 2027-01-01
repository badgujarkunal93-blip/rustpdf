use super::{PreviewBundle, RenderedPage};
use anyhow::{ensure, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct PdfSession {
    path: PathBuf,
    sizes: Vec<(f32, f32)>,
}

impl PdfSession {
    pub(crate) fn from_sizes(path: PathBuf, sizes: Vec<(f32, f32)>) -> Self {
        Self { path, sizes }
    }

    pub fn open(path: &Path) -> Result<Self> {
        let info = crate::pdf_engine::inspect_pdf(path)?;
        ensure!(
            !info.is_encrypted,
            "Document is password-protected; unlock it to preview."
        );
        Ok(Self {
            path: path.to_owned(),
            sizes: info.page_sizes_pt,
        })
    }

    pub fn page_sizes(&self) -> Result<Vec<(f32, f32)>> {
        Ok(self.sizes.clone())
    }

    pub fn render_page(&self, index: usize, width: u32) -> Result<RenderedPage> {
        ensure!(index < self.sizes.len(), "Page index out of range");
        render_single_pdf_page(&self.path, index, width)
    }
}

pub fn render_pdf_preview(path: &Path, width: u32, max_pages: usize) -> Result<PreviewBundle> {
    let session = PdfSession::open(path)?;
    let total_pages = session.sizes.len();
    let pages = (0..total_pages.min(max_pages))
        .map(|i| session.render_page(i, width))
        .collect::<Result<_>>()?;
    Ok(PreviewBundle { pages, total_pages })
}

pub fn render_single_pdf_page(path: &Path, index: usize, width: u32) -> Result<RenderedPage> {
    render(
        path,
        index,
        &[
            "-scale-to-x",
            &width.clamp(1, 4096).to_string(),
            "-scale-to-y",
            "-1",
        ],
    )
}

pub fn render_at_dpi(path: &Path, index: usize, dpi: u32) -> Result<RenderedPage> {
    render(path, index, &["-r", &dpi.to_string()])
}

fn render(path: &Path, index: usize, scale: &[&str]) -> Result<RenderedPage> {
    let page = index
        .checked_add(1)
        .context("Invalid page index")?
        .to_string();
    // Absolute paths cannot be parsed as switches. Omit the output prefix so
    // Poppler streams one PNG to stdout, without creating intermediate files.
    let path = path
        .canonicalize()
        .context("Cannot open PDF for rendering")?;
    let output = Command::new("pdftoppm")
        .args(["-f", &page, "-l", &page, "-singlefile", "-png", "-cropbox"])
        .args(scale)
        // Request one pixel beyond each limit to detect oversized pages
        // without silently exporting a clipped image.
        .args(["-W", "8193", "-H", "8193"])
        .arg(path)
        .output()
        .context("Cannot start pdftoppm. Install poppler-utils for PDF rendering.")?;
    ensure!(
        output.status.success(),
        "Cannot render page {page}: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    let image = image::load_from_memory_with_format(&output.stdout, image::ImageFormat::Png)
        .context("Invalid PNG from pdftoppm")?
        .into_rgba8();
    ensure!(
        image.width() <= 8192 && image.height() <= 8192,
        "Rendered page exceeds 8192 pixels per side. Reduce the resolution."
    );
    Ok(RenderedPage {
        width: image.width() as usize,
        height: image.height() as usize,
        rgba: image.into_raw(),
    })
}
