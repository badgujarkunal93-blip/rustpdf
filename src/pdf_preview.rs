#[cfg(windows)]
use anyhow::Context;
use anyhow::Result;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct RenderedPage {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct PreviewBundle {
    pub pages: Vec<RenderedPage>,
    pub total_pages: usize,
}

#[cfg(windows)]
struct WinRtApartmentGuard {
    should_uninit: bool,
    _not_send: std::marker::PhantomData<*const ()>,
}

#[cfg(windows)]
impl WinRtApartmentGuard {
    fn acquire() -> Result<Self> {
        use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
        use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

        // SAFETY: Initializes the WinRT apartment on the calling thread; balanced by
        // `RoUninitialize` in `Drop` only when `RoInitialize` succeeded (`S_OK` / `S_FALSE`).
        let res = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        match res {
            Ok(()) => Ok(Self {
                should_uninit: true,
                _not_send: std::marker::PhantomData,
            }),
            Err(err) if err.code() == RPC_E_CHANGED_MODE => Ok(Self {
                should_uninit: false,
                _not_send: std::marker::PhantomData,
            }),
            Err(err) => Err(anyhow::anyhow!(
                "Failed to initialize WinRT apartment: {err}"
            )),
        }
    }
}

#[cfg(windows)]
impl Drop for WinRtApartmentGuard {
    fn drop(&mut self) {
        // Flush cached WinRT/COM activation DLLs (such as `Windows.Data.Pdf.dll`) while the
        // apartment and driver threads are still alive, avoiding GPU driver teardown crashes
        // inside `LdrShutdownProcess` on process exit.
        // SAFETY: Releases unused COM/WinRT activation DLLs on the calling apartment thread
        // before process exit; passing (0, 0) flushes immediately without reserved args.
        unsafe {
            windows::Win32::System::Com::CoFreeUnusedLibrariesEx(0, 0);
        }
        if self.should_uninit {
            // SAFETY: Matches a successful `RoInitialize` call on the same thread.
            unsafe {
                windows::Win32::System::WinRT::RoUninitialize();
            }
        }
    }
}

#[cfg(windows)]
fn is_password_protected_error(err: &windows::core::Error, path: &Path) -> bool {
    use windows::Win32::Foundation::{E_ACCESSDENIED, STG_E_ACCESSDENIED};
    const ERROR_INVALID_PASSWORD_HR: windows::core::HRESULT =
        windows::core::HRESULT(0x80070056_u32 as i32);

    let code = err.code();
    if code == E_ACCESSDENIED || code == STG_E_ACCESSDENIED || code == ERROR_INVALID_PASSWORD_HR {
        return true;
    }

    let msg = err.message().to_ascii_lowercase();
    if msg.contains("password")
        || msg.contains("encrypted")
        || msg.contains("access is denied")
        || msg.contains("0x80070005")
    {
        return true;
    }

    lopdf::Document::load(path)
        .map(|doc| doc.is_encrypted())
        .unwrap_or(false)
}

/// Render up to `max_pages` of a PDF file to RGBA images using Windows' built-in
/// `Windows.Data.Pdf.PdfDocument` renderer (zero external DLLs, 100% offline),
/// returning both the rendered pages and the document's actual `total_pages`.
#[cfg(windows)]
pub fn render_pdf_preview(
    path: &Path,
    target_width_px: u32,
    max_pages: usize,
) -> Result<PreviewBundle> {
    use windows::core::HSTRING;
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};

    let _winrt_guard = WinRtApartmentGuard::acquire()?;

    let abs_path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    // Windows StorageFile dislikes extended-length \\?\ prefixes
    let path_str = abs_path.to_string_lossy();
    let clean_path = path_str.strip_prefix(r"\\?\").unwrap_or(&path_str);

    let hpath = HSTRING::from(clean_path);
    let file = StorageFile::GetFileFromPathAsync(&hpath)
        .context("Failed to open PDF via Windows StorageFile")?
        .get()
        .context("StorageFile async open failed")?;

    let load_op = PdfDocument::LoadFromFileAsync(&file).map_err(|err| {
        if is_password_protected_error(&err, path) {
            anyhow::anyhow!("Document is password-protected; unlock it to preview.")
        } else {
            anyhow::Error::new(err).context("Failed to load PDF document for preview")
        }
    })?;
    let pdf_doc = load_op.get().map_err(|err| {
        if is_password_protected_error(&err, path) {
            anyhow::anyhow!("Document is password-protected; unlock it to preview.")
        } else {
            anyhow::Error::new(err).context("PdfDocument async load failed")
        }
    })?;

    let total_pages = pdf_doc
        .PageCount()
        .context("Failed to read PDF page count")? as usize;
    let limit = total_pages.min(max_pages);
    if limit == 0 {
        return Ok(PreviewBundle {
            pages: Vec::new(),
            total_pages,
        });
    }
    if target_width_px == 0 {
        anyhow::bail!("Preview target width must be greater than zero");
    }

    let mut out = Vec::with_capacity(limit);

    for i in 0..limit {
        let page_idx = u32::try_from(i)
            .with_context(|| format!("Page index {} exceeds supported range", i + 1))?;
        let page = pdf_doc
            .GetPage(page_idx)
            .with_context(|| format!("Failed to get page {}", i + 1))?;

        if let Ok(sz) = page.Size() {
            if sz.Width <= 0.0 || sz.Height <= 0.0 {
                continue;
            }
        }

        let stream = InMemoryRandomAccessStream::new().context("Failed to create memory stream")?;

        let options = PdfPageRenderOptions::new().context("Failed to create render options")?;
        options
            .SetDestinationWidth(target_width_px)
            .context("Failed to set destination width")?;

        page.RenderWithOptionsToStreamAsync(&stream, &options)
            .context("Failed to start PDF page render")?
            .get()
            .context("PDF page render failed")?;

        let size = stream.Size().unwrap_or(0);
        if size == 0 {
            continue;
        }
        let size_u32 = u32::try_from(size)
            .with_context(|| format!("Rendered page {} exceeds 4 GiB stream limit", i + 1))?;
        let size_usize = usize::try_from(size)
            .with_context(|| format!("Rendered page {} exceeds addressable memory", i + 1))?;

        stream.Seek(0).context("Failed to rewind memory stream")?;

        let input_stream = stream
            .GetInputStreamAt(0)
            .context("Failed to get input stream")?;
        let reader =
            DataReader::CreateDataReader(&input_stream).context("Failed to create DataReader")?;
        let loaded = reader
            .LoadAsync(size_u32)
            .context("Failed to load stream bytes")?
            .get()
            .context("DataReader async load failed")?;
        let read_len = usize::try_from(loaded)
            .unwrap_or(size_usize)
            .min(size_usize);
        if read_len == 0 {
            continue;
        }

        let mut buf = vec![0u8; read_len];
        reader
            .ReadBytes(&mut buf)
            .context("Failed to read PNG bytes")?;

        let _ = reader.Close();
        let _ = input_stream.Close();
        let _ = stream.Close();
        let _ = page.Close();

        if let Ok(dyn_img) = image::load_from_memory(&buf) {
            let rgba = dyn_img.to_rgba8();
            let (w, h) = rgba.dimensions();
            let width = w as usize;
            let height = h as usize;
            let raw = rgba.into_raw();
            let expected_len = width.checked_mul(height).and_then(|px| px.checked_mul(4));
            if width == 0 || height == 0 || expected_len != Some(raw.len()) {
                continue;
            }
            out.push(RenderedPage {
                width,
                height,
                rgba: raw,
            });
        }
    }

    Ok(PreviewBundle {
        pages: out,
        total_pages,
    })
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn render_pdf_preview(
    _path: &Path,
    _target_width_px: u32,
    _max_pages: usize,
) -> Result<PreviewBundle> {
    Ok(PreviewBundle {
        pages: Vec::new(),
        total_pages: 0,
    })
}

/// Render up to `max_pages` of a PDF file to RGBA images.
pub fn render_pdf_pages(
    path: &Path,
    target_width_px: u32,
    max_pages: usize,
) -> Result<Vec<RenderedPage>> {
    render_pdf_preview(path, target_width_px, max_pages).map(|b| b.pages)
}

/// Render a single 0-based page at `target_width_px` for DPI-aware lazy loading.
#[cfg(windows)]
pub fn render_single_pdf_page(
    path: &Path,
    page_index: usize,
    target_width_px: u32,
) -> Result<RenderedPage> {
    use windows::core::HSTRING;
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};

    if target_width_px == 0 {
        anyhow::bail!("Preview target width must be greater than zero");
    }
    let _winrt_guard = WinRtApartmentGuard::acquire()?;

    let abs_path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let path_str = abs_path.to_string_lossy();
    let clean_path = path_str.strip_prefix(r"\\?\").unwrap_or(&path_str);

    let hpath = HSTRING::from(clean_path);
    let file = StorageFile::GetFileFromPathAsync(&hpath)
        .context("Failed to open PDF via Windows StorageFile")?
        .get()
        .context("StorageFile async open failed")?;

    let load_op = PdfDocument::LoadFromFileAsync(&file).map_err(|err| {
        if is_password_protected_error(&err, path) {
            anyhow::anyhow!("Document is password-protected; unlock it to preview.")
        } else {
            anyhow::Error::new(err).context("Failed to load PDF document for preview")
        }
    })?;
    let pdf_doc = load_op.get().map_err(|err| {
        if is_password_protected_error(&err, path) {
            anyhow::anyhow!("Document is password-protected; unlock it to preview.")
        } else {
            anyhow::Error::new(err).context("PdfDocument async load failed")
        }
    })?;

    let idx_u32 = u32::try_from(page_index).context("Page index exceeds supported range")?;
    let page = pdf_doc
        .GetPage(idx_u32)
        .with_context(|| format!("Failed to get page {}", page_index + 1))?;

    let stream = InMemoryRandomAccessStream::new().context("Failed to create memory stream")?;
    let options = PdfPageRenderOptions::new().context("Failed to create render options")?;
    options
        .SetDestinationWidth(target_width_px)
        .context("Failed to set destination width")?;

    page.RenderWithOptionsToStreamAsync(&stream, &options)
        .context("Failed to start PDF page render")?
        .get()
        .context("PDF page render failed")?;

    let size = stream.Size().unwrap_or(0);
    if size == 0 {
        anyhow::bail!(
            "Rendered page {} produced empty image stream",
            page_index + 1
        );
    }
    let size_u32 = u32::try_from(size).context("Rendered page exceeds 4 GiB stream limit")?;
    let size_usize = usize::try_from(size).context("Rendered page exceeds addressable memory")?;
    stream.Seek(0).ok();

    let input_stream = stream
        .GetInputStreamAt(0)
        .context("Failed to get input stream")?;
    let reader =
        DataReader::CreateDataReader(&input_stream).context("Failed to create DataReader")?;
    reader
        .LoadAsync(size_u32)
        .context("Failed to load stream bytes")?
        .get()
        .context("DataReader async load failed")?;

    let mut buf = vec![0u8; size_usize];
    reader
        .ReadBytes(&mut buf)
        .context("Failed to read PNG bytes")?;

    let dyn_img = image::load_from_memory(&buf)
        .with_context(|| format!("Failed to decode rendered page {}", page_index + 1))?;
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok(RenderedPage {
        width: w as usize,
        height: h as usize,
        rgba: rgba.into_raw(),
    })
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn render_single_pdf_page(
    _path: &Path,
    _page_index: usize,
    _target_width_px: u32,
) -> Result<RenderedPage> {
    anyhow::bail!("Native PDF page preview is only available on Windows.")
}

#[cfg(windows)]
pub struct PdfSession {
    doc: windows::Data::Pdf::PdfDocument,
    _winrt_guard: WinRtApartmentGuard,
}

#[cfg(windows)]
impl PdfSession {
    pub fn open(path: &Path) -> Result<Self> {
        use windows::core::HSTRING;
        use windows::Data::Pdf::PdfDocument;
        use windows::Storage::StorageFile;

        let _winrt_guard = WinRtApartmentGuard::acquire()?;

        let abs_path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let path_str = abs_path.to_string_lossy();
        let clean_path = path_str.strip_prefix(r"\\?\").unwrap_or(&path_str);

        let hpath = HSTRING::from(clean_path);
        let file = StorageFile::GetFileFromPathAsync(&hpath)
            .context("Failed to open PDF via Windows StorageFile")?
            .get()
            .context("StorageFile async open failed")?;

        let load_op = PdfDocument::LoadFromFileAsync(&file).map_err(|err| {
            if is_password_protected_error(&err, path) {
                anyhow::anyhow!("Document is password-protected; unlock it before viewing.")
            } else {
                anyhow::Error::new(err).context("Failed to load PDF document")
            }
        })?;
        let doc = load_op.get().map_err(|err| {
            if is_password_protected_error(&err, path) {
                anyhow::anyhow!("Document is password-protected; unlock it before viewing.")
            } else {
                anyhow::Error::new(err).context("PdfDocument async load failed")
            }
        })?;
        Ok(Self { doc, _winrt_guard })
    }

    /// Returns each page's display size in DIPs, matching the orientation the
    /// Windows.Data.Pdf renderer will produce.
    pub fn page_sizes(&self) -> Result<Vec<(f32, f32)>> {
        self.size_range(0..self.page_count()?)
    }
    pub(crate) fn page_count(&self) -> Result<usize> {
        Ok(self
            .doc
            .PageCount()
            .context("Failed to read PDF page count")? as usize)
    }
    pub(crate) fn size_range(&self, range: std::ops::Range<usize>) -> Result<Vec<(f32, f32)>> {
        let mut sizes = Vec::with_capacity(range.len());
        for i in range {
            let idx = u32::try_from(i).context("Page index exceeds supported range")?;
            let page = self
                .doc
                .GetPage(idx)
                .with_context(|| format!("Failed to get page {}", i + 1))?;
            let sz = page
                .Size()
                .with_context(|| format!("Failed to read size of page {}", i + 1))?;
            let (w, h) = if sz.Width > 0.0 && sz.Height > 0.0 {
                (sz.Width, sz.Height)
            } else {
                (612.0, 792.0)
            };
            sizes.push((w, h));
            let _ = page.Close();
        }
        Ok(sizes)
    }

    pub fn render_page(&self, page_index: usize, target_width_px: u32) -> Result<RenderedPage> {
        use windows::Data::Pdf::PdfPageRenderOptions;
        use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};

        if target_width_px == 0 {
            anyhow::bail!("Preview target width must be greater than zero");
        }
        let idx_u32 = u32::try_from(page_index).context("Page index exceeds supported range")?;
        let page = self
            .doc
            .GetPage(idx_u32)
            .with_context(|| format!("Failed to get page {}", page_index + 1))?;

        let stream = InMemoryRandomAccessStream::new().context("Failed to create memory stream")?;
        let options = PdfPageRenderOptions::new().context("Failed to create render options")?;
        options
            .SetDestinationWidth(target_width_px)
            .context("Failed to set destination width")?;

        page.RenderWithOptionsToStreamAsync(&stream, &options)
            .context("Failed to start PDF page render")?
            .get()
            .context("PDF page render failed")?;

        let size = stream.Size().unwrap_or(0);
        if size == 0 {
            anyhow::bail!("Rendered page {} produced empty stream", page_index + 1);
        }
        let size_u32 = u32::try_from(size).context("Rendered page exceeds 4 GiB stream limit")?;
        let size_usize =
            usize::try_from(size).context("Rendered page exceeds addressable memory")?;
        stream.Seek(0).ok();

        let input_stream = stream
            .GetInputStreamAt(0)
            .context("Failed to get input stream")?;
        let reader =
            DataReader::CreateDataReader(&input_stream).context("Failed to create DataReader")?;
        reader
            .LoadAsync(size_u32)
            .context("Failed to load stream bytes")?
            .get()
            .context("DataReader async load failed")?;

        let mut buf = vec![0u8; size_usize];
        reader
            .ReadBytes(&mut buf)
            .context("Failed to read PNG bytes")?;
        let _ = reader.Close();
        let _ = input_stream.Close();
        let _ = stream.Close();
        let _ = page.Close();

        let dyn_img = image::load_from_memory(&buf)
            .with_context(|| format!("Failed to decode rendered page {}", page_index + 1))?;
        let rgba = dyn_img.to_rgba8();
        let (w, h) = rgba.dimensions();
        Ok(RenderedPage {
            width: w as usize,
            height: h as usize,
            rgba: rgba.into_raw(),
        })
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub struct PdfSession;

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
impl PdfSession {
    pub fn open(_path: &Path) -> Result<Self> {
        anyhow::bail!("Native PDF viewing is only available on Windows.")
    }

    pub fn page_sizes(&self) -> Result<Vec<(f32, f32)>> {
        anyhow::bail!("Native PDF viewing is only available on Windows.")
    }

    pub fn render_page(&self, _page_index: usize, _target_width_px: u32) -> Result<RenderedPage> {
        anyhow::bail!("Native PDF viewing is only available on Windows.")
    }
}

#[cfg(target_os = "macos")]
mod quartz;
#[cfg(target_os = "macos")]
pub(crate) use quartz::render_edited_page;
#[cfg(target_os = "macos")]
pub use quartz::{render_at_dpi, render_pdf_preview, render_single_pdf_page, PdfSession};

#[cfg(target_os = "linux")]
mod poppler;
#[cfg(target_os = "linux")]
pub use poppler::{render_at_dpi, render_pdf_preview, render_single_pdf_page, PdfSession};

#[cfg(all(test, any(windows, target_os = "linux", target_os = "macos")))]
mod tests {
    use super::*;
    use lopdf::{dictionary, Document, Object, Stream};

    fn write_temp_pdf(name: &str, page_count: usize, encrypted: bool) -> std::path::PathBuf {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let mut kids = Vec::new();
        for i in 0..page_count {
            let content = Stream::new(
                dictionary! {},
                format!("BT /F1 18 Tf 72 720 Td (Page {}) Tj ET", i + 1).into_bytes(),
            );
            let content_id = doc.add_object(content);
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
                "Contents" => content_id,
            });
            kids.push(Object::Reference(page_id));
        }
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => kids,
                "Count" => page_count as i64,
            }),
        );
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        doc.trailer.set("Root", catalog_id);
        if encrypted {
            doc.trailer
                .set("ID", vec![Object::string_literal("rustpdf-test-id")]);
            let state = lopdf::encryption::EncryptionState::try_from(
                lopdf::encryption::EncryptionVersion::V2 {
                    document: &doc,
                    owner_password: "owner",
                    user_password: "user",
                    key_length: 128,
                    permissions: lopdf::encryption::Permissions::PRINTABLE,
                },
            )
            .expect("encryption state");
            doc.encrypt(&state).expect("encrypt test pdf");
        }
        let path = std::env::temp_dir().join(format!(
            "rustpdf_preview_test_{}_{}.pdf",
            name,
            std::process::id()
        ));
        doc.save(&path).expect("save temp pdf");
        path
    }

    #[cfg(windows)]
    #[test]
    fn winrt_guard_handles_reentrant_mta_and_sta_changed_mode() {
        // Fresh MTA thread: S_OK then nested S_FALSE
        let handle = std::thread::spawn(|| {
            let g1 = WinRtApartmentGuard::acquire().expect("first MTA acquire");
            assert!(g1.should_uninit);
            let g2 = WinRtApartmentGuard::acquire().expect("nested MTA acquire (S_FALSE)");
            assert!(g2.should_uninit);
            drop(g2);
            drop(g1);
        });
        handle.join().expect("MTA thread panicked");

        // Pre-initialized STA thread: RPC_E_CHANGED_MODE must succeed without RoUninitialize
        let sta_handle = std::thread::spawn(|| {
            use windows::Win32::System::WinRT::{
                RoInitialize, RoUninitialize, RO_INIT_SINGLETHREADED,
            };
            unsafe { RoInitialize(RO_INIT_SINGLETHREADED) }.expect("STA init");
            let guard = WinRtApartmentGuard::acquire().expect("RPC_E_CHANGED_MODE should proceed");
            assert!(!guard.should_uninit);
            drop(guard);
            unsafe { RoUninitialize() };
        });
        sta_handle.join().expect("STA thread panicked");
    }

    #[test]
    fn preview_bundle_reports_total_pages_and_respects_max_pages() {
        let path = write_temp_pdf("multi", 3, false);

        let zero = render_pdf_preview(&path, 200, 0).expect("max_pages=0 should succeed");
        assert_eq!(zero.total_pages, 3);
        assert!(zero.pages.is_empty());

        let bundle = render_pdf_preview(&path, 200, 2).expect("max_pages=2 should render");
        assert_eq!(bundle.total_pages, 3);
        assert_eq!(bundle.pages.len(), 2);
        for p in &bundle.pages {
            assert!(p.width > 0 && p.height > 0);
            assert_eq!(p.rgba.len(), p.width * p.height * 4);
        }

        let pages = render_pdf_pages(&path, 200, 2).expect("render_pdf_pages delegation");
        assert_eq!(pages.len(), 2);

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn preview_render_on_concurrent_worker_threads() {
        let path = write_temp_pdf("concurrent", 2, false);
        let handles: Vec<_> = (0..4)
            .map(|_| {
                let p = path.clone();
                std::thread::spawn(move || render_pdf_preview(&p, 200, 2))
            })
            .collect();
        for h in handles {
            let res = h
                .join()
                .expect("worker thread panicked")
                .expect("concurrent render should succeed");
            assert_eq!(res.total_pages, 2);
            assert_eq!(res.pages.len(), 2);
            for p in &res.pages {
                assert!(p.width > 0 && p.height > 0);
                assert_eq!(p.rgba.len(), p.width * p.height * 4);
            }
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn pdf_session_reads_page_sizes_and_renders_multiple_pages() {
        let path = write_temp_pdf("session", 3, false);
        let session = PdfSession::open(&path).expect("open pdf session");
        let sizes = session.page_sizes().expect("read page sizes");
        assert_eq!(sizes.len(), 3);
        for &(w, h) in &sizes {
            assert!(w > 0.0 && h > 0.0);
        }
        let first = session.render_page(0, 240).expect("render first page");
        let last = session.render_page(2, 240).expect("render last page");
        assert!(first.width > 0 && first.height > 0);
        assert_eq!(first.rgba.len(), first.width * first.height * 4);
        assert!(last.width > 0 && last.height > 0);
        assert_eq!(last.rgba.len(), last.width * last.height * 4);
        let err = session
            .render_page(3, 240)
            .expect_err("out-of-range page should fail");
        assert!(!format!("{err:#}").is_empty());
        drop(session);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn pdf_session_rejects_encrypted_pdf_with_actionable_error() {
        let path = write_temp_pdf("session_encrypted", 1, true);
        let err = PdfSession::open(&path)
            .err()
            .expect("encrypted session should fail");
        assert!(format!("{err:#}").contains("password-protected"));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn preview_encrypted_pdf_returns_friendly_error() {
        let path = write_temp_pdf("encrypted", 1, true);
        let err = render_pdf_preview(&path, 200, 1).expect_err("encrypted pdf should fail");
        assert_eq!(
            err.to_string(),
            "Document is password-protected; unlock it to preview."
        );
        let _ = std::fs::remove_file(&path);
    }
}

#[cfg(windows)]
pub(crate) fn render_edited_page(bytes: &[u8], width: u32) -> Result<RenderedPage> {
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
    let guard = WinRtApartmentGuard::acquire()?;
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.get()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    let doc = windows::Data::Pdf::PdfDocument::LoadFromStreamAsync(&stream)?.get()?;
    PdfSession {
        doc,
        _winrt_guard: guard,
    }
    .render_page(0, width)
}

#[cfg(target_os = "linux")]
pub(crate) fn render_edited_page(bytes: &[u8], width: u32) -> Result<RenderedPage> {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let mut child = Command::new("pdftoppm")
        .args([
            "-singlefile",
            "-png",
            "-cropbox",
            "-scale-to-x",
            &width.to_string(),
            "-scale-to-y",
            "-1",
            "-W",
            "8193",
            "-H",
            "8193",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let output = std::thread::scope(|scope| -> Result<_> {
        let send = scope.spawn(move || input.write_all(bytes));
        let result = child.wait_with_output()?;
        send.join()
            .map_err(|_| anyhow::anyhow!("Preview input failed"))??;
        Ok(result)
    })?;
    anyhow::ensure!(output.status.success(), "Cannot preview edited page");
    let image = image::load_from_memory(&output.stdout)?.into_rgba8();
    anyhow::ensure!(
        image.width() <= 8192 && image.height() <= 8192,
        "Preview is too large"
    );
    Ok(RenderedPage {
        width: image.width() as usize,
        height: image.height() as usize,
        rgba: image.into_raw(),
    })
}
