use crate::icons::{self, IconKind, UiIcon};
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
const MAX_RENDER_WIDTH: u32 = 2048;
const MAX_PAGE_CACHE: usize = 6;
const MAX_THUMB_CACHE: usize = 80;
const MAX_PAGE_INFLIGHT: usize = 4;
const MAX_THUMB_INFLIGHT: usize = 3;
const THUMB_RENDER_WIDTH: u32 = 220;
const THUMB_ROW_H: f32 = 160.0;
const THUMB_DISPLAY_W: f32 = 112.0;
const THUMB_DISPLAY_H: f32 = 112.0;
const PAGE_LABEL_H: f32 = 20.0;
const PAGE_GAP: f32 = 20.0;
const PAGE_PAD: f32 = 24.0;
const MIN_ZOOM: f32 = 0.10;
const MAX_ZOOM: f32 = 4.0;
const ZOOM_STEP: f32 = 1.2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum ViewerTheme {
    Normal,
    Dark,
    Sepia,
}

impl ViewerTheme {
    fn index(self) -> usize {
        match self {
            ViewerTheme::Normal => 0,
            ViewerTheme::Dark => 1,
            ViewerTheme::Sepia => 2,
        }
    }

    fn from_index(index: usize) -> Self {
        match index {
            1 => ViewerTheme::Dark,
            2 => ViewerTheme::Sepia,
            _ => ViewerTheme::Normal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ZoomMode {
    FitWidth,
    FitPage,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct PageKey {
    generation: u64,
    page: usize,
    width_px: u32,
    rotation: u16,
    theme: ViewerTheme,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ThumbKey {
    generation: u64,
    page: usize,
    rotation: u16,
}

enum WorkerJob {
    Page {
        key: PageKey,
        page: usize,
        width_px: u32,
        rotation: u16,
        theme: ViewerTheme,
    },
    Thumb {
        key: ThumbKey,
        page: usize,
        width_px: u32,
        rotation: u16,
    },
}

enum WorkerEvent {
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

#[derive(Debug, Clone)]
pub enum ViewerAction {
    None,
    OpenFile,
    OpenPath(PathBuf),
}

pub struct ViewerState {
    generation: u64,
    path: Option<PathBuf>,
    file_size: u64,
    loading: bool,
    error: Option<String>,
    page_sizes: Vec<(f32, f32)>,
    total_pages: usize,
    zoom_mode: ZoomMode,
    custom_zoom: f32,
    last_scale: f32,
    rotation: u16,
    theme: ViewerTheme,
    current_page: usize,
    page_input: String,
    page_input_has_focus: bool,
    sidebar_open: bool,
    fullscreen: bool,
    scroll_to_page: Option<usize>,
    suppress_detect_frames: u8,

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
            generation: 0,
            path: None,
            file_size: 0,
            loading: false,
            error: None,
            page_sizes: Vec::new(),
            total_pages: 0,
            zoom_mode: ZoomMode::FitWidth,
            custom_zoom: 1.0,
            last_scale: 1.0,
            rotation: 0,
            theme: ViewerTheme::Normal,
            current_page: 0,
            page_input: "1".to_string(),
            page_input_has_focus: false,
            sidebar_open: true,
            fullscreen: false,
            scroll_to_page: None,
            suppress_detect_frames: 0,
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
    path: PathBuf,
    job_rx: Receiver<WorkerJob>,
    event_tx: Sender<WorkerEvent>,
) {
    let session = match PdfSession::open(&path) {
        Ok(session) => session,
        Err(err) => {
            let _ = event_tx.send(WorkerEvent::OpenFailed {
                generation,
                error: format!("{err:#}"),
            });
            return;
        }
    };
    let page_sizes = match session.page_sizes() {
        Ok(sizes) => sizes,
        Err(err) => {
            let _ = event_tx.send(WorkerEvent::OpenFailed {
                generation,
                error: format!("{err:#}"),
            });
            return;
        }
    };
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

    while let Ok(job) = job_rx.recv() {
        match job {
            WorkerJob::Page {
                key,
                page,
                width_px,
                rotation,
                theme,
            } => {
                let result = session
                    .render_page(page, width_px)
                    .map(|rp| {
                        let mut rp = rotate_page(rp, rotation);
                        apply_theme(&mut rp, theme);
                        rp
                    })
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
                key,
                page,
                width_px,
                rotation,
            } => {
                let result = session
                    .render_page(page, width_px)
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

fn apply_theme(rp: &mut RenderedPage, theme: ViewerTheme) {
    match theme {
        ViewerTheme::Normal => {}
        ViewerTheme::Sepia => {
            for px in rp.rgba.chunks_exact_mut(4) {
                let lum = 0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32;
                px[0] = (lum * 1.07 + 12.0).clamp(0.0, 255.0) as u8;
                px[1] = (lum * 0.94 + 6.0).clamp(0.0, 255.0) as u8;
                px[2] = (lum * 0.72).clamp(0.0, 255.0) as u8;
            }
        }
        ViewerTheme::Dark => {
            // Invert luminance while keeping chrominance so text pages become
            // dark paper with light ink and images keep roughly their hue.
            for px in rp.rgba.chunks_exact_mut(4) {
                let r = px[0] as f32;
                let g = px[1] as f32;
                let b = px[2] as f32;
                let y = 0.299 * r + 0.587 * g + 0.114 * b;
                let i = 0.596 * r - 0.274 * g - 0.322 * b;
                let q = 0.211 * r - 0.523 * g + 0.312 * b;
                let y2 = (240.0 - y * 0.86).clamp(0.0, 255.0);
                let nr = y2 + 0.956 * i + 0.621 * q;
                let ng = y2 - 0.272 * i - 0.647 * q;
                let nb = y2 - 1.106 * i + 1.703 * q;
                px[0] = nr.clamp(0.0, 255.0) as u8;
                px[1] = ng.clamp(0.0, 255.0) as u8;
                px[2] = nb.clamp(0.0, 255.0) as u8;
            }
        }
    }
}

pub(crate) fn quantize_render_width(display_w: f32, pixels_per_point: f32) -> u32 {
    let raw = (display_w * pixels_per_point).round();
    let raw = if raw.is_finite() { raw.max(1.0) } else { MIN_RENDER_WIDTH as f32 };
    let raw = raw.clamp(MIN_RENDER_WIDTH as f32, MAX_RENDER_WIDTH as f32) as u32;
    let bucket = ((raw + RENDER_WIDTH_BUCKET - 1) / RENDER_WIDTH_BUCKET) * RENDER_WIDTH_BUCKET;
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

impl ViewerState {
    pub fn is_fullscreen(&self) -> bool {
        self.fullscreen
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
        let generation = self.generation.wrapping_add(1);
        self.generation = generation;
        self.path = Some(path.clone());
        self.file_size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        self.loading = true;
        self.error = None;
        self.page_sizes.clear();
        self.total_pages = 0;
        self.zoom_mode = ZoomMode::FitWidth;
        self.custom_zoom = 1.0;
        self.last_scale = 1.0;
        self.rotation = 0;
        self.current_page = 0;
        self.page_input = "1".to_string();
        self.page_input_has_focus = false;
        self.scroll_to_page = None;
        self.suppress_detect_frames = 0;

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
            .spawn(move || viewer_worker(generation, path, job_rx, event_tx))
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
                WorkerEvent::Opened {
                    generation,
                    page_sizes,
                } if generation == self.generation => {
                    self.loading = false;
                    self.error = None;
                    self.total_pages = page_sizes.len();
                    self.page_sizes = page_sizes;
                    self.current_page = 0;
                    self.page_input = "1".to_string();
                    self.scroll_to_page = Some(0);
                    self.suppress_detect_frames = 0;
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
                                    "viewer_page_{}_{}_{}_{}_{}",
                                    key.generation, key.page, key.width_px, key.rotation, key.theme.index()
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
                                format!("viewer_thumb_{}_{}_{}", key.generation, key.page, key.rotation),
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

    fn request_page(&mut self, page: usize, width_px: u32) {
        let key = PageKey {
            generation: self.generation,
            page,
            width_px,
            rotation: self.rotation,
            theme: self.theme,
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
            key,
            page,
            width_px,
            rotation: self.rotation,
            theme: self.theme,
        };
        if tx.send(job).is_ok() {
            self.pending.insert(key);
        }
    }

    fn request_thumb(&mut self, page: usize) {
        let key = ThumbKey {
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
            let plain = !i.modifiers.ctrl && !i.modifiers.alt;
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

    fn empty_state_ui(&mut self, ui: &mut egui::Ui, height: f32, recent_files: &[PathBuf]) -> ViewerAction {
        let t = theme::tokens(ui.ctx());
        let mut action = ViewerAction::None;
        Frame::new()
            .fill(t.surface)
            .stroke(t.hairline())
            .corner_radius(CornerRadius::same(theme::RADIUS_CARD))
            .shadow(t.shadow_soft())
            .inner_margin(Margin::same(SP_24 as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(height.max(280.0));
                ui.vertical_centered(|ui| {
                    ui.add_space(SP_16);
                    let (ir, _) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
                    ui.painter().rect_filled(
                        ir,
                        CornerRadius::same(theme::RADIUS_CONTROL + 2),
                        t.accent_soft,
                    );
                    icons::paint_ui_icon(ui.painter(), ir.shrink(12.0), UiIcon::Eye, t.accent);
                    ui.add_space(SP_12);
                    ui.label(theme::type_section_title("Open a PDF to read", t));
                    ui.add_space(SP_4);
                    ui.label(theme::type_caption(
                        "Continuous scrolling, zoom, rotation, and night reading. Files stay on your device.",
                        t,
                    ));
                    ui.add_space(SP_16);
                    if ui_kit::primary_button(ui, "Open PDF", true, false).clicked() {
                        action = ViewerAction::OpenFile;
                    }
                    ui.add_space(SP_8);
                    ui.label(theme::type_muted(
                        "You can also drag and drop a PDF anywhere in this window.",
                        t,
                    ));
                });
                let existing: Vec<&PathBuf> = recent_files.iter().filter(|p| p.is_file()).take(6).collect();
                if !existing.is_empty() {
                    ui.add_space(SP_24);
                    ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                        ui.label(theme::type_caption("Recent PDFs", t));
                        ui.add_space(SP_4);
                        for p in existing {
                            let name = p
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("document.pdf");
                            if ui_kit::ghost_button(ui, name, false, true)
                                .on_hover_text(p.display().to_string())
                                .clicked()
                            {
                                action = ViewerAction::OpenPath(p.clone());
                            }
                        }
                    });
                }
            });
        action
    }

    fn error_state_ui(&mut self, ui: &mut egui::Ui, height: f32) -> ViewerAction {
        let t = theme::tokens(ui.ctx());
        let mut action = ViewerAction::None;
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
                    icons::paint_ui_icon(ui.painter(), ir.shrink(11.0), UiIcon::AlertTriangle, t.error);
                    ui.add_space(SP_12);
                    ui.label(theme::type_section_title("Couldn't open this PDF", t));
                    ui.add_space(SP_4);
                    ui.label(theme::type_caption(&fname, t));
                    ui.add_space(SP_8);
                    ui.label(theme::type_body_secondary(message, t));
                    ui.add_space(SP_16);
                    ui.horizontal(|ui| {
                        if ui_kit::primary_button(ui, "Open another PDF", true, false).clicked() {
                            action = ViewerAction::OpenFile;
                        }
                        if let Some(path) = self.path.clone() {
                            if ui_kit::secondary_button(ui, "Retry", true).clicked() {
                                action = ViewerAction::OpenPath(path);
                            }
                        }
                    });
                });
            });
        action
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
                ui.set_min_height(height.max(240.0));
                ui.vertical_centered(|ui| {
                    ui.add_space(SP_32);
                    ui.spinner();
                    ui.add_space(SP_12);
                    ui.label(theme::type_card_title(format!("Opening {fname}..."), t));
                    ui.add_space(SP_4);
                    ui.label(theme::type_caption("Reading document structure locally.", t));
                });
            });
    }

    fn toolbar_ui(&mut self, ui: &mut egui::Ui) -> bool {
        let t = theme::tokens(ui.ctx());
        let mut open_clicked = false;
        let total = self.total_pages;
        let theme_idx = self.theme.index();
        let zoom_mode = self.zoom_mode;
        let scale_pct = (self.last_scale * 100.0).round().max(1.0);
        let has_doc = self.path.is_some() && !self.loading && total > 0;

        Frame::new()
            .fill(t.surface)
            .stroke(t.hairline())
            .corner_radius(CornerRadius::same(theme::RADIUS_CARD))
            .shadow(t.shadow_soft())
            .inner_margin(Margin::same(SP_8 as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = SP_8;
                    ui.spacing_mut().item_spacing.y = SP_4;

                    if ui_kit::secondary_button_with_icon(ui, Some(UiIcon::Folder), "Open", true, false).clicked() {
                        open_clicked = true;
                    }

                    if has_doc {
                        let can_prev = self.current_page > 0;
                        if ui_kit::secondary_button(ui, "Prev", can_prev).clicked() {
                            self.jump_to_page(self.current_page.saturating_sub(1));
                        }
                        let page_resp = ui.add(
                            egui::TextEdit::singleline(&mut self.page_input)
                                .desired_width(44.0)
                                .font(theme::font_body()),
                        );
                        if page_resp.lost_focus() {
                            self.apply_page_input();
                        }
                        self.page_input_has_focus = page_resp.has_focus();
                        ui.label(theme::type_caption(format!("/ {total}"), t));
                        let can_next = self.current_page + 1 < total;
                        if ui_kit::secondary_button(ui, "Next", can_next).clicked() {
                            self.jump_to_page((self.current_page + 1).min(total.saturating_sub(1)));
                        }

                        ui.separator();

                        if ui_kit::icon_button(ui, 30.0, false, true, false, "Zoom out (-)", |p, r, c| {
                            icons::paint_ui_icon(p, r, UiIcon::ZoomOut, c);
                        })
                        .clicked()
                        {
                            self.zoom_by(1.0 / ZOOM_STEP);
                        }
                        ui.label(theme::type_caption(format!("{:.0}%", scale_pct), t));
                        if ui_kit::icon_button(ui, 30.0, false, true, false, "Zoom in (+)", |p, r, c| {
                            icons::paint_ui_icon(p, r, UiIcon::ZoomIn, c);
                        })
                        .clicked()
                        {
                            self.zoom_by(ZOOM_STEP);
                        }
                        if ui_kit::ghost_button(ui, "Fit width", zoom_mode == ZoomMode::FitWidth, true).clicked() {
                            self.zoom_mode = ZoomMode::FitWidth;
                        }
                        if ui_kit::ghost_button(ui, "Fit page", zoom_mode == ZoomMode::FitPage, true).clicked() {
                            self.zoom_mode = ZoomMode::FitPage;
                        }

                        ui.separator();

                        if ui_kit::icon_button(ui, 30.0, false, true, false, "Rotate view left", |p, r, c| {
                            icons::paint_ui_icon(p, r, UiIcon::RotateLeft, c);
                        })
                        .clicked()
                        {
                            self.rotate_by(-90);
                        }
                        if ui_kit::icon_button(ui, 30.0, false, true, false, "Rotate view right", |p, r, c| {
                            icons::paint_ui_icon(p, r, UiIcon::RotateRight, c);
                        })
                        .clicked()
                        {
                            self.rotate_by(90);
                        }

                        ui.separator();

                        let mut idx = theme_idx;
                        if ui_kit::segmented(ui, "viewer_reading_theme", &["Normal", "Dark", "Sepia"], &mut idx) {
                            self.theme = ViewerTheme::from_index(idx);
                        }

                        ui.separator();

                        if ui_kit::ghost_button(ui, "Pages", self.sidebar_open, true)
                            .on_hover_text("Toggle page thumbnails")
                            .clicked()
                        {
                            self.sidebar_open = !self.sidebar_open;
                        }
                        let fullscreen_label = if self.fullscreen { "Exit full screen" } else { "Full screen" };
                        if ui_kit::ghost_button(ui, fullscreen_label, false, true)
                            .on_hover_text("F11: toggle full screen")
                            .clicked()
                        {
                            self.toggle_fullscreen(ui.ctx());
                        }
                    }
                });
            });
        open_clicked
    }

    fn sidebar_ui(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        let t = theme::tokens(ui.ctx());
        let sizes = self.page_sizes.clone();
        let rotation = self.rotation;
        let generation = self.generation;
        let total = sizes.len();
        Frame::new()
            .fill(t.surface)
            .stroke(t.hairline())
            .corner_radius(CornerRadius::same(theme::RADIUS_CARD))
            .inner_margin(Margin::same(SP_8 as i8))
            .show(ui, |ui| {
                ui.set_width((width - 16.0).max(90.0));
                ui.set_min_height((height - 16.0).max(120.0));
                ui.set_max_height((height - 16.0).max(120.0));
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(theme::type_caption("Pages", t));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(theme::type_muted(format!("{total}"), t));
                        });
                    });
                    ui.add_space(SP_4);
                    let list_h = (height - 44.0).max(100.0);
                    egui::ScrollArea::vertical()
                        .id_salt(("viewer_sidebar_scroll", self.generation))
                        .max_height(list_h)
                        .auto_shrink([false, false])
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = SP_4;
                            for (page, &size) in sizes.iter().enumerate() {
                                let (card_rect, resp) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), THUMB_ROW_H),
                                    Sense::click(),
                                );
                                let visible = ui.clip_rect().expand(80.0).intersects(card_rect);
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
                                        Pos2::new(card_rect.center().x, card_rect.top() + 13.0),
                                        egui::Align2::CENTER_CENTER,
                                        format!("{}", page + 1),
                                        theme::font_micro(),
                                        if is_current { t.accent } else { t.text_secondary },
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
                                        Pos2::new(card_rect.center().x, card_rect.top() + 26.0 + THUMB_DISPLAY_H * 0.5),
                                        Vec2::new(tw.max(12.0), th.max(12.0)),
                                    );

                                    let key = ThumbKey {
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
                                            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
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
        let label_h = PAGE_LABEL_H;
        let gap = PAGE_GAP;
        let scroll_allowance = 18.0_f32;
        let content_w = (width - scroll_allowance).max(160.0);
        let available_w = (content_w - pad * 2.0).max(80.0);
        let available_h = (height - pad * 2.0 - label_h).max(80.0);
        let scale = self.compute_scale(available_w, available_h);
        self.last_scale = scale;

        let jump_target = self.scroll_to_page.take();
        let mut jumped = false;
        let mut best_page = self.current_page;
        let mut best_dist = f32::MAX;
        let suppress_detect = self.suppress_detect_frames > 0;

        egui::ScrollArea::vertical()
            .id_salt(("viewer_pages_scroll", generation))
            .max_height(height)
            .auto_shrink([false, false])
            .drag_to_scroll(false)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
                ui.set_width(content_w);
                for (page, &size) in sizes.iter().enumerate() {
                    let (bw, bh) = rotated_dims(size, rotation);
                    let page_w = (bw * scale).max(32.0);
                    let page_h = (bh * scale).max(32.0);
                    let slot_h = label_h + page_h + gap;
                    let (slot_rect, _resp) = ui.allocate_exact_size(
                        Vec2::new(content_w, slot_h),
                        Sense::hover(),
                    );
                    let page_rect = Rect::from_min_size(
                        Pos2::new(slot_rect.center().x - page_w * 0.5, slot_rect.top() + label_h),
                        Vec2::new(page_w, page_h),
                    );

                    if jump_target == Some(page) {
                        let align = if page == 0 { Align::TOP } else { Align::Center };
                        ui.scroll_to_rect_animation(
                            page_rect,
                            Some(align),
                            egui::style::ScrollAnimation::none(),
                        );
                        jumped = true;
                    }

                    let clip = ui.clip_rect();
                    if clip.expand(500.0).intersects(page_rect) {
                        let painter = ui.painter();
                        painter.text(
                            Pos2::new(slot_rect.center().x, slot_rect.top() + label_h * 0.5),
                            egui::Align2::CENTER_CENTER,
                            format!("Page {}", page + 1),
                            theme::font_micro(),
                            t.text_muted,
                        );

                        let render_w = quantize_render_width(page_w, ppp);
                        let key = PageKey {
                            generation,
                            page,
                            width_px: render_w,
                            rotation,
                            theme: self.theme,
                        };
                        if !self.cache.contains_key(&key)
                            && !self.pending.contains(&key)
                            && !self.failed.contains(&key)
                        {
                            self.request_page(page, render_w);
                        }

                        ui.painter().rect(
                            page_rect,
                            CornerRadius::same(2),
                            t.surface_elevated,
                            t.hairline_soft(),
                            StrokeKind::Middle,
                        );
                        if let Some(tex) = self.cache.get(&key) {
                            let tex_id = tex.id();
                            ui.painter().image(
                                tex_id,
                                page_rect,
                                Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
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
        recent_files: &[PathBuf],
        allow_shortcuts: bool,
    ) -> ViewerAction {
        self.poll(ui.ctx());
        self.handle_shortcuts(ui.ctx(), allow_shortcuts);
        let t = theme::tokens(ui.ctx());

        if !self.fullscreen {
            ui_kit::tool_header(
                ui,
                IconKind::View,
                "View PDF",
                "Read PDFs with continuous scrolling, zoom, rotation, and a page thumbnail rail.",
            );
            ui.add_space(SP_12);
        }

        let viewer_h = ui.available_height().max(240.0);

        if self.path.is_none() {
            return self.empty_state_ui(ui, viewer_h, recent_files);
        }
        if self.loading {
            self.loading_ui(ui, viewer_h);
            return ViewerAction::None;
        }
        if self.page_sizes.is_empty() || self.error.is_some() {
            return self.error_state_ui(ui, viewer_h);
        }

        if self.toolbar_ui(ui) {
            return ViewerAction::OpenFile;
        }
        ui.add_space(SP_8);

        let fname = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("document.pdf")
            .to_string();
        let info = format!(
            "{}  \u{2022}  {} page{}  \u{2022}  {}",
            fname,
            self.total_pages,
            if self.total_pages == 1 { "" } else { "s" },
            if self.file_size > 0 {
                crate::pdf_engine::format_bytes(self.file_size)
            } else {
                "\u{2014}".to_string()
            }
        );
        ui.label(theme::type_caption(info, t));
        ui.add_space(SP_8);

        // The pages area fills the remaining viewport so the continuous page
        // scroll stays inside the viewer without an outer scroll competing.
        let pages_h = (ui.available_height() - 4.0).max(180.0);
        let outer_w = ui.available_width();
        let sidebar_w = if self.sidebar_open { 154.0_f32 } else { 0.0 };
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

        ViewerAction::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn dark_theme_inverts_white_paper_and_black_ink() {
        let mut rp = RenderedPage {
            width: 2,
            height: 1,
            rgba: vec![255, 255, 255, 255, 0, 0, 0, 255],
        };
        apply_theme(&mut rp, ViewerTheme::Dark);
        assert!(rp.rgba[0] < 60);
        assert!(rp.rgba[4] > 190);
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
        let mut state = ViewerState::default();
        state.page_sizes = vec![(600.0, 800.0), (600.0, 400.0)];
        state.zoom_mode = ZoomMode::FitWidth;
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

    #[cfg(windows)]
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

    #[cfg(windows)]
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
            generation: state.generation,
            page: 0,
            width_px: render_w,
            rotation: 0,
            theme: state.theme,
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
        state.theme = ViewerTheme::Sepia;
        state.request_page(0, render_w);
        let rotated_key = PageKey {
            generation: state.generation,
            page: 0,
            width_px: render_w,
            rotation: 90,
            theme: ViewerTheme::Sepia,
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
            "rotated themed page render should populate cache"
        );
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
