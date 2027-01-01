#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod editor;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
pub(crate) enum ViewerAction {
    Navigate(crate::app::Tool),
    Open,
    Select(u64),
    Close(u64),
    Help,
    Theme,
}
use crate::icons::{self, UiIcon};
use crate::pdf_engine::Bookmark;
use crate::pdf_preview::{PdfSession, RenderedPage};
use crate::theme::{self, SP_12, SP_16, SP_24, SP_32, SP_4, SP_8};
use crate::ui_kit;
use egui::{
    Align, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, Sense, Stroke, StrokeKind,
    Vec2,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};

const RENDER_WIDTH_BUCKET: u32 = 128;
const MIN_RENDER_WIDTH: u32 = 128;
const MAX_RENDER_WIDTH: u32 = 3072;
const MAX_PAGE_CACHE: usize = 6;
const MAX_THUMB_CACHE: usize = 80;
const MAX_PAGE_INFLIGHT: usize = 4;
const MAX_THUMB_INFLIGHT: usize = 3;
const THUMB_RENDER_WIDTH: u32 = 220;
const THUMB_ROW_H: f32 = 160.0;
const THUMB_DISPLAY_W: f32 = 112.0;
const THUMB_DISPLAY_H: f32 = 112.0;
const PAGE_LABEL_H: f32 = 20.0;
const PAGE_GAP: f32 = 26.0;
const PAGE_PAD: f32 = 16.0;
const MIN_ZOOM: f32 = 0.10;
const MAX_ZOOM: f32 = 4.0;
const ZOOM_STEP: f32 = 1.2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SidebarTab {
    Toc,
    Thumbnails,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ZoomMode {
    FitWidth,
    FitPage,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct PageKey {
    revision: u64,
    generation: u64,
    page: usize,
    width_px: u32,
    rotation: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ThumbKey {
    revision: u64,
    generation: u64,
    page: usize,
    rotation: u16,
}

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
type Patch = Option<std::sync::Arc<crate::pdf_engine::editor::Index>>;
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
type Patch = ();

fn render_source(
    session: &PdfSession,
    page: usize,
    width: u32,
    _patch: Patch,
) -> anyhow::Result<RenderedPage> {
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    if let Some(idx) = _patch {
        return crate::pdf_preview::render_edited_page(&idx.preview()?, width);
    }
    session.render_page(page, width)
}

enum WorkerJob {
    Page {
        patch: Patch,
        key: PageKey,
        page: usize,
        width_px: u32,
        rotation: u16,
    },
    Thumb {
        patch: Patch,
        key: ThumbKey,
        page: usize,
        width_px: u32,
        rotation: u16,
    },
}

enum WorkerEvent {
    #[cfg(windows)]
    Sizes {
        start: usize,
        sizes: Vec<(f32, f32)>,
    },
    Opened {
        generation: u64,
        page_sizes: Vec<(f32, f32)>,
    },
    OpenFailed {
        generation: u64,
        error: String,
    },
    PageDone {
        generation: u64,
        key: PageKey,
        result: Result<RenderedPage, String>,
    },
    ThumbDone {
        generation: u64,
        key: ThumbKey,
        result: Result<RenderedPage, String>,
    },
}

pub struct ViewerState {
    pub(crate) tabs: Vec<(u64, PathBuf, bool)>,
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    editor: editor::Editor,
    generation: u64,
    path: Option<PathBuf>,
    file_size: u64,
    loading: bool,
    error: Option<String>,
    page_sizes: Vec<(f32, f32)>,
    total_pages: usize,
    bookmarks: Vec<Bookmark>,
    zoom_mode: ZoomMode,
    custom_zoom: f32,
    last_scale: f32,
    sharpen_after: f64,
    rotation: u16,
    current_page: usize,
    page_input: String,
    page_input_has_focus: bool,
    sidebar_open: bool,
    sidebar_tab: SidebarTab,
    fullscreen: bool,
    scroll_to_page: Option<usize>,
    suppress_detect_frames: u8,
    sidebar_toc_expanded: HashSet<Vec<usize>>,

    cache: HashMap<PageKey, egui::TextureHandle>,
    lru: VecDeque<PageKey>,
    pending: HashSet<PageKey>,
    failed: HashSet<PageKey>,

    thumbs: HashMap<ThumbKey, egui::TextureHandle>,
    thumb_lru: VecDeque<ThumbKey>,
    thumb_pending: HashSet<ThumbKey>,
    thumb_failed: HashSet<ThumbKey>,

    job_tx: Option<Sender<WorkerJob>>,
    event_rx: Receiver<WorkerEvent>,
}

impl Default for ViewerState {
    fn default() -> Self {
        let (_tx, rx) = mpsc::channel();
        Self {
            #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
            editor: Default::default(),
            tabs: Default::default(),
            generation: 0,
            path: None,
            file_size: 0,
            loading: false,
            error: None,
            page_sizes: Vec::new(),
            total_pages: 0,
            bookmarks: Vec::new(),
            zoom_mode: ZoomMode::FitWidth,
            custom_zoom: 1.0,
            last_scale: 1.0,
            sharpen_after: 0.,
            rotation: 0,
            current_page: 0,
            page_input: "1".to_string(),
            page_input_has_focus: false,
            sidebar_open: false,
            sidebar_tab: SidebarTab::Thumbnails,
            fullscreen: false,
            scroll_to_page: None,
            suppress_detect_frames: 0,
            sidebar_toc_expanded: HashSet::new(),
            cache: HashMap::new(),
            lru: VecDeque::new(),
            pending: HashSet::new(),
            failed: HashSet::new(),
            thumbs: HashMap::new(),
            thumb_lru: VecDeque::new(),
            thumb_pending: HashSet::new(),
            thumb_failed: HashSet::new(),
            job_tx: None,
            event_rx: rx,
        }
    }
}

fn viewer_worker(
    generation: u64,
    _sizes: Option<Vec<(f32, f32)>>,
    path: PathBuf,
    job_rx: Receiver<WorkerJob>,
    event_tx: Sender<WorkerEvent>,
) {
    #[cfg(target_os = "linux")]
    let opened = match _sizes {
        Some(sizes) => Ok(PdfSession::from_sizes(path, sizes)),
        None => PdfSession::open(&path),
    };
    #[cfg(not(target_os = "linux"))]
    let opened = PdfSession::open(&path);
    let session = match opened {
        Ok(session) => session,
        Err(err) => {
            let _ = event_tx.send(WorkerEvent::OpenFailed {
                generation,
                error: format!("{err:#}"),
            });
            return;
        }
    };
    // Send the first viewport immediately. Fill in later dimensions between render requests.
    #[cfg(windows)]
    let initial = session.page_count().and_then(|count| {
        let mut sizes = session.size_range(0..count.min(4))?;
        if let Some(first) = sizes.first().copied() {
            sizes.resize(count, first);
        }
        Ok(sizes)
    });
    #[cfg(not(windows))]
    let initial = session.page_sizes();
    let page_sizes = match initial {
        Ok(sizes) => sizes,
        Err(err) => {
            let _ = event_tx.send(WorkerEvent::OpenFailed {
                generation,
                error: format!("{err:#}"),
            });
            return;
        }
    };
    #[cfg(windows)]
    let total = page_sizes.len();
    if page_sizes.is_empty() {
        let _ = event_tx.send(WorkerEvent::OpenFailed {
            generation,
            error: "This PDF has no pages to display.".to_string(),
        });
        return;
    }
    if event_tx
        .send(WorkerEvent::Opened {
            generation,
            page_sizes,
        })
        .is_err()
    {
        return;
    }

    #[cfg(windows)]
    let mut start = 4usize;
    loop {
        #[cfg(windows)]
        let job = if start < total {
            match job_rx.try_recv() {
                Ok(job) => job,
                Err(mpsc::TryRecvError::Disconnected) => break,
                Err(mpsc::TryRecvError::Empty) => {
                    let end = (start + 16).min(total);
                    if let Ok(sizes) = session.size_range(start..end) {
                        if event_tx.send(WorkerEvent::Sizes { start, sizes }).is_err() {
                            break;
                        }
                    }
                    start = end;
                    continue;
                }
            }
        } else if let Ok(job) = job_rx.recv() {
            job
        } else {
            break;
        };
        #[cfg(not(windows))]
        let Ok(job) = job_rx.recv() else {
            break;
        };

        match job {
            WorkerJob::Page {
                patch,
                key,
                page,
                width_px,
                rotation,
            } => {
                let result = render_source(&session, page, width_px, patch)
                    .map(|rp| rotate_page(rp, rotation))
                    .map_err(|err| format!("{err:#}"));
                if event_tx
                    .send(WorkerEvent::PageDone {
                        generation,
                        key,
                        result,
                    })
                    .is_err()
                {
                    break;
                }
            }
            WorkerJob::Thumb {
                patch,
                key,
                page,
                width_px,
                rotation,
            } => {
                let result = render_source(&session, page, width_px, patch)
                    .map(|rp| rotate_page(rp, rotation))
                    .map_err(|err| format!("{err:#}"));
                if event_tx
                    .send(WorkerEvent::ThumbDone {
                        generation,
                        key,
                        result,
                    })
                    .is_err()
                {
                    break;
                }
            }
        }
    }
}

fn normalize_rotation(rotation: u16) -> u16 {
    rotation % 360
}

fn rotate_page(rp: RenderedPage, rotation: u16) -> RenderedPage {
    let rotation = normalize_rotation(rotation);
    if rotation == 0 || rp.width == 0 || rp.height == 0 {
        return rp;
    }
    let (w, h) = (rp.width, rp.height);
    let (out_w, out_h) = if rotation == 180 { (w, h) } else { (h, w) };
    let mut out = vec![0u8; out_w * out_h * 4];
    for sy in 0..h {
        for sx in 0..w {
            let (dx, dy) = match rotation {
                90 => (h - 1 - sy, sx),
                180 => (w - 1 - sx, h - 1 - sy),
                270 => (sy, w - 1 - sx),
                _ => (sx, sy),
            };
            let src = (sy * w + sx) * 4;
            let dst = (dy * out_w + dx) * 4;
            out[dst..dst + 4].copy_from_slice(&rp.rgba[src..src + 4]);
        }
    }
    RenderedPage {
        width: out_w,
        height: out_h,
        rgba: out,
    }
}

// Render before rotation. Oversample small text and limit both texture axes.
fn source_render_width((w, h): (f32, f32), scale: f32, ppp: f32) -> u32 {
    let width = quantize_render_width(w * scale, ppp * 1.5);
    width.min((4096.0 * w / h.max(1.0)).floor().max(1.0) as u32)
}

pub(crate) fn quantize_render_width(display_w: f32, pixels_per_point: f32) -> u32 {
    let raw = (display_w * pixels_per_point).round();
    let raw = if raw.is_finite() {
        raw.max(1.0)
    } else {
        MIN_RENDER_WIDTH as f32
    };
    let raw = raw.clamp(MIN_RENDER_WIDTH as f32, MAX_RENDER_WIDTH as f32) as u32;
    let bucket = raw.div_ceil(RENDER_WIDTH_BUCKET) * RENDER_WIDTH_BUCKET;
    bucket.clamp(MIN_RENDER_WIDTH, MAX_RENDER_WIDTH)
}

fn rotated_dims(size: (f32, f32), rotation: u16) -> (f32, f32) {
    let rotation = normalize_rotation(rotation);
    if rotation == 90 || rotation == 270 {
        (size.1, size.0)
    } else {
        (size.0, size.1)
    }
}

#[derive(Clone, Copy)]
struct TocPages {
    current_page: usize,
    total_pages: usize,
}

impl ViewerState {
    #[cfg(test)]
    pub(crate) fn set_layout_fixture(&mut self, path: PathBuf, pages: usize) {
        self.path = Some(path);
        self.page_sizes = vec![(595.0, 842.0); pages];
        self.total_pages = pages;
    }

    pub(crate) fn escape_editor(&mut self) -> bool {
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        return self.editor.escape();
        #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
        false
    }
    pub(crate) fn confirm_leave(&mut self) -> bool {
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        if let Some(path) = &self.path {
            return self.editor.confirm_leave(path);
        }
        true
    }
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    pub(crate) fn dirty(&self) -> bool {
        self.editor.dirty()
    }

    pub(crate) fn park(&mut self) {
        self.tabs.clear();
        self.cache.clear();
        self.lru.clear();
        self.thumbs.clear();
        self.thumb_lru.clear();
    }

    pub fn is_fullscreen(&self) -> bool {
        self.fullscreen
    }

    pub fn path(&self) -> Option<&std::path::Path> {
        self.path.as_deref()
    }

    pub fn bookmarks(&self) -> &[Bookmark] {
        &self.bookmarks
    }

    pub fn set_bookmarks(&mut self, bookmarks: Vec<Bookmark>) {
        if self.bookmarks != bookmarks {
            self.bookmarks = bookmarks;
        }
    }

    pub fn clear(&mut self) {
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        {
            self.editor = Default::default();
        }
        if self.path.is_none() {
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        self.path = None;
        self.file_size = 0;
        self.loading = false;
        self.error = None;
        self.page_sizes.clear();
        self.total_pages = 0;
        self.bookmarks.clear();
        self.zoom_mode = ZoomMode::FitPage;
        self.custom_zoom = 1.0;
        self.last_scale = 1.0;
        self.rotation = 0;
        self.current_page = 0;
        self.page_input = "1".to_string();
        self.page_input_has_focus = false;
        self.sidebar_tab = SidebarTab::Thumbnails;
        self.scroll_to_page = None;
        self.suppress_detect_frames = 0;
        self.sidebar_toc_expanded.clear();
        self.cache.clear();
        self.lru.clear();
        self.pending.clear();
        self.failed.clear();
        self.thumbs.clear();
        self.thumb_lru.clear();
        self.thumb_pending.clear();
        self.thumb_failed.clear();
        self.job_tx = None;
    }

    pub fn set_fullscreen(&mut self, enabled: bool, ctx: &egui::Context) {
        if self.fullscreen != enabled {
            self.fullscreen = enabled;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(enabled));
        }
    }

    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        let enabled = !self.fullscreen;
        self.set_fullscreen(enabled, ctx);
    }

    pub fn open(&mut self, path: PathBuf) {
        self.open_with_sizes(path, None)
    }

    pub(crate) fn open_with_sizes(&mut self, path: PathBuf, sizes: Option<Vec<(f32, f32)>>) {
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        {
            self.editor = Default::default();
        }
        let generation = self.generation.wrapping_add(1);
        self.generation = generation;
        self.path = Some(path.clone());
        self.file_size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        self.loading = true;
        self.error = None;
        self.page_sizes.clear();
        self.total_pages = 0;
        self.bookmarks.clear();
        self.zoom_mode = ZoomMode::FitPage;
        self.custom_zoom = 1.0;
        self.last_scale = 1.0;
        self.rotation = 0;
        self.current_page = 0;
        self.page_input = "1".to_string();
        self.page_input_has_focus = false;
        self.sidebar_tab = SidebarTab::Thumbnails;
        self.scroll_to_page = None;
        self.suppress_detect_frames = 0;
        self.sidebar_toc_expanded.clear();

        self.cache.clear();
        self.lru.clear();
        self.pending.clear();
        self.failed.clear();
        self.thumbs.clear();
        self.thumb_lru.clear();
        self.thumb_pending.clear();
        self.thumb_failed.clear();
        self.job_tx = None;

        let (job_tx, job_rx) = mpsc::channel::<WorkerJob>();
        let (event_tx, event_rx) = mpsc::channel::<WorkerEvent>();
        self.event_rx = event_rx;
        match std::thread::Builder::new()
            .name("rustpdf-viewer-render".into())
            .spawn(move || viewer_worker(generation, sizes, path, job_rx, event_tx))
        {
            Ok(_) => {
                self.job_tx = Some(job_tx);
            }
            Err(err) => {
                self.loading = false;
                self.error = Some(format!("Failed to start PDF renderer: {err}"));
            }
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let mut disconnected = false;
        loop {
            let event = match self.event_rx.try_recv() {
                Ok(event) => event,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            };
            match event {
                #[cfg(windows)]
                WorkerEvent::Sizes { start, sizes } => {
                    if let Some(slice) = self.page_sizes.get_mut(start..start + sizes.len()) {
                        slice.copy_from_slice(&sizes);
                        ctx.request_repaint();
                    }
                }
                WorkerEvent::Opened {
                    generation,
                    page_sizes,
                } if generation == self.generation => {
                    let initial = self.loading;
                    self.loading = false;
                    self.error = None;
                    self.total_pages = page_sizes.len();
                    self.page_sizes = page_sizes;
                    if initial {
                        self.current_page = 0;
                        self.page_input = "1".to_string();
                        self.scroll_to_page = Some(0);
                        self.suppress_detect_frames = 0;
                    }
                    ctx.request_repaint();
                }
                WorkerEvent::OpenFailed { generation, error } if generation == self.generation => {
                    self.loading = false;
                    self.error = Some(error);
                    self.page_sizes.clear();
                    self.total_pages = 0;
                    self.pending.clear();
                    self.thumb_pending.clear();
                    self.job_tx = None;
                    ctx.request_repaint();
                }
                WorkerEvent::PageDone {
                    generation,
                    key,
                    result,
                } if generation == self.generation => {
                    self.pending.remove(&key);
                    match result {
                        Ok(rp) => {
                            let img = egui::ColorImage::from_rgba_unmultiplied(
                                [rp.width, rp.height],
                                &rp.rgba,
                            );
                            let tex = ctx.load_texture(
                                format!(
                                    "viewer_page_{}_{}_{}_{}",
                                    key.generation, key.page, key.width_px, key.rotation
                                ),
                                img,
                                egui::TextureOptions::LINEAR,
                            );
                            self.cache.insert(key, tex);
                            self.lru.retain(|k| *k != key);
                            self.lru.push_back(key);
                            while self.lru.len() > MAX_PAGE_CACHE {
                                if let Some(old) = self.lru.pop_front() {
                                    self.cache.remove(&old);
                                }
                            }
                            self.failed.remove(&key);
                        }
                        Err(_) => {
                            self.failed.insert(key);
                        }
                    }
                    ctx.request_repaint();
                }
                WorkerEvent::ThumbDone {
                    generation,
                    key,
                    result,
                } if generation == self.generation => {
                    self.thumb_pending.remove(&key);
                    match result {
                        Ok(rp) => {
                            let img = egui::ColorImage::from_rgba_unmultiplied(
                                [rp.width, rp.height],
                                &rp.rgba,
                            );
                            let tex = ctx.load_texture(
                                format!(
                                    "viewer_thumb_{}_{}_{}",
                                    key.generation, key.page, key.rotation
                                ),
                                img,
                                egui::TextureOptions::LINEAR,
                            );
                            self.thumbs.insert(key, tex);
                            self.thumb_lru.retain(|k| *k != key);
                            self.thumb_lru.push_back(key);
                            while self.thumb_lru.len() > MAX_THUMB_CACHE {
                                if let Some(old) = self.thumb_lru.pop_front() {
                                    self.thumbs.remove(&old);
                                }
                            }
                            self.thumb_failed.remove(&key);
                        }
                        Err(_) => {
                            self.thumb_failed.insert(key);
                        }
                    }
                    ctx.request_repaint();
                }
                _ => {}
            }
        }
        // The worker owns the only event sender. If the channel disconnects
        // while we still hold a job sender, the render thread stopped
        // unexpectedly (e.g. panicked) and waiting pages would spin forever.
        if disconnected && self.job_tx.is_some() {
            self.job_tx = None;
            self.loading = false;
            self.pending.clear();
            self.thumb_pending.clear();
            self.error =
                Some("The PDF renderer stopped unexpectedly. Try opening the file again.".into());
            ctx.request_repaint();
        }
        if self.loading || !self.pending.is_empty() || !self.thumb_pending.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }
    }

    fn revision(&self, _page: usize) -> u64 {
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        return self.editor.revision(_page);
        #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
        0
    }
    fn patch(&self, _page: usize) -> Patch {
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        return self.editor.patch(_page);
    }
    fn request_page(&mut self, page: usize, width_px: u32) {
        let key = PageKey {
            revision: self.revision(page),
            generation: self.generation,
            page,
            width_px,
            rotation: self.rotation,
        };
        if self.cache.contains_key(&key)
            || self.pending.contains(&key)
            || self.failed.contains(&key)
            || self.pending.len() >= MAX_PAGE_INFLIGHT
        {
            return;
        }
        let Some(tx) = self.job_tx.as_ref() else {
            return;
        };
        let job = WorkerJob::Page {
            patch: self.patch(page),
            key,
            page,
            width_px,
            rotation: self.rotation,
        };
        if tx.send(job).is_ok() {
            self.pending.insert(key);
        }
    }

    fn request_thumb(&mut self, page: usize) {
        let key = ThumbKey {
            revision: self.revision(page),
            generation: self.generation,
            page,
            rotation: self.rotation,
        };
        if self.thumbs.contains_key(&key)
            || self.thumb_pending.contains(&key)
            || self.thumb_failed.contains(&key)
            || self.thumb_pending.len() >= MAX_THUMB_INFLIGHT
        {
            return;
        }
        let Some(tx) = self.job_tx.as_ref() else {
            return;
        };
        let job = WorkerJob::Thumb {
            patch: self.patch(page),
            key,
            page,
            width_px: THUMB_RENDER_WIDTH,
            rotation: self.rotation,
        };
        if tx.send(job).is_ok() {
            self.thumb_pending.insert(key);
        }
    }

    fn jump_to_page(&mut self, page: usize) {
        if self.total_pages == 0 {
            return;
        }
        let page = page.min(self.total_pages - 1);
        self.current_page = page;
        self.page_input = (page + 1).to_string();
        self.scroll_to_page = Some(page);
        self.suppress_detect_frames = 2;
    }

    fn jump_to_bookmark(&mut self, page_1based: u32) {
        if self.total_pages == 0 {
            return;
        }
        let page = (page_1based as usize).saturating_sub(1);
        self.jump_to_page(page);
    }

    fn apply_page_input(&mut self) {
        let parsed = self.page_input.trim().parse::<usize>().ok();
        match parsed {
            Some(n) if n >= 1 && n <= self.total_pages => self.jump_to_page(n - 1),
            _ => self.page_input = (self.current_page + 1).to_string(),
        }
    }

    fn zoom_by(&mut self, factor: f32) {
        let base = if self.last_scale.is_finite() && self.last_scale > 0.0 {
            self.last_scale
        } else {
            self.custom_zoom
        };
        self.custom_zoom = (base * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        self.zoom_mode = ZoomMode::Custom;
    }

    fn rotate_by(&mut self, delta: i32) {
        let next = (self.rotation as i32 + delta).rem_euclid(360) as u16;
        self.rotation = next;
    }

    fn compute_scale(&self, available_w: f32, available_h: f32) -> f32 {
        let mut max_w = 1.0_f32;
        let mut max_h = 1.0_f32;
        for &size in &self.page_sizes {
            let (w, h) = rotated_dims(size, self.rotation);
            max_w = max_w.max(w);
            max_h = max_h.max(h);
        }
        let scale = match self.zoom_mode {
            ZoomMode::FitWidth => available_w / max_w,
            ZoomMode::FitPage => (available_w / max_w).min(available_h / max_h),
            ZoomMode::Custom => self.custom_zoom,
        };
        if scale.is_finite() {
            scale.clamp(MIN_ZOOM, MAX_ZOOM)
        } else {
            1.0
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context, allow_shortcuts: bool) {
        if !allow_shortcuts || self.path.is_none() || self.page_sizes.is_empty() {
            return;
        }
        let wants_keyboard = ctx.wants_keyboard_input();
        let (f11, home, end, plain_text) = ctx.input(|i| {
            let f11 = i.key_pressed(egui::Key::F11);
            let home = i.key_pressed(egui::Key::Home);
            let end = i.key_pressed(egui::Key::End);
            let plain = !i.modifiers.command && !i.modifiers.alt;
            let mut zoom_in = false;
            let mut zoom_out = false;
            let mut fit_width = false;
            let mut toggle_fit = false;
            if plain && !wants_keyboard {
                for ev in &i.events {
                    if let egui::Event::Text(text) = ev {
                        for ch in text.chars() {
                            match ch {
                                '+' | '=' => zoom_in = true,
                                '-' | '_' => zoom_out = true,
                                '0' => fit_width = true,
                                'f' | 'F' => toggle_fit = true,
                                _ => {}
                            }
                        }
                    }
                }
            }
            (f11, home, end, (zoom_in, zoom_out, fit_width, toggle_fit))
        });

        if f11 {
            self.toggle_fullscreen(ctx);
        }
        if wants_keyboard {
            return;
        }
        if home {
            self.jump_to_page(0);
        } else if end {
            self.jump_to_page(self.total_pages.saturating_sub(1));
        }
        let (zoom_in, zoom_out, fit_width, toggle_fit) = plain_text;
        if zoom_in {
            self.zoom_by(ZOOM_STEP);
        } else if zoom_out {
            self.zoom_by(1.0 / ZOOM_STEP);
        } else if fit_width {
            self.zoom_mode = ZoomMode::FitWidth;
        } else if toggle_fit {
            self.zoom_mode = match self.zoom_mode {
                ZoomMode::FitWidth => ZoomMode::FitPage,
                _ => ZoomMode::FitWidth,
            };
        }
    }

    fn empty_state_ui(&mut self, ui: &mut egui::Ui, height: f32) {
        let t = theme::tokens(ui.ctx());
        Frame::new()
            .fill(t.surface)
            .stroke(t.hairline())
            .corner_radius(CornerRadius::same(theme::RADIUS_CARD))
            .shadow(t.shadow_soft())
            .inner_margin(Margin::same(SP_24 as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height((height - 50.0).max(180.0));
                ui.vertical_centered(|ui| {
                    ui.add_space(SP_24);
                    let (ir, _) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
                    ui.painter().rect_filled(
                        ir,
                        CornerRadius::same(theme::RADIUS_CONTROL + 2),
                        t.accent_soft,
                    );
                    icons::paint_ui_icon(ui.painter(), ir.shrink(12.0), UiIcon::Eye, t.accent);
                    ui.add_space(SP_12);
                    ui.label(theme::type_section_title("No active PDF", t));
                    ui.add_space(SP_4);
                    ui.label(theme::type_caption(
                        "Choose a PDF from Home or another PDF tool, then come back to View PDF. The viewer follows the active document.",
                        t,
                    ));
                });
            });
    }

    fn error_state_ui(&mut self, ui: &mut egui::Ui, height: f32) {
        let t = theme::tokens(ui.ctx());
        let fname = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("document.pdf")
            .to_string();
        let message = self
            .error
            .clone()
            .unwrap_or_else(|| "Unable to open this PDF.".to_string());
        Frame::new()
            .fill(t.surface)
            .stroke(t.hairline())
            .corner_radius(CornerRadius::same(theme::RADIUS_CARD))
            .shadow(t.shadow_soft())
            .inner_margin(Margin::same(SP_24 as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(height.max(260.0));
                ui.vertical_centered(|ui| {
                    ui.add_space(SP_24);
                    let (ir, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                    ui.painter().rect_filled(
                        ir,
                        CornerRadius::same(theme::RADIUS_CONTROL + 2),
                        t.error_bg,
                    );
                    icons::paint_ui_icon(
                        ui.painter(),
                        ir.shrink(11.0),
                        UiIcon::AlertTriangle,
                        t.error,
                    );
                    ui.add_space(SP_12);
                    ui.label(theme::type_section_title("Couldn't open this PDF", t));
                    ui.add_space(SP_4);
                    ui.label(theme::type_caption(&fname, t));
                    ui.add_space(SP_8);
                    ui.label(theme::type_body_secondary(message, t));
                    ui.add_space(SP_16);
                    if ui_kit::secondary_button(ui, "Retry", true).clicked() {
                        if let Some(path) = self.path.clone() {
                            self.open(path);
                        }
                    }
                });
            });
    }

    fn loading_ui(&mut self, ui: &mut egui::Ui, height: f32) {
        let t = theme::tokens(ui.ctx());
        let fname = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("document.pdf")
            .to_string();
        Frame::new()
            .fill(t.surface)
            .stroke(t.hairline())
            .corner_radius(CornerRadius::same(theme::RADIUS_CARD))
            .shadow(t.shadow_soft())
            .inner_margin(Margin::same(SP_24 as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height((height - 50.0).max(180.0));
                ui.vertical_centered(|ui| {
                    ui.add_space(SP_32);
                    ui.spinner();
                    ui.add_space(SP_12);
                    ui.label(theme::type_card_title(format!("Opening {fname}..."), t));
                    ui.add_space(SP_4);
                    ui.label(theme::type_caption(
                        "Reading document structure locally.",
                        t,
                    ));
                });
            });
    }

    fn toolbar_ui(&mut self, ui: &mut egui::Ui, navigation: impl FnOnce(&mut egui::Ui)) {
        let t = theme::tokens(ui.ctx());
        let total = self.total_pages;
        let zoom_mode = self.zoom_mode;
        let scale_pct = (self.last_scale * 100.0).round().max(1.0);

        Frame::new()
            .fill(t.surface)
            .stroke(t.hairline())
            .corner_radius(CornerRadius::same(theme::RADIUS_CARD))
            .shadow(t.shadow_soft())
            .inner_margin(Margin::same(4))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = SP_4;
                    ui.spacing_mut().item_spacing.y = SP_4;

                    navigation(ui);
                    let can_prev = self.current_page > 0;
                    if ui_kit::icon_button(
                        ui,
                        32.0,
                        false,
                        can_prev,
                        false,
                        "Previous page",
                        |p, r, c| icons::paint_ui_icon(p, r, UiIcon::Back, c),
                    )
                    .clicked()
                    {
                        self.jump_to_page(self.current_page.saturating_sub(1));
                    }
                    let page_resp = ui.add(
                        ui_kit::single_line(&mut self.page_input)
                            .desired_width(44.0)
                            .horizontal_align(Align::Center)
                            .margin(egui::Margin::symmetric(4, 6))
                            .font(theme::font_body()),
                    );
                    if page_resp.lost_focus() {
                        self.apply_page_input();
                    }
                    self.page_input_has_focus = page_resp.has_focus();
                    ui.add(egui::Label::new(theme::type_caption(format!("/ {total}"), t)).extend());
                    let can_next = self.current_page + 1 < total;
                    if ui_kit::icon_button(
                        ui,
                        32.0,
                        false,
                        can_next,
                        false,
                        "Next page",
                        |p, r, c| icons::paint_ui_icon(p, r, UiIcon::Forward, c),
                    )
                    .clicked()
                    {
                        self.jump_to_page((self.current_page + 1).min(total.saturating_sub(1)));
                    }

                    ui.separator();

                    if ui_kit::icon_button(
                        ui,
                        30.0,
                        false,
                        true,
                        false,
                        "Zoom out (-)",
                        |p, r, c| {
                            icons::paint_ui_icon(p, r, UiIcon::ZoomOut, c);
                        },
                    )
                    .clicked()
                    {
                        self.zoom_by(1.0 / ZOOM_STEP);
                    }
                    ui.add(
                        egui::Label::new(theme::type_caption(format!("{:.0}%", scale_pct), t))
                            .extend(),
                    );
                    if ui_kit::icon_button(
                        ui,
                        30.0,
                        false,
                        true,
                        false,
                        "Zoom in (+)",
                        |p, r, c| {
                            icons::paint_ui_icon(p, r, UiIcon::ZoomIn, c);
                        },
                    )
                    .clicked()
                    {
                        self.zoom_by(ZOOM_STEP);
                    }
                    let icon = |ui: &mut egui::Ui, kind: UiIcon, tip: &str, on: bool| {
                        ui_kit::icon_button(ui, 32., on, true, false, tip, |p, r, c| {
                            icons::paint_ui_icon(p, r, kind, c)
                        })
                        .clicked()
                    };
                    if icon(
                        ui,
                        UiIcon::FitWidth,
                        "Fit width (0)",
                        zoom_mode == ZoomMode::FitWidth,
                    ) {
                        self.zoom_mode = ZoomMode::FitWidth;
                    }
                    if icon(
                        ui,
                        UiIcon::FitPage,
                        "Fit page (F)",
                        zoom_mode == ZoomMode::FitPage,
                    ) {
                        self.zoom_mode = ZoomMode::FitPage;
                    }
                    ui.separator();
                    if icon(ui, UiIcon::RotateLeft, "Rotate view left", false) {
                        self.rotate_by(-90)
                    }
                    if icon(ui, UiIcon::RotateRight, "Rotate view right", false) {
                        self.rotate_by(90)
                    }
                    ui.separator();
                    if icon(
                        ui,
                        UiIcon::Contents,
                        "Contents and thumbnails",
                        self.sidebar_open,
                    ) {
                        self.sidebar_open = !self.sidebar_open;
                    }
                    if icon(
                        ui,
                        if self.fullscreen {
                            UiIcon::ExitFullscreen
                        } else {
                            UiIcon::Fullscreen
                        },
                        "Toggle full screen (F11)",
                        self.fullscreen,
                    ) {
                        self.toggle_fullscreen(ui.ctx());
                    }
                    ui.separator();
                    if ui.available_size_before_wrap().x > 90.0 {
                        if let Some(name) = self.path().and_then(|p| p.file_name()) {
                            let name = name.to_string_lossy();
                            let shown = ui_kit::ellipsize_px(
                                ui,
                                &name,
                                &theme::font_caption(),
                                ui.available_size_before_wrap().x - SP_8,
                            );
                            ui.add(egui::Label::new(theme::type_caption(shown, t)).extend())
                                .on_hover_text(format!(
                                    "{} · {}",
                                    name,
                                    crate::pdf_engine::format_bytes(self.file_size)
                                ));
                        }
                    }
                });
            });
    }

    fn render_toc_tree(
        ui: &mut egui::Ui,
        bookmarks: &[Bookmark],
        pages: TocPages,
        t: &theme::Tokens,
        parent_path: &[usize],
        expanded: &mut HashSet<Vec<usize>>,
        clicked_page: &mut Option<u32>,
    ) {
        let TocPages {
            current_page,
            total_pages,
        } = pages;
        let indent = (parent_path.len() as f32) * 14.0;
        let row_w = ui.available_width();
        for (idx, bm) in bookmarks.iter().enumerate() {
            let mut full_path = parent_path.to_vec();
            full_path.push(idx);
            let is_expanded = expanded.contains(&full_path);
            let has_children = !bm.children.is_empty();
            let target = (bm.page as usize).saturating_sub(1);
            let is_current = total_pages > 0 && target == current_page;

            ui.horizontal(|ui| {
                if indent > 0.0 {
                    ui.add_space(indent);
                }
                if has_children {
                    let icon = if is_expanded {
                        UiIcon::ChevronDown
                    } else {
                        UiIcon::ChevronRight
                    };
                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                    if ui.clip_rect().intersects(rect) {
                        let color = if resp.hovered() {
                            t.accent
                        } else {
                            t.text_secondary
                        };
                        icons::paint_ui_icon(ui.painter(), rect.shrink(4.0), icon, color);
                    }
                    if resp.clicked() {
                        if is_expanded {
                            expanded.remove(&full_path);
                        } else {
                            expanded.insert(full_path.clone());
                        }
                    }
                } else {
                    ui.add_space(18.0);
                }
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(row_w - indent - 24.0, 28.0), Sense::click());
                if ui.clip_rect().expand(80.0).intersects(rect) {
                    let fill = if is_current {
                        t.accent_soft
                    } else if resp.hovered() {
                        t.surface_hover
                    } else {
                        t.surface_subtle
                    };
                    let stroke = if is_current {
                        Stroke::new(1.0_f32, t.accent_border)
                    } else {
                        t.hairline()
                    };
                    let card = rect.shrink(1.0);
                    ui.painter().rect(
                        card,
                        CornerRadius::same(4),
                        fill,
                        stroke,
                        StrokeKind::Middle,
                    );
                    let left = card.left() + 8.0;
                    let right = card.right() - 8.0;
                    let page_w = 24.0;
                    let title_w = (right - left - page_w - 6.0).max(24.0);
                    let shown =
                        ui_kit::ellipsize_px(ui, &bm.title, &theme::font_caption(), title_w);
                    let fg = if is_current {
                        t.text_primary
                    } else {
                        t.text_secondary
                    };
                    ui.painter().text(
                        Pos2::new(left, card.center().y),
                        egui::Align2::LEFT_CENTER,
                        shown,
                        theme::font_caption(),
                        fg,
                    );
                    ui.painter().text(
                        Pos2::new(right, card.center().y),
                        egui::Align2::RIGHT_CENTER,
                        format!("{}", bm.page),
                        theme::font_micro(),
                        if is_current { t.accent } else { t.text_muted },
                    );
                }
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    *clicked_page = Some(bm.page);
                }
            });

            // Recursively render children if expanded
            if has_children && is_expanded {
                Self::render_toc_tree(
                    ui,
                    &bm.children,
                    pages,
                    t,
                    &full_path,
                    expanded,
                    clicked_page,
                );
            }
        }
    }

    fn sidebar_ui(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        let t = theme::tokens(ui.ctx());
        let sizes = self.page_sizes.clone();
        let bookmarks = self.bookmarks.clone();
        let rotation = self.rotation;
        let generation = self.generation;
        let total = sizes.len();
        Frame::new()
            .fill(t.surface)
            .stroke(t.hairline())
            .corner_radius(CornerRadius::same(theme::RADIUS_CARD))
            .inner_margin(Margin::same(SP_8 as i8))
            .show(ui, |ui| {
                ui.set_width((width - 18.0).max(120.0));
                ui.set_min_height((height - 18.0).max(120.0));
                ui.set_max_height((height - 18.0).max(120.0));
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        let heading = match self.sidebar_tab {
                            SidebarTab::Toc => "Contents",
                            SidebarTab::Thumbnails => "Pages",
                        };
                        ui.label(theme::type_caption(heading, t));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let count = match self.sidebar_tab {
                                SidebarTab::Toc => bookmarks.len(),
                                SidebarTab::Thumbnails => total,
                            };
                            ui.label(theme::type_muted(format!("{count}"), t));
                        });
                    });
                    ui.add_space(SP_4);

                    let mut tab_idx = match self.sidebar_tab {
                        SidebarTab::Toc => 0,
                        SidebarTab::Thumbnails => 1,
                    };
                    if ui_kit::segmented(
                        ui,
                        "viewer_sidebar_tabs",
                        &["TOC", "Thumbnails"],
                        &mut tab_idx,
                    ) {
                        self.sidebar_tab = if tab_idx == 0 {
                            SidebarTab::Toc
                        } else {
                            SidebarTab::Thumbnails
                        };
                    }
                    ui.add_space(SP_8);

                    let list_h = (height - 86.0).max(100.0);
                    match self.sidebar_tab {
                        SidebarTab::Toc => {
                            if bookmarks.is_empty() {
                                ui.label(theme::type_muted("No table of contents in this PDF.", t));
                            } else {
                                egui::ScrollArea::vertical()
                                    .id_salt(("viewer_toc_scroll", &self.path, generation))
                                    .max_height(list_h)
                                    .auto_shrink([false, false])
                                    .scroll_bar_visibility(
                                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                                    )
                                    .show(ui, |ui| {
                                        ui.spacing_mut().item_spacing.y = SP_4;
                                        let mut clicked_page = None;
                                        Self::render_toc_tree(
                                            ui,
                                            &bookmarks,
                                            TocPages {
                                                current_page: self.current_page,
                                                total_pages: self.total_pages,
                                            },
                                            &t,
                                            &[],
                                            &mut self.sidebar_toc_expanded,
                                            &mut clicked_page,
                                        );
                                        if let Some(page) = clicked_page {
                                            self.jump_to_bookmark(page);
                                        }
                                    });
                            }
                        }
                        SidebarTab::Thumbnails => {
                            egui::ScrollArea::vertical()
                                .id_salt(("viewer_sidebar_scroll", &self.path, self.generation))
                                .max_height(list_h)
                                .auto_shrink([false, false])
                                .scroll_bar_visibility(
                                    egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                                )
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = SP_4;
                                    for (page, &size) in sizes.iter().enumerate() {
                                        let (card_rect, resp) = ui.allocate_exact_size(
                                            Vec2::new(ui.available_width(), THUMB_ROW_H),
                                            Sense::click(),
                                        );
                                        let visible =
                                            ui.clip_rect().expand(80.0).intersects(card_rect);
                                        let is_current = page == self.current_page;
                                        if visible {
                                            let fill = if is_current {
                                                t.accent_soft
                                            } else if resp.hovered() {
                                                t.surface_hover
                                            } else {
                                                t.surface_subtle
                                            };
                                            let stroke = if is_current {
                                                Stroke::new(1.0_f32, t.accent_border)
                                            } else {
                                                t.hairline()
                                            };
                                            ui.painter().rect(
                                                card_rect.shrink(2.0),
                                                CornerRadius::same(6),
                                                fill,
                                                stroke,
                                                StrokeKind::Middle,
                                            );
                                            ui.painter().text(
                                                Pos2::new(
                                                    card_rect.center().x,
                                                    card_rect.top() + 13.0,
                                                ),
                                                egui::Align2::CENTER_CENTER,
                                                format!("{}", page + 1),
                                                theme::font_micro(),
                                                if is_current {
                                                    t.accent
                                                } else {
                                                    t.text_secondary
                                                },
                                            );
                                            let (bw, bh) = rotated_dims(size, rotation);
                                            let aspect = if bw > 0.0 { bh / bw } else { 1.414 };
                                            let mut tw = THUMB_DISPLAY_W;
                                            let mut th = tw * aspect;
                                            if th > THUMB_DISPLAY_H {
                                                th = THUMB_DISPLAY_H;
                                                tw = th / aspect.max(0.01);
                                            }
                                            let thumb_rect = Rect::from_center_size(
                                                Pos2::new(
                                                    card_rect.center().x,
                                                    card_rect.top() + 26.0 + THUMB_DISPLAY_H * 0.5,
                                                ),
                                                Vec2::new(tw.max(12.0), th.max(12.0)),
                                            );

                                            let key = ThumbKey {
                                                revision: self.revision(page),
                                                generation,
                                                page,
                                                rotation,
                                            };
                                            if !self.thumbs.contains_key(&key)
                                                && !self.thumb_pending.contains(&key)
                                                && !self.thumb_failed.contains(&key)
                                            {
                                                self.request_thumb(page);
                                            }
                                            ui.painter().rect_filled(
                                                thumb_rect,
                                                CornerRadius::same(2),
                                                t.surface_elevated,
                                            );
                                            if let Some(tex) = self.thumbs.get(&key) {
                                                let tex_id = tex.id();
                                                ui.painter().image(
                                                    tex_id,
                                                    thumb_rect,
                                                    Rect::from_min_max(
                                                        Pos2::new(0.0, 0.0),
                                                        Pos2::new(1.0, 1.0),
                                                    ),
                                                    Color32::WHITE,
                                                );
                                            } else if self.thumb_failed.contains(&key) {
                                                ui.painter().text(
                                                    thumb_rect.center(),
                                                    egui::Align2::CENTER_CENTER,
                                                    "No preview",
                                                    theme::font_micro(),
                                                    t.text_muted,
                                                );
                                            }
                                        }
                                        if resp.clicked() {
                                            self.jump_to_page(page);
                                        }
                                    }
                                });
                        }
                    }
                });
            });
    }

    fn pages_ui(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        let t = theme::tokens(ui.ctx());
        let sizes = self.page_sizes.clone();
        let rotation = self.rotation;
        let generation = self.generation;
        let ppp = ui.ctx().pixels_per_point().max(0.5);
        let pad = PAGE_PAD;
        let label_h =
            if cfg!(any(windows, target_os = "linux", target_os = "macos")) || sizes.len() == 1 {
                0.0
            } else {
                PAGE_LABEL_H
            };
        let gap = PAGE_GAP;
        let scroll_allowance = 18.0_f32;
        let content_w = (width - scroll_allowance).max(160.0);
        let available_h = (height - pad * 2.0 - label_h).max(80.0);
        let fit_width_avail = (content_w - SP_32).max(128.);
        let backdrop = if t.dark {
            Color32::from_rgb(25, 25, 28)
        } else {
            Color32::from_rgb(240, 240, 242)
        };
        ui.painter().rect_filled(
            Rect::from_min_size(ui.cursor().min, Vec2::new(width, height)),
            0.,
            backdrop,
        );
        let viewport = Rect::from_min_size(ui.cursor().min, Vec2::new(width, height));
        let (factor, focus, now) = ui.input(|i| {
            let focus = i
                .multi_touch()
                .map(|touch| touch.center_pos)
                .or_else(|| i.pointer.hover_pos())
                .unwrap_or(viewport.center());
            (i.zoom_delta(), focus, i.time)
        });
        let gesture = viewport.contains(focus) && factor.is_finite() && factor > 0. && factor != 1.;
        if gesture && ui.ctx().current_pass_index() == 0 {
            self.zoom_by(factor);
        }
        let previous = self.last_scale;
        let scale = self.compute_scale(fit_width_avail, available_h);
        self.last_scale = scale;
        let zooming = self.zoom_mode == ZoomMode::Custom && previous != scale;
        if zooming {
            self.sharpen_after = now + 0.095;
        }
        let settling = self.sharpen_after > now;
        if settling {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(
                    self.sharpen_after - now,
                ));
        }

        let jump_target = self.scroll_to_page.take();
        let mut jumped = false;
        let mut best_page = self.current_page;
        let mut best_dist = f32::MAX;
        let suppress_detect = self.suppress_detect_frames > 0;

        // Keep the whole page reachable when custom zoom exceeds the viewport.
        let min_width = content_w;
        let content_w = sizes.iter().fold(content_w, |w, &size| {
            w.max(rotated_dims(size, rotation).0 * scale)
        });
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        let pan = self.editor.panning();
        #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
        let pan = false;
        let salt = ("viewer_pages_scroll", &self.path, generation);
        let mut scroll = egui::ScrollArea::both().id_salt(salt);
        if zooming && jump_target.is_none() {
            let id = ui.make_persistent_id(egui::Id::new(salt));
            if let Some(state) = egui::scroll_area::State::load(ui.ctx(), id) {
                // Keep the same PDF point under the pinch or at the viewport center.
                // Page gaps, captions and outer margins stay fixed in screen units.
                let anchor = (if gesture { focus } else { viewport.center() }) - viewport.min;
                let point = state.offset + anchor;
                let old_width = sizes.iter().fold(min_width, |w, &size| {
                    w.max(rotated_dims(size, rotation).0 * previous)
                });
                let mut y = point.y;
                let mut top = pad + label_h;
                for &size in &sizes {
                    let h = rotated_dims(size, rotation).1;
                    let old_h = (h * previous).max(32.);
                    let new_h = (h * scale).max(32.);
                    y += (new_h - old_h) * ((point.y - top) / old_h).clamp(0., 1.);
                    top += old_h + gap + label_h + ui.spacing().item_spacing.y;
                    if top >= point.y {
                        break;
                    }
                }
                let x = content_w * 0.5 + (point.x - old_width * 0.5) * scale / previous;
                scroll = scroll.scroll_offset((Vec2::new(x, y) - anchor).max(Vec2::ZERO));
            }
        }
        scroll
            .max_height(height)
            .auto_shrink([false, false])
            .scroll_source(egui::scroll_area::ScrollSource {
                drag: pan,
                ..Default::default()
            })
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
                ui.set_width(content_w);
                ui.add_space(pad);
                for (page, &size) in sizes.iter().enumerate() {
                    let (bw, bh) = rotated_dims(size, rotation);
                    let page_w = (bw * scale).max(32.0);
                    let page_h = (bh * scale).max(32.0);
                    let slot_h = label_h + page_h + gap;
                    let (slot_rect, _resp) =
                        ui.allocate_exact_size(Vec2::new(content_w, slot_h), Sense::hover());
                    let page_rect = Rect::from_min_size(
                        Pos2::new(
                            slot_rect.center().x - page_w * 0.5,
                            slot_rect.top() + label_h,
                        ),
                        Vec2::new(page_w, page_h),
                    );

                    if jump_target == Some(page) {
                        let (target_rect, align) = if page == 0 {
                            (slot_rect, Align::TOP)
                        } else {
                            (page_rect, Align::Center)
                        };
                        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
                        let (target_rect, align) = self
                            .editor
                            .target(page, page_rect, rotation)
                            .map(|r| (r, Align::Center))
                            .unwrap_or((target_rect, align));
                        ui.scroll_to_rect_animation(
                            target_rect,
                            Some(align),
                            egui::style::ScrollAnimation::none(),
                        );
                        jumped = true;
                    }

                    let clip = ui.clip_rect();
                    if clip.expand(500.0).intersects(page_rect) {
                        if label_h > 0.0 {
                            ui.painter().text(
                                Pos2::new(slot_rect.center().x, slot_rect.top() + label_h * 0.5),
                                egui::Align2::CENTER_CENTER,
                                format!("Page {}", page + 1),
                                theme::font_micro(),
                                t.text_muted,
                            );
                        }
                        let render_w = source_render_width(size, scale, ppp);
                        let key = PageKey {
                            revision: self.revision(page),
                            generation,
                            page,
                            width_px: render_w,
                            rotation,
                        };
                        let preview = self
                            .lru
                            .iter()
                            .rev()
                            .copied()
                            .filter(|old| {
                                old.page == page
                                    && old.generation == generation
                                    && old.rotation == rotation
                            })
                            .min_by_key(|old| {
                                (
                                    old.revision != key.revision,
                                    old.width_px.abs_diff(render_w),
                                )
                            });
                        if !self.cache.contains_key(&key)
                            && (!settling
                                || (preview.is_none()
                                    && clip.intersects(page_rect)
                                    && !self.pending.iter().any(|p| p.page == page)))
                            && !self.pending.contains(&key)
                            && !self.failed.contains(&key)
                        {
                            self.request_page(page, render_w);
                        }

                        ui.painter()
                            .add(t.shadow_soft().as_shape(page_rect, CornerRadius::same(2)));
                        ui.painter().rect(
                            page_rect,
                            CornerRadius::same(2),
                            t.surface_elevated,
                            t.hairline_soft(),
                            StrokeKind::Middle,
                        );
                        // Keep the last rendered page visible until its new texture arrives.
                        let texture = self.cache.get(&key).or_else(|| {
                            preview
                                .filter(|old| {
                                    old.revision == key.revision
                                        || (old.width_px == render_w && !self.failed.contains(&key))
                                })
                                .and_then(|old| self.cache.get(&old))
                        });
                        if let Some(tex) = texture {
                            let tex_id = tex.id();
                            ui.painter().image(
                                tex_id,
                                page_rect,
                                Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                            #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
                            self.editor
                                .paint(ui, page, page_rect, rotation, Some(tex_id));
                        } else if self.failed.contains(&key) {
                            ui.painter().text(
                                page_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "Unable to render this page",
                                theme::font_caption(),
                                t.text_muted,
                            );
                        } else {
                            ui.painter().text(
                                page_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                format!("Rendering page {}...", page + 1),
                                theme::font_caption(),
                                t.text_muted,
                            );
                        }
                    }

                    if !suppress_detect {
                        let clip = ui.clip_rect();
                        let center_y = clip.center().y;
                        let dist = if center_y < page_rect.top() {
                            page_rect.top() - center_y
                        } else if center_y > page_rect.bottom() {
                            center_y - page_rect.bottom()
                        } else {
                            0.0
                        };
                        if dist < best_dist - 0.01 {
                            best_dist = dist;
                            best_page = page;
                        }
                    }
                }
                ui.add_space(pad);
            });

        if let Some(target) = jump_target {
            if !jumped {
                self.scroll_to_page = Some(target);
            }
        }
        if jumped {
            self.suppress_detect_frames = 2;
        }
        if self.suppress_detect_frames > 0 {
            self.suppress_detect_frames -= 1;
        } else if !self.page_input_has_focus && best_dist < f32::MAX {
            if self.current_page != best_page {
                self.current_page = best_page;
                ui.ctx().request_repaint();
            }
            let label = (self.current_page + 1).to_string();
            if self.page_input != label {
                self.page_input = label;
            }
        }
    }

    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        allow_shortcuts: bool,
        navigation: impl FnOnce(&mut egui::Ui),
    ) {
        self.poll(ui.ctx());
        self.handle_shortcuts(ui.ctx(), allow_shortcuts);
        let ready = self.path.is_some()
            && !self.loading
            && !self.page_sizes.is_empty()
            && self.error.is_none();
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        if ready {
            self.workspace(ui, allow_shortcuts);
            return;
        }
        if ready {
            self.toolbar_ui(ui, navigation);
            #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
            if let Some(page) = self
                .editor
                .ui(ui, self.path.clone().unwrap(), allow_shortcuts)
            {
                self.jump_to_page(page);
            }
        } else {
            #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
            self.home_tabs(ui);
            ui.horizontal(navigation);
        }
        let viewer_h = ui.available_height().max(240.0);

        if self.path.is_none() {
            self.empty_state_ui(ui, viewer_h);
            return;
        }
        if self.loading {
            self.loading_ui(ui, viewer_h);
            return;
        }
        if self.page_sizes.is_empty() || self.error.is_some() {
            self.error_state_ui(ui, viewer_h);
            return;
        }

        // The pages area fills the remaining viewport so the continuous page
        // scroll stays inside the viewer without an outer scroll competing.
        let pages_h = (ui.available_height() - 4.0).max(180.0);
        let outer_w = ui.available_width();
        let sidebar_w = if self.sidebar_open { 190.0_f32 } else { 0.0 };
        let gap = if self.sidebar_open { SP_12 } else { 0.0 };
        let main_w = (outer_w - sidebar_w - gap).max(240.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            if self.sidebar_open {
                ui.allocate_ui_with_layout(
                    Vec2::new(sidebar_w, pages_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        self.sidebar_ui(ui, sidebar_w, pages_h);
                    },
                );
            }
            ui.allocate_ui_with_layout(
                Vec2::new(main_w, pages_h),
                Layout::top_down(Align::LEFT),
                |ui| {
                    self.pages_ui(ui, main_w, pages_h);
                },
            );
        });
    }
}

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
pub(crate) fn resize_edges(ctx: &egui::Context) {
    use egui::{CursorIcon as C, ResizeDirection as D};
    let Some((pos, pressed)) = ctx.input(|i| {
        let v = i.viewport();
        if v.maximized.unwrap_or(false) || v.fullscreen.unwrap_or(false) {
            return None;
        }
        Some((i.pointer.hover_pos()?, i.pointer.primary_pressed()))
    }) else {
        return;
    };
    let r = ctx.screen_rect().shrink(4.);
    let edge = match (
        pos.x < r.left(),
        pos.x > r.right(),
        pos.y < r.top(),
        pos.y > r.bottom(),
    ) {
        (true, _, true, _) => (D::NorthWest, C::ResizeNwSe),
        (_, true, _, true) => (D::SouthEast, C::ResizeNwSe),
        (true, _, _, true) => (D::SouthWest, C::ResizeNeSw),
        (_, true, true, _) => (D::NorthEast, C::ResizeNeSw),
        (true, _, _, _) => (D::West, C::ResizeHorizontal),
        (_, true, _, _) => (D::East, C::ResizeHorizontal),
        (_, _, true, _) => (D::North, C::ResizeVertical),
        (_, _, _, true) => (D::South, C::ResizeVertical),
        _ => return,
    };
    ctx.set_cursor_icon(edge.1);
    if pressed {
        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(edge.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_resolution_accounts_for_dpi_and_limits_tall_pages() {
        assert_eq!(source_render_width((800.0, 1000.0), 1.0, 1.5), 1920);
        assert_eq!(source_render_width((800.0, 1000.0), 2.0, 2.0), 3072);
        assert_eq!(source_render_width((400.0, 1600.0), 3.0, 2.0), 1024);
    }

    #[test]
    fn quantization_buckets_and_clamps() {
        assert_eq!(quantize_render_width(100.0, 1.0), 128);
        assert_eq!(quantize_render_width(800.0, 1.0), 896);
        assert_eq!(quantize_render_width(10_000.0, 2.0), MAX_RENDER_WIDTH);
    }

    #[test]
    fn rotation_swaps_dimensions_for_quarters() {
        let rp = RenderedPage {
            width: 2,
            height: 3,
            rgba: vec![255; 2 * 3 * 4],
        };
        let r90 = rotate_page(rp.clone(), 90);
        assert_eq!((r90.width, r90.height), (3, 2));
        let r180 = rotate_page(rp.clone(), 180);
        assert_eq!((r180.width, r180.height), (2, 3));
        let r270 = rotate_page(rp, 270);
        assert_eq!((r270.width, r270.height), (3, 2));
    }

    #[test]
    fn bookmarks_are_stored_and_jump_clamps_to_document_pages() {
        let mut state = ViewerState {
            page_sizes: vec![(595.0, 842.0); 3],
            total_pages: 3,
            ..Default::default()
        };
        let bookmarks = vec![
            Bookmark::new("Cover".to_string(), 1),
            Bookmark::new("Chapter 1".to_string(), 2),
            Bookmark::new("Past end".to_string(), 99),
        ];
        state.set_bookmarks(bookmarks.clone());
        assert_eq!(state.bookmarks, bookmarks);

        state.jump_to_bookmark(2);
        assert_eq!(state.current_page, 1);
        state.jump_to_bookmark(99);
        assert_eq!(state.current_page, 2);
        state.jump_to_bookmark(0);
        assert_eq!(state.current_page, 0);
    }

    #[test]
    fn clear_resets_active_document_and_bookmarks() {
        let mut state = ViewerState {
            path: Some(PathBuf::from("sample.pdf")),
            page_sizes: vec![(595.0, 842.0)],
            total_pages: 1,
            ..Default::default()
        };
        state.set_bookmarks(vec![Bookmark::new("Intro".to_string(), 1)]);
        state.clear();
        assert!(state.path().is_none());
        assert!(state.bookmarks.is_empty());
        assert_eq!(state.total_pages, 0);
    }

    #[test]
    fn rotation_moves_pixels_to_expected_corners() {
        // 2x1 image: left pixel red, right pixel blue.
        let rp = RenderedPage {
            width: 2,
            height: 1,
            rgba: vec![255, 0, 0, 255, 0, 0, 255, 255],
        };
        // 90 degrees clockwise: original left pixel ends up top-right.
        let r90 = rotate_page(rp.clone(), 90);
        assert_eq!((r90.width, r90.height), (1, 2));
        let top = &r90.rgba[0..4];
        let bottom = &r90.rgba[4..8];
        assert_eq!(top, &[255, 0, 0, 255]);
        assert_eq!(bottom, &[0, 0, 255, 255]);
        // 270 degrees: original left pixel ends up bottom-left.
        let r270 = rotate_page(rp.clone(), 270);
        assert_eq!(r270.rgba[0..4], [0, 0, 255, 255]);
        assert_eq!(r270.rgba[4..8], [255, 0, 0, 255]);
        // 180 degrees: order reverses horizontally.
        let r180 = rotate_page(rp, 180);
        assert_eq!((r180.width, r180.height), (2, 1));
        assert_eq!(r180.rgba[0..4], [0, 0, 255, 255]);
        assert_eq!(r180.rgba[4..8], [255, 0, 0, 255]);
    }

    #[test]
    fn fit_modes_and_custom_zoom_scale_consistently() {
        let mut state = ViewerState {
            page_sizes: vec![(600.0, 800.0), (600.0, 400.0)],
            zoom_mode: ZoomMode::FitWidth,
            ..Default::default()
        };
        assert!((state.compute_scale(300.0, 1000.0) - 0.5).abs() < 0.001);
        state.zoom_mode = ZoomMode::FitPage;
        // Tallest page is 800 DIPs; available height 500 bounds fit-page.
        assert!((state.compute_scale(300.0, 500.0) - 0.5).abs() < 0.001);
        assert!((state.compute_scale(300.0, 200.0) - 0.25).abs() < 0.001);
        // Rotation swaps page dimensions for fit calculations.
        state.rotation = 90;
        state.zoom_mode = ZoomMode::FitWidth;
        // Rotated widest page is 800 DIPs wide.
        assert!((state.compute_scale(400.0, 1000.0) - 0.5).abs() < 0.001);
        // Custom zoom is clamped to safe bounds.
        state.custom_zoom = 10.0;
        state.zoom_mode = ZoomMode::Custom;
        assert_eq!(state.compute_scale(400.0, 1000.0), MAX_ZOOM);
        state.zoom_mode = ZoomMode::FitWidth;
        state.last_scale = 0.5;
        state.zoom_by(ZOOM_STEP);
        assert_eq!(state.zoom_mode, ZoomMode::Custom);
        assert!((state.custom_zoom - 0.5 * ZOOM_STEP).abs() < 0.001);
    }

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    fn write_test_pdf(name: &str, page_count: usize) -> PathBuf {
        use lopdf::{dictionary, Document, Object, Stream};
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
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "rustpdf_viewer_test_{}_{}_{}.pdf",
            name,
            std::process::id(),
            unique
        ));
        doc.save(&path).expect("save temp pdf");
        path
    }

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    #[test]
    fn worker_opens_document_and_renders_page_into_cache() {
        use std::time::{Duration, Instant};
        let path = write_test_pdf("worker", 2);
        let ctx = egui::Context::default();
        let mut state = ViewerState::default();
        state.open(path.clone());

        let deadline = Instant::now() + Duration::from_secs(30);
        while (state.loading || state.page_sizes.is_empty())
            && state.error.is_none()
            && Instant::now() < deadline
        {
            state.poll(&ctx);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            state.error.is_none(),
            "viewer failed to open test PDF: {:?}",
            state.error
        );
        assert_eq!(state.total_pages, 2, "viewer should report both pages");
        assert_eq!(state.page_sizes.len(), 2);
        assert!(!state.loading);

        let render_w = quantize_render_width(300.0, 1.0);
        state.request_page(0, render_w);
        let key = PageKey {
            revision: 0,
            generation: state.generation,
            page: 0,
            width_px: render_w,
            rotation: 0,
        };
        let deadline = Instant::now() + Duration::from_secs(30);
        while !state.cache.contains_key(&key)
            && state.failed.is_empty()
            && Instant::now() < deadline
        {
            state.poll(&ctx);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            state.cache.contains_key(&key),
            "worker page render should populate cache (failed: {:?})",
            state.failed
        );
        let failed_before = state.failed.len();
        state.rotation = 90;
        state.request_page(0, render_w);
        let rotated_key = PageKey {
            revision: 0,
            generation: state.generation,
            page: 0,
            width_px: render_w,
            rotation: 90,
        };
        let deadline = Instant::now() + Duration::from_secs(30);
        while !state.cache.contains_key(&rotated_key)
            && state.failed.len() == failed_before
            && Instant::now() < deadline
        {
            state.poll(&ctx);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            state.cache.contains_key(&rotated_key),
            "rotated page render should populate cache"
        );
        // Wait for native PDF cleanup before the test process unloads Windows DLLs.
        state.job_tx.take();
        assert!(matches!(
            state.event_rx.recv_timeout(Duration::from_secs(10)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
        drop(state);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn rotated_dims_handles_quarter_turns_and_normalizes() {
        assert_eq!(rotated_dims((100.0, 200.0), 0), (100.0, 200.0));
        assert_eq!(rotated_dims((100.0, 200.0), 90), (200.0, 100.0));
        assert_eq!(rotated_dims((100.0, 200.0), 270), (200.0, 100.0));
        assert_eq!(rotated_dims((100.0, 200.0), 450), (200.0, 100.0));
        assert_eq!(rotated_dims((100.0, 200.0), 180), (100.0, 200.0));
    }
}
