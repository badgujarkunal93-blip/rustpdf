#[path = "redaction_ui.rs"]
mod redaction_ui;
use crate::icons::LibraryIcon;
use crate::icons::{self, IconKind, UiIcon};
use crate::pdf_engine::{
    self, Bookmark, CancelFlag, CompressionLevel, PageSizePreset, PageTransform, PdfCompareReport,
    PdfInfo, PdfMetadata, SortMode,
};
use crate::theme::{self, SP_12, SP_16, SP_20, SP_24, SP_28, SP_32, SP_4, SP_8};
use crate::ui_kit::{self, ToastKind};
use egui::{
    Align, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Vec2,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, OnceLock};
use std::time::{Instant, SystemTime};

const LAZY_CACHE_LIMIT: usize = 120;
const LAZY_MAX_INFLIGHT: usize = 4;

/// Flatten a tree of Bookmarks into a flat list of (title, page) tuples for editing.
fn flatten_bookmarks(bookmarks: &[Bookmark]) -> Vec<(String, u32)> {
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

/// Move either one page or the whole selected group to the hovered tile.
/// Returns the new index of the first moved page, or `None` when the drop is a no-op.
fn reorder_organize_pages(
    pages: &mut Vec<PageTransform>,
    selected: &mut HashSet<usize>,
    dragged: usize,
    target: usize,
) -> Option<usize> {
    if dragged >= pages.len() || target >= pages.len() || dragged == target {
        return None;
    }
    let mut moving: Vec<usize> = if selected.contains(&dragged) {
        selected
            .iter()
            .copied()
            .filter(|&idx| idx < pages.len())
            .collect()
    } else {
        vec![dragged]
    };
    if moving.is_empty() {
        moving.push(dragged);
    }
    moving.sort_unstable();
    if moving.contains(&target) {
        return None;
    }
    let removed_before_target = moving.iter().filter(|&&idx| idx < target).count();
    let insert_at = if target > dragged {
        target - removed_before_target + 1
    } else {
        target - removed_before_target
    };
    let moved_items: Vec<PageTransform> = moving.iter().map(|&idx| pages[idx].clone()).collect();
    for &idx in moving.iter().rev() {
        pages.remove(idx);
    }
    let insert_at = insert_at.min(pages.len());
    for (offset, item) in moved_items.into_iter().enumerate() {
        pages.insert(insert_at + offset, item);
    }
    selected.clear();
    for offset in 0..moving.len() {
        selected.insert(insert_at + offset);
    }
    Some(insert_at)
}

#[derive(Debug, Clone)]
struct CachedFileMeta {
    exists: bool,
    size_bytes: u64,
    page_count: Option<usize>,
    #[allow(dead_code)]
    modified: Option<SystemTime>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClearQueueKind {
    Merge,
    Batch,
    ImagesToPdf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tool {
    Home,
    View,
    Organize,
    Merge,
    Split,
    Compress,
    Protect,
    Unlock,
    Rotate,
    RemovePages,
    ExtractPages,
    SortPages,
    ImagesToPdf,
    ExtractImages,
    Watermark,
    PageNumbers,
    Overlay,
    Sign,
    Crop,
    PagesPerSheet,
    PageSize,
    Flatten,
    RemoveMetadata,
    EditMetadata,
    Bookmarks,
    Repair,
    Compare,
    WebOptimize,
    PdfToImages,
    PdfToText,
    Redact,
    Batch,
    Settings,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum HomeFilter {
    All,
    Favorites,
    Recent,
    Category(Category),
}

#[derive(Debug, Clone)]
enum StatusMessage {
    Idle,
    Info(String),
    Success(String),
    Error(String),
}

enum ProcessingOutcome {
    Message(Result<String, String>),
    Compare(Result<PdfCompareReport, String>),
}

struct ProcessingTask {
    label: String,
    started_at: Instant,
    rx: mpsc::Receiver<ProcessingOutcome>,
    cancel: CancelFlag,
    cancelling: bool,
    output_path: Option<PathBuf>,
}

type PreviewMessage = (
    (u64, usize, u32),
    Result<crate::pdf_preview::RenderedPage, String>,
);
type DisplayPage = (usize, i32, Option<(String, ToastKind)>, bool);
type ThumbKey = (PathBuf, Option<SystemTime>);

enum DialogTarget {
    SinglePdf,
    MergeAdd,
    ImagesAdd,
    SecondPdf,
    SignImage,
    SaveSplit,
    BurstDir,
    SaveMerge,
    SaveCompress,
    SaveOrganize(u64),
    SaveOriginal(u64),
    SaveRotate,
    SaveRemove,
    SaveExtract,
    SaveSort,
    SaveImagesToPdf,
    ExtractImagesDir,
    SaveWatermark,
    SavePageNumbers,
    SaveOverlay,
    SaveSign,
    SaveCrop,
    SaveNup,
    SavePageSize,
    SaveFlatten,
    SaveRemoveMeta,
    SaveEditMeta,
    SaveBookmarks,
    SaveProtect,
    SaveUnlock,
    SaveRepair,
    SaveWebOpt,
    WatermarkImage,
    PdfToImagesDir,
    SavePdfToText,
    SaveRedact,
    SaveSelectedPdf,
    SelectedImagesPngDir,
    SelectedImagesJpgDir,
    SaveSelectedText,
    SplitOutDir,
    BatchAdd,
    BatchOutDir,
    DefaultOutputDir,
}

enum DialogResult {
    File(DialogTarget, Option<PathBuf>),
    Files(DialogTarget, Option<Vec<PathBuf>>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SelectedExportAction {
    Pdf,
    PngImages,
    JpgImages,
    Text,
}

struct InspectTask {
    request_id: u64,
    path: PathBuf,
    rx: mpsc::Receiver<Result<PdfInfo, String>>,
}

struct PreviewTask {
    request_id: u64,
    rx: mpsc::Receiver<Result<crate::pdf_preview::PreviewBundle, String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Category {
    Organize,
    Convert,
    Security,
    Optimize,
}

impl Category {
    fn title(self) -> &'static str {
        match self {
            Category::Organize => "Organize & Split",
            Category::Convert => "Convert & Create",
            Category::Security => "Security & Sign",
            Category::Optimize => "Optimize & Edit",
        }
    }

    fn style(self, dark: bool) -> (LibraryIcon, Color32) {
        let (icon, color) = match self {
            Self::Organize => (LibraryIcon::Organize, Color32::from_rgb(96, 76, 210)),
            Self::Convert => (LibraryIcon::Convert, Color32::from_rgb(11, 128, 116)),
            Self::Optimize => (LibraryIcon::Optimize, Color32::from_rgb(190, 88, 29)),
            Self::Security => (LibraryIcon::Security, Color32::from_rgb(43, 103, 192)),
        };
        (
            icon,
            if dark {
                ui_kit::lerp_color(color, Color32::WHITE, 0.42)
            } else {
                color
            },
        )
    }
}

struct ToolCardMeta {
    tool: Tool,
    cat: Category,
    icon: IconKind,
    title: &'static str,
    desc: &'static str,
    #[allow(dead_code)]
    badge: Option<&'static str>,
}

pub(crate) fn viewer_tools() -> impl Iterator<Item = (Tool, IconKind, &'static str)> {
    ALL_TOOLS.iter().map(|m| (m.tool, m.icon, m.title))
}

const ALL_TOOLS: &[ToolCardMeta] = &[
    // Organize & Split
    ToolCardMeta {
        tool: Tool::View,
        cat: Category::Organize,
        icon: IconKind::View,
        title: "View PDF",
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        desc: "Find, highlight and edit PDF text",
        #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
        desc: "Read PDFs with continuous scroll",
        badge: Some("New"),
    },
    ToolCardMeta {
        tool: Tool::Organize,
        cat: Category::Organize,
        icon: IconKind::Organize,
        title: "Organize PDFs",
        desc: "Reorder, rotate & delete pages",
        badge: Some("Popular"),
    },
    ToolCardMeta {
        tool: Tool::Merge,
        cat: Category::Organize,
        icon: IconKind::Merge,
        title: "Merge PDF",
        desc: "Combine multiple PDFs into one",
        badge: Some("Fast"),
    },
    ToolCardMeta {
        tool: Tool::Split,
        cat: Category::Organize,
        icon: IconKind::Split,
        title: "Split PDF",
        desc: "Split by range or burst pages",
        badge: None,
    },
    ToolCardMeta {
        tool: Tool::ExtractPages,
        cat: Category::Organize,
        icon: IconKind::Extract,
        title: "Extract PDF Pages",
        desc: "Save selected pages as new PDF",
        badge: None,
    },
    ToolCardMeta {
        tool: Tool::RemovePages,
        cat: Category::Organize,
        icon: IconKind::Remove,
        title: "Remove PDF Pages",
        desc: "Delete specific page ranges",
        badge: None,
    },
    ToolCardMeta {
        tool: Tool::SortPages,
        cat: Category::Organize,
        icon: IconKind::Sort,
        title: "Sort PDF Pages",
        desc: "Reverse, odd-first, or even-first",
        badge: None,
    },
    ToolCardMeta {
        tool: Tool::Rotate,
        cat: Category::Organize,
        icon: IconKind::Rotate,
        title: "Rotate PDF Pages",
        desc: "Rotate all or selected pages",
        badge: None,
    },
    ToolCardMeta {
        tool: Tool::PagesPerSheet,
        cat: Category::Organize,
        icon: IconKind::PagesPerSheet,
        title: "Pages per Sheet",
        desc: "2-up or 4-up N-up sheet layout",
        badge: None,
    },
    // Convert & Create
    ToolCardMeta {
        tool: Tool::ImagesToPdf,
        cat: Category::Convert,
        icon: IconKind::ImagesToPdf,
        title: "Images to PDF",
        desc: "Bundle PNG, JPG & WebP to PDF",
        badge: None,
    },
    ToolCardMeta {
        tool: Tool::ExtractImages,
        cat: Category::Convert,
        icon: IconKind::ExtractImages,
        title: "Extract PDF Images",
        desc: "Export embedded images to folder",
        badge: None,
    },
    ToolCardMeta {
        tool: Tool::PdfToImages,
        cat: Category::Convert,
        icon: IconKind::PdfToImages,
        title: "PDF to Images",
        desc: "Render pages to PNG or JPG",
        badge: Some("New"),
    },
    ToolCardMeta {
        tool: Tool::PdfToText,
        cat: Category::Convert,
        icon: IconKind::PdfToText,
        title: "PDF to Text",
        desc: "Extract readable text to .txt",
        badge: Some("New"),
    },
    ToolCardMeta {
        tool: Tool::Watermark,
        cat: Category::Convert,
        icon: IconKind::Watermark,
        title: "Add Watermark",
        desc: "Text or image watermark & tiling",
        badge: None,
    },
    ToolCardMeta {
        tool: Tool::PageNumbers,
        cat: Category::Convert,
        icon: IconKind::PageNumbers,
        title: "Add Page Numbers",
        desc: "Stamp 'Page X / Y' footers",
        badge: None,
    },
    ToolCardMeta {
        tool: Tool::Overlay,
        cat: Category::Convert,
        icon: IconKind::Overlay,
        title: "PDF Overlay",
        desc: "Stamp letterhead or background PDF",
        badge: None,
    },
    // Security & Sign
    ToolCardMeta {
        tool: Tool::Sign,
        cat: Category::Security,
        icon: IconKind::Sign,
        title: "Sign PDF",
        desc: "Place signature image onto a page",
        badge: None,
    },
    ToolCardMeta {
        tool: Tool::Protect,
        cat: Category::Security,
        icon: IconKind::Protect,
        title: "Protect PDF",
        desc: "Encrypt PDF with a password",
        badge: None,
    },
    ToolCardMeta {
        tool: Tool::Unlock,
        cat: Category::Security,
        icon: IconKind::Unlock,
        title: "Unlock PDF",
        desc: "Remove password protection",
        badge: None,
    },
    ToolCardMeta {
        tool: Tool::Redact,
        cat: Category::Security,
        icon: IconKind::Redact,
        title: "Redact PDF",
        desc: "Black out areas in an image-only copy",
        badge: Some("New"),
    },
    ToolCardMeta {
        tool: Tool::Flatten,
        cat: Category::Security,
        icon: IconKind::Flatten,
        title: "Flatten PDF",
        desc: "Strip forms and annotations",
        badge: None,
    },
    ToolCardMeta {
        tool: Tool::RemoveMetadata,
        cat: Category::Security,
        icon: IconKind::RemoveMeta,
        title: "Remove Metadata",
        desc: "Wipe Author, Info & XMP tags",
        badge: None,
    },
    // Optimize & Edit
    ToolCardMeta {
        tool: Tool::Compress,
        cat: Category::Optimize,
        icon: IconKind::Compress,
        title: "Compress PDF",
        desc: "Shrink file size offline",
        badge: None,
    },
    ToolCardMeta {
        tool: Tool::WebOptimize,
        cat: Category::Optimize,
        icon: IconKind::WebOptimize,
        title: "Web Optimize PDF",
        desc: "Compress streams for fast web",
        badge: None,
    },
    ToolCardMeta {
        tool: Tool::Crop,
        cat: Category::Optimize,
        icon: IconKind::Crop,
        title: "Crop PDF",
        desc: "Trim page margins cleanly",
        badge: None,
    },
    ToolCardMeta {
        tool: Tool::Repair,
        cat: Category::Optimize,
        icon: IconKind::Repair,
        title: "Repair PDF",
        desc: "Rebuild & prune broken PDFs",
        badge: None,
    },
    ToolCardMeta {
        tool: Tool::Compare,
        cat: Category::Optimize,
        icon: IconKind::Compare,
        title: "Compare PDFs",
        desc: "Diff pages, size & metadata",
        badge: None,
    },
    ToolCardMeta {
        tool: Tool::EditMetadata,
        cat: Category::Optimize,
        icon: IconKind::EditMeta,
        title: "Edit Metadata",
        desc: "Update Title, Author & Keywords",
        badge: None,
    },
    ToolCardMeta {
        tool: Tool::Bookmarks,
        cat: Category::Optimize,
        icon: IconKind::Bookmarks,
        title: "Edit Bookmarks",
        desc: "Add or replace outline bookmarks",
        badge: None,
    },
    ToolCardMeta {
        tool: Tool::PageSize,
        cat: Category::Optimize,
        icon: IconKind::PageSize,
        title: "Change Page Size",
        desc: "Scale pages to A4 or Letter",
        badge: None,
    },
];

pub struct RustPdfApp {
    #[cfg(windows)]
    notices: crate::notices::Notices,
    active_tool: Tool,
    history_back: Vec<Tool>,
    history_forward: Vec<Tool>,
    recent_tools: Vec<Tool>,
    favorites: HashSet<Tool>,
    search_query: String,
    home_filter: HomeFilter,
    status: StatusMessage,

    processing: Option<ProcessingTask>,
    pending_dialog: Option<mpsc::Receiver<DialogResult>>,
    pending_inspect: Option<InspectTask>,
    pending_preview: Option<PreviewTask>,
    next_request_id: u64,
    active_doc_request_id: u64,
    viewer_synced_request_id: u64,
    preview_textures: Vec<egui::TextureHandle>,
    preview_total_pages: usize,
    preview_page_idx: usize,
    preview_error: Option<String>,
    preview_zoom: f32,
    lazy_preview_cache: HashMap<(u64, usize, u32), egui::TextureHandle>,
    lazy_preview_order: VecDeque<(u64, usize, u32)>,
    lazy_errors: HashMap<(u64, usize, u32), String>,
    lazy_preview_pending: HashSet<(u64, usize, u32)>,
    lazy_preview_tx: mpsc::Sender<PreviewMessage>,
    lazy_preview_rx: mpsc::Receiver<PreviewMessage>,
    file_meta_cache: HashMap<PathBuf, CachedFileMeta>,
    file_meta_pending: HashSet<PathBuf>,
    file_meta_tx: mpsc::Sender<(PathBuf, CachedFileMeta)>,
    file_meta_rx: mpsc::Receiver<(PathBuf, CachedFileMeta)>,
    pending_overwrite: Option<DialogResult>,
    pending_clear_queue: Option<ClearQueueKind>,
    last_window_size: Option<[f32; 2]>,
    window_size_dirty_at: Option<Instant>,
    last_output_path: Option<PathBuf>,
    last_used_dir: Option<PathBuf>,
    password_prompt_path: Option<PathBuf>,
    password_prompt_input: String,
    password_prompt_show: bool,
    password_prompt_error: Option<String>,
    thumb_cache: std::collections::HashMap<ThumbKey, egui::TextureHandle>,
    thumb_pending: HashSet<ThumbKey>,
    thumb_tx: mpsc::Sender<(ThumbKey, Option<crate::pdf_preview::RenderedPage>)>,
    thumb_rx: mpsc::Receiver<(ThumbKey, Option<crate::pdf_preview::RenderedPage>)>,

    // Shared single-file / multi-file inputs
    single_pdf: Option<PathBuf>,
    single_info: Option<PdfInfo>,
    merge_files: Vec<PathBuf>,
    merge_ranges: Vec<String>,
    merge_page_counts: std::collections::HashMap<PathBuf, usize>,
    merge_drag_idx: Option<usize>,

    // Split / Extract / Remove / Rotate
    page_ranges: String,
    split_burst_all: bool,
    split_mode_idx: usize, // 0=Ranges, 1=Burst, 2=EveryN, 3=BySize, 4=ByBookmarks
    split_every_n: u32,
    split_size_kb: u64,
    bulk_rotate_deg: i32,

    // Compress
    compress_level: CompressionLevel,
    compress_use_custom: bool,
    compress_quality: u8,
    compress_target_kb_enabled: bool,
    compress_target_kb: u64,
    compress_max_dim: u32,
    compress_strip_meta: bool,

    // PDF to Images
    pdf2img_format: pdf_engine::ImageExportFormat,
    pdf2img_dpi: u32,

    // Redact PDF
    redact_source_mtime: Option<SystemTime>,
    redact_rects: Vec<pdf_engine::RedactionRect>,
    redact_drag_start: Option<(u32, Pos2)>,

    // Batch workspace (Compress, Rotate, Unlock, RemoveMetadata, Watermark)
    batch_tool: Tool,
    batch_files: Vec<PathBuf>,
    batch_statuses: Vec<pdf_engine::BatchStatus>,
    batch_rx: Option<mpsc::Receiver<(usize, pdf_engine::BatchStatus)>>,
    batch_running: bool,
    batch_cancel: Option<CancelFlag>,
    batch_cancelling: bool,
    batch_out_dir: Option<PathBuf>,
    compress_est_cache: Option<(PathBuf, u8, u64)>,

    // Organize
    organize_pages: Vec<PageTransform>,
    organize_undo: Vec<Vec<PageTransform>>,
    organize_redo: Vec<Vec<PageTransform>>,
    organize_selected: HashSet<usize>,
    organize_last_anchor: Option<usize>,
    organize_drag_idx: Option<usize>,

    // Sort
    sort_mode: SortMode,

    // Images -> PDF
    img2pdf_files: Vec<PathBuf>,
    img2pdf_preset: PageSizePreset,
    img2pdf_margin: f32,

    // Watermark & Page Numbers
    wm_text: String,
    wm_image: Option<PathBuf>,
    wm_font_size: f32,
    wm_angle: f32,
    wm_opacity: f32,
    wm_color: [f32; 3],
    wm_position: pdf_engine::WatermarkPosition,
    wm_range: String,
    wm_image_scale: f32,

    pn_position: pdf_engine::PageNumberPosition,
    pn_format: pdf_engine::PageNumberFormat,
    pn_start: u32,
    pn_font_size: f32,
    pn_margin: f32,
    pn_range: String,

    // Overlay & Compare
    second_pdf: Option<PathBuf>,
    compare_report: Option<PdfCompareReport>,

    // Sign PDF
    sig_image: Option<PathBuf>,
    sig_preview: Option<preview::SignaturePreview>,
    sig_page: u32,
    sig_x_pct: f32,
    sig_y_pct: f32,
    sig_width_pt: f32,

    // Crop
    crop_top: f32,
    crop_right: f32,
    crop_bottom: f32,
    crop_left: f32,

    // Pages per sheet & Page size
    n_up: u8,
    target_page_size: PageSizePreset,

    // Security
    sec_user_pw: String,
    sec_user_pw_confirm: String,
    sec_owner_pw: String,
    sec_unlock_pw: String,
    sec_show_pw: bool,
    sec_allow_print: bool,
    sec_allow_copy: bool,
    sec_allow_edit: bool,

    // Metadata
    meta_edit: PdfMetadata,

    // Bookmarks
    bookmarks: Vec<(String, u32)>,
    new_bm_title: String,
    new_bm_page: u32,

    // Phase 3: Persistence, Settings, Shortcuts, Errors
    config: crate::config::AppConfig,
    #[cfg(windows)]
    android_download: android_download::AndroidDownload,
    show_shortcuts: bool,
    last_error_raw: Option<String>,
    parked: Vec<background::DocumentTab>,
    viewer: crate::viewer::ViewerState,
    hotkey_guard: Option<crate::windows_integration::GlobalHotkeyGuard>,
    hotkey_rx: Option<mpsc::Receiver<()>>,
    hotkey_status: Option<String>,
    pdf_assoc_registered: bool,
    pdf_assoc_message: Option<String>,
}

impl Default for RustPdfApp {
    fn default() -> Self {
        let mut favorites = HashSet::new();
        favorites.insert(Tool::Merge);
        favorites.insert(Tool::Compress);
        favorites.insert(Tool::Split);
        favorites.insert(Tool::ImagesToPdf);

        let (thumb_tx, thumb_rx) = mpsc::channel();
        let (lazy_preview_tx, lazy_preview_rx) = mpsc::channel();
        let (file_meta_tx, file_meta_rx) = mpsc::channel();
        Self {
            #[cfg(windows)]
            notices: Default::default(),
            active_tool: Tool::Home,
            history_back: Vec::new(),
            history_forward: Vec::new(),
            recent_tools: Vec::new(),
            favorites,
            search_query: String::new(),
            home_filter: HomeFilter::All,
            status: StatusMessage::Idle,
            processing: None,
            pending_dialog: None,
            pending_inspect: None,
            pending_preview: None,
            next_request_id: 0,
            active_doc_request_id: 0,
            viewer_synced_request_id: 0,
            preview_textures: Vec::new(),
            preview_total_pages: 0,
            preview_page_idx: 0,
            preview_error: None,
            preview_zoom: 1.0,
            lazy_preview_cache: HashMap::new(),
            lazy_preview_order: VecDeque::new(),
            lazy_errors: HashMap::new(),
            lazy_preview_pending: HashSet::new(),
            lazy_preview_tx,
            lazy_preview_rx,
            file_meta_cache: HashMap::new(),
            file_meta_pending: HashSet::new(),
            file_meta_tx,
            file_meta_rx,
            pending_overwrite: None,
            pending_clear_queue: None,
            last_window_size: None,
            window_size_dirty_at: None,
            last_output_path: None,
            last_used_dir: None,
            password_prompt_path: None,
            password_prompt_input: String::new(),
            password_prompt_show: false,
            password_prompt_error: None,
            thumb_cache: std::collections::HashMap::new(),
            thumb_pending: HashSet::new(),
            thumb_tx,
            thumb_rx,
            single_pdf: None,
            single_info: None,
            merge_files: Vec::new(),
            merge_ranges: Vec::new(),
            merge_page_counts: std::collections::HashMap::new(),
            merge_drag_idx: None,
            page_ranges: String::new(),
            split_burst_all: false,
            split_mode_idx: 0,
            split_every_n: 2,
            split_size_kb: 1024,
            bulk_rotate_deg: 90,
            compress_level: CompressionLevel::Medium,
            compress_use_custom: false,
            compress_quality: 75,
            compress_target_kb_enabled: false,
            compress_target_kb: 500,
            compress_max_dim: 1600,
            compress_strip_meta: false,
            pdf2img_format: pdf_engine::ImageExportFormat::Png,
            pdf2img_dpi: 150,
            redact_source_mtime: None,
            redact_rects: Vec::new(),
            redact_drag_start: None,
            batch_tool: Tool::Compress,
            batch_files: Vec::new(),
            batch_statuses: Vec::new(),
            batch_rx: None,
            batch_running: false,
            batch_cancel: None,
            batch_cancelling: false,
            batch_out_dir: None,
            compress_est_cache: None,
            organize_pages: Vec::new(),
            organize_undo: Vec::new(),
            organize_redo: Vec::new(),
            organize_selected: HashSet::new(),
            organize_last_anchor: None,
            organize_drag_idx: None,
            sort_mode: SortMode::Reverse,
            img2pdf_files: Vec::new(),
            img2pdf_preset: PageSizePreset::A4,
            img2pdf_margin: 24.0,
            wm_text: "CONFIDENTIAL".to_string(),
            wm_image: None,
            wm_font_size: 48.0,
            wm_angle: 35.0,
            wm_opacity: 0.25,
            wm_color: [0.45, 0.45, 0.45],
            wm_position: pdf_engine::WatermarkPosition::Center,
            wm_range: String::new(),
            wm_image_scale: 0.28,
            pn_position: pdf_engine::PageNumberPosition::BottomCenter,
            pn_format: pdf_engine::PageNumberFormat::OfTotal,
            pn_start: 1,
            pn_font_size: 10.0,
            pn_margin: 22.0,
            pn_range: String::new(),
            second_pdf: None,
            compare_report: None,
            sig_image: None,
            sig_preview: None,
            sig_page: 1,
            sig_x_pct: 0.72,
            sig_y_pct: 0.14,
            sig_width_pt: 140.0,
            crop_top: 20.0,
            crop_right: 20.0,
            crop_bottom: 20.0,
            crop_left: 20.0,
            n_up: 2,
            target_page_size: PageSizePreset::A4,
            sec_user_pw: String::new(),
            sec_user_pw_confirm: String::new(),
            sec_owner_pw: String::new(),
            sec_unlock_pw: String::new(),
            sec_show_pw: false,
            sec_allow_print: true,
            sec_allow_copy: true,
            sec_allow_edit: false,
            meta_edit: PdfMetadata::default(),
            bookmarks: vec![("Cover".to_string(), 1)],
            new_bm_title: String::new(),
            new_bm_page: 1,
            config: crate::config::AppConfig::default(),
            #[cfg(windows)]
            android_download: Default::default(),
            show_shortcuts: false,
            last_error_raw: None,
            parked: Vec::new(),
            viewer: crate::viewer::ViewerState::default(),
            hotkey_guard: None,
            hotkey_rx: None,
            hotkey_status: None,
            pdf_assoc_registered: false,
            pdf_assoc_message: None,
        }
    }
}

#[cfg(windows)]
mod android_download;
mod background;
mod batch;
mod compression;
mod conversion;
#[path = "dialogs.rs"]
mod dialogs;
mod dispatch;
mod document;
mod home;
mod merge_split;
mod organize;
mod pages;
mod preview;
mod security;
mod settings;
mod shell;
mod stamps;
mod validation;

impl RustPdfApp {
    fn tool_key(tool: Tool) -> Option<&'static str> {
        Some(match tool {
            Tool::View => "View",
            Tool::Organize => "Organize",
            Tool::Merge => "Merge",
            Tool::Split => "Split",
            Tool::Compress => "Compress",
            Tool::Protect => "Protect",
            Tool::Unlock => "Unlock",
            Tool::Rotate => "Rotate",
            Tool::RemovePages => "RemovePages",
            Tool::ExtractPages => "ExtractPages",
            Tool::SortPages => "SortPages",
            Tool::ImagesToPdf => "ImagesToPdf",
            Tool::ExtractImages => "ExtractImages",
            Tool::Watermark => "Watermark",
            Tool::PageNumbers => "PageNumbers",
            Tool::Overlay => "Overlay",
            Tool::Sign => "Sign",
            Tool::Crop => "Crop",
            Tool::PagesPerSheet => "PagesPerSheet",
            Tool::PageSize => "PageSize",
            Tool::Flatten => "Flatten",
            Tool::RemoveMetadata => "RemoveMetadata",
            Tool::EditMetadata => "EditMetadata",
            Tool::Bookmarks => "Bookmarks",
            Tool::Repair => "Repair",
            Tool::Compare => "Compare",
            Tool::WebOptimize => "WebOptimize",
            Tool::PdfToImages => "PdfToImages",
            Tool::PdfToText => "PdfToText",
            Tool::Redact => "Redact",
            Tool::Batch => "Batch",
            Tool::Home | Tool::Settings => return None,
        })
    }

    fn tool_from_key(key: &str) -> Option<Tool> {
        match key {
            "View" => Some(Tool::View),
            "Organize" => Some(Tool::Organize),
            "Merge" => Some(Tool::Merge),
            "Split" => Some(Tool::Split),
            "Compress" => Some(Tool::Compress),
            "Protect" => Some(Tool::Protect),
            "Unlock" => Some(Tool::Unlock),
            "Rotate" => Some(Tool::Rotate),
            "RemovePages" => Some(Tool::RemovePages),
            "ExtractPages" => Some(Tool::ExtractPages),
            "SortPages" => Some(Tool::SortPages),
            "ImagesToPdf" => Some(Tool::ImagesToPdf),
            "ExtractImages" => Some(Tool::ExtractImages),
            "Watermark" => Some(Tool::Watermark),
            "PageNumbers" => Some(Tool::PageNumbers),
            "Overlay" => Some(Tool::Overlay),
            "Sign" => Some(Tool::Sign),
            "Crop" => Some(Tool::Crop),
            "PagesPerSheet" => Some(Tool::PagesPerSheet),
            "PageSize" => Some(Tool::PageSize),
            "Flatten" => Some(Tool::Flatten),
            "RemoveMetadata" => Some(Tool::RemoveMetadata),
            "EditMetadata" => Some(Tool::EditMetadata),
            "Bookmarks" => Some(Tool::Bookmarks),
            "Repair" => Some(Tool::Repair),
            "Compare" => Some(Tool::Compare),
            "WebOptimize" => Some(Tool::WebOptimize),
            "PdfToImages" => Some(Tool::PdfToImages),
            "PdfToText" => Some(Tool::PdfToText),
            "Redact" => Some(Tool::Redact),
            "Batch" => Some(Tool::Batch),
            _ => None,
        }
    }

    fn save_settings(&mut self) {
        if let Err(err) = self.config.save() {
            self.status = StatusMessage::Error(format!("Could not save settings. {err:#}"));
        }
    }

    fn sync_config_collections(&mut self) {
        self.config.favorites = ALL_TOOLS
            .iter()
            .filter(|m| self.favorites.contains(&m.tool))
            .filter_map(|m| Self::tool_key(m.tool).map(str::to_owned))
            .collect();
        self.config.recent_tools = self
            .recent_tools
            .iter()
            .filter_map(|&t| Self::tool_key(t).map(str::to_owned))
            .collect();
    }

    fn note_used_dir(&mut self, path: &Path) {
        let dir = if path.is_dir() {
            Some(path.to_path_buf())
        } else {
            path.parent().map(|p| p.to_path_buf())
        };
        if let Some(d) = dir {
            if self.last_used_dir.as_ref() != Some(&d) {
                self.last_used_dir = Some(d.clone());
                self.config.last_used_dir = Some(d);
                self.save_settings();
            }
        }
    }

    fn request_file_meta(&mut self, path: &Path, inspect_pages: bool) {
        if self.single_pdf.as_deref() == Some(path) && self.pending_inspect.is_some() {
            return;
        }
        if self.file_meta_cache.contains_key(path) || self.file_meta_pending.contains(path) {
            return;
        }
        let pb = path.to_path_buf();
        self.file_meta_pending.insert(pb.clone());
        let tx = self.file_meta_tx.clone();
        let key = pb.clone();
        Self::spawn_preview(
            tx,
            key,
            CachedFileMeta {
                exists: false,
                size_bytes: 0,
                page_count: None,
                modified: None,
            },
            move || match std::fs::metadata(&pb) {
                Ok(m) if m.is_file() => {
                    let page_count = if inspect_pages
                        && pb
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|e| e.eq_ignore_ascii_case("pdf"))
                            .unwrap_or(false)
                    {
                        pdf_engine::inspect_pdf(&pb).ok().map(|i| i.page_count)
                    } else {
                        None
                    };
                    CachedFileMeta {
                        exists: true,
                        size_bytes: m.len(),
                        page_count,
                        modified: m.modified().ok(),
                    }
                }
                _ => CachedFileMeta {
                    exists: false,
                    size_bytes: 0,
                    page_count: None,
                    modified: None,
                },
            },
        );
    }

    fn request_lazy_page(&mut self, page_idx: usize, width_px: u32) -> Option<egui::TextureId> {
        let doc_id = self.active_doc_request_id;
        let key = (doc_id, page_idx, width_px);
        if let Some(tex) = self.lazy_preview_cache.get(&key) {
            return Some(tex.id());
        }
        if !self.lazy_errors.contains_key(&key)
            && self.lazy_preview_pending.len() < LAZY_MAX_INFLIGHT
            && !self.lazy_preview_pending.contains(&key)
        {
            if let Some(pdf_path) = self.single_pdf.clone() {
                self.lazy_preview_pending.insert(key);
                let tx = self.lazy_preview_tx.clone();
                Self::spawn_preview(tx, key, Err("Preview worker stopped.".into()), move || {
                    crate::pdf_preview::render_single_pdf_page(&pdf_path, page_idx, width_px)
                        .map_err(|err| err.to_string())
                });
            }
        }
        // Fallback to any already-cached texture for this page index (different width)
        self.lazy_preview_cache
            .iter()
            .find(|((d, p, _), _)| *d == doc_id && *p == page_idx)
            .map(|(_, tex)| tex.id())
    }

    fn lazy_page_tex(&self, page_idx: usize, preferred_width: u32) -> Option<&egui::TextureHandle> {
        let doc_id = self.active_doc_request_id;
        if let Some(tex) = self
            .lazy_preview_cache
            .get(&(doc_id, page_idx, preferred_width))
        {
            return Some(tex);
        }
        self.lazy_preview_cache
            .iter()
            .find(|((d, p, _), _)| *d == doc_id && *p == page_idx)
            .map(|(_, tex)| tex)
    }

    fn current_thumb_width(&self) -> u32 {
        self.config.preview_quality.thumb_width_px()
    }

    fn current_preview_max_width(&self) -> u32 {
        self.config.preview_quality.max_width_px()
    }

    pub fn new(cc: &eframe::CreationContext<'_>, cfg: crate::config::AppConfig) -> Self {
        crate::theme::install_fonts(&cc.egui_ctx);
        let mut app = Self::default();
        let system_dark = cc
            .egui_ctx
            .system_theme()
            .map(|t| t == egui::Theme::Dark)
            .unwrap_or(false);
        crate::theme::apply_studio_theme(&cc.egui_ctx, cfg.theme_mode.resolve_dark(system_dark));
        if !cfg.favorites.is_empty() {
            app.favorites = cfg
                .favorites
                .iter()
                .filter_map(|k| Self::tool_from_key(k))
                .collect();
        }
        app.recent_tools = cfg
            .recent_tools
            .iter()
            .filter_map(|k| Self::tool_from_key(k))
            .collect();
        app.last_used_dir = cfg
            .last_used_dir
            .clone()
            .or_else(|| cfg.default_output_dir.clone());
        app.batch_out_dir = cfg
            .default_output_dir
            .clone()
            .or_else(|| cfg.last_used_dir.clone());
        app.config = cfg;
        app.pdf_assoc_registered = crate::windows_integration::is_registered_pdf_handler();
        if app.config.quick_open_hotkey != crate::config::QuickOpenHotkey::Off {
            app.apply_global_hotkey(&cc.egui_ctx, app.config.quick_open_hotkey);
        }
        app
    }

    fn apply_global_hotkey(&mut self, ctx: &egui::Context, hotkey: crate::config::QuickOpenHotkey) {
        self.hotkey_guard = None;
        self.hotkey_rx = None;
        self.hotkey_status = None;
        if hotkey == crate::config::QuickOpenHotkey::Off {
            return;
        }
        match crate::windows_integration::GlobalHotkeyGuard::start(hotkey, ctx.clone()) {
            Ok((guard, rx)) => {
                self.hotkey_guard = Some(guard);
                self.hotkey_rx = Some(rx);
                self.hotkey_status = Some(format!(
                    "Listening for {} system-wide while RustPDF is running.",
                    hotkey.label()
                ));
            }
            Err(err) => {
                self.hotkey_status = Some(err.to_string());
            }
        }
    }

    pub fn open_cli_pdf(&mut self, path: PathBuf) {
        self.record_recent_file(&path);
        self.navigate_to(Tool::Organize);
        self.load_single_pdf(path);
    }

    pub fn open_cli_pdf_in_viewer(&mut self, path: PathBuf) {
        self.record_recent_file(&path);
        self.navigate_to(Tool::View);
        self.load_single_pdf(path);
    }

    fn record_recent_file(&mut self, path: &Path) {
        let pb = path.to_path_buf();
        self.config.recent_files.retain(|p| p != &pb);
        self.config.recent_files.insert(0, pb);
        self.config.recent_files.truncate(10);
        self.save_settings();
    }

    #[allow(dead_code)]
    pub(crate) fn new_for_test() -> Self {
        Self::default()
    }

    // Detached Rayon jobs must return a result even when a decoder panics.
    // Otherwise the process may abort or a pending key may never be cleared.
    fn spawn_preview<K, T, F>(tx: mpsc::Sender<(K, T)>, key: K, fallback: T, work: F)
    where
        K: Send + 'static,
        T: Send + 'static,
        F: FnOnce() -> T + Send + std::panic::UnwindSafe + 'static,
    {
        static POOL: OnceLock<rayon::ThreadPool> = OnceLock::new();
        if POOL.get().is_none() {
            // A temporary OS thread limit should not disable previews permanently.
            if let Ok(pool) = rayon::ThreadPoolBuilder::new()
                .num_threads(4)
                .thread_name(|i| format!("rustpdf-thumb-{i}"))
                .build()
            {
                let _ = POOL.set(pool);
            }
        }
        if let Some(pool) = POOL.get() {
            pool.spawn(move || {
                let result = std::panic::catch_unwind(work).unwrap_or(fallback);
                let _ = tx.send((key, result));
            });
        } else {
            let _ = tx.send((key, fallback));
        }
    }

    fn file_mtime(path: &Path) -> Option<SystemTime> {
        std::fs::metadata(path).and_then(|m| m.modified()).ok()
    }

    fn ensure_pdf_extension(mut path: PathBuf) -> PathBuf {
        let has_pdf = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("pdf"))
            .unwrap_or(false);
        if !has_pdf {
            let mut name = path.file_name().unwrap_or_default().to_os_string();
            name.push(".pdf");
            path.set_file_name(name);
        }
        path
    }

    fn canonical_like(path: &Path) -> PathBuf {
        if let Ok(c) = std::fs::canonicalize(path) {
            return c;
        }
        if let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
            let norm_parent = if parent.as_os_str().is_empty() {
                std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
            } else {
                std::fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf())
            };
            return norm_parent.join(name);
        }
        path.to_path_buf()
    }

    pub(crate) fn paths_match(a: &Path, b: &Path) -> bool {
        let ca = Self::canonical_like(a);
        let cb = Self::canonical_like(b);
        let sa = ca.to_string_lossy();
        let sb = cb.to_string_lossy();
        let sa_clean = sa.strip_prefix(r"\\?\").unwrap_or(&sa);
        let sb_clean = sb.strip_prefix(r"\\?\").unwrap_or(&sb);
        #[cfg(windows)]
        {
            sa_clean.eq_ignore_ascii_case(sb_clean)
        }
        #[cfg(not(windows))]
        {
            sa_clean == sb_clean
        }
    }

    fn check_readable_image_header(path: &Path) -> Result<(), String> {
        let reader = image::ImageReader::open(path)
            .map_err(|e| format!("Failed to open image '{}': {}", path.display(), e))?
            .with_guessed_format()
            .map_err(|e| {
                format!(
                    "Failed to detect image format for '{}': {}",
                    path.display(),
                    e
                )
            })?;
        let (w, h) = reader
            .into_dimensions()
            .map_err(|e| format!("Invalid or unreadable image '{}': {}", path.display(), e))?;
        if w == 0 || h == 0 {
            return Err(format!(
                "Image '{}' has invalid 0x0 dimensions.",
                path.display()
            ));
        }
        Ok(())
    }

    fn selected_page_transforms(&self) -> Vec<PageTransform> {
        let mut indices: Vec<usize> = self
            .organize_selected
            .iter()
            .copied()
            .filter(|&idx| idx < self.organize_pages.len())
            .collect();
        indices.sort_unstable();
        indices
            .into_iter()
            .map(|idx| self.organize_pages[idx].clone())
            .collect()
    }

    fn start_selected_export(&mut self, action: SelectedExportAction) {
        if self.processing.is_some() || self.pending_dialog.is_some() {
            return;
        }
        if self.single_pdf.is_none() {
            self.status = StatusMessage::Error("Open a PDF before exporting pages.".into());
            return;
        }
        if self.organize_selected.is_empty() {
            self.status = StatusMessage::Error("Select one or more pages to export first.".into());
            return;
        }
        match action {
            SelectedExportAction::Pdf => {
                self.save_pdf_dialog(DialogTarget::SaveSelectedPdf, "selected.pdf");
            }
            SelectedExportAction::PngImages => {
                self.pick_folder_dialog(DialogTarget::SelectedImagesPngDir);
            }
            SelectedExportAction::JpgImages => {
                self.pick_folder_dialog(DialogTarget::SelectedImagesJpgDir);
            }
            SelectedExportAction::Text => {
                let default_name = self
                    .single_pdf
                    .as_ref()
                    .and_then(|p| p.file_stem())
                    .and_then(|s| s.to_str())
                    .map(|s| format!("{}_selected.txt", s))
                    .unwrap_or_else(|| "selected-pages.txt".to_string());
                let initial = self.last_used_dir.clone();
                self.open_dialog(move || {
                    let mut d = rfd::FileDialog::new()
                        .set_title("Export Selected Pages as Text")
                        .set_file_name(&default_name)
                        .add_filter("Text File", &["txt"]);
                    if let Some(dir) = initial {
                        d = d.set_directory(dir);
                    }
                    DialogResult::File(DialogTarget::SaveSelectedText, d.save_file())
                });
            }
        }
    }

    fn trigger_active_tool_save(&mut self) {
        let tool = self.active_tool;
        if self.processing.is_some() || self.pending_overwrite.is_some() {
            return;
        }
        if matches!(tool, Tool::Home | Tool::Settings | Tool::View | Tool::Batch) {
            if tool == Tool::Batch && !self.batch_files.is_empty() && !self.batch_running {
                if let Some(dir) = self.batch_out_dir.clone() {
                    self.start_batch_job(dir);
                } else {
                    self.pick_folder_dialog(DialogTarget::BatchOutDir);
                }
            }
            return;
        }
        if let Err(err) = self.validate_for_save(tool) {
            self.status = StatusMessage::Error(err);
            return;
        }
        match tool {
            Tool::Organize => {
                if let Some(path) = self.single_pdf.clone() {
                    self.handle_dialog_result(DialogResult::File(
                        DialogTarget::SaveOriginal(self.active_doc_request_id),
                        Some(path),
                    ));
                }
            }
            Tool::Merge => self.save_pdf_dialog(DialogTarget::SaveMerge, "merged.pdf"),
            Tool::Split => {
                if self.split_mode_idx == 0 {
                    self.save_pdf_dialog(DialogTarget::SaveSplit, "split.pdf");
                } else if self.split_mode_idx == 1 {
                    self.pick_folder_dialog(DialogTarget::BurstDir);
                } else {
                    self.pick_folder_dialog(DialogTarget::SplitOutDir);
                }
            }
            Tool::Compress => self.save_pdf_dialog(DialogTarget::SaveCompress, "compressed.pdf"),
            Tool::Rotate => self.save_pdf_dialog(DialogTarget::SaveRotate, "rotated.pdf"),
            Tool::RemovePages => self.save_pdf_dialog(DialogTarget::SaveRemove, "trimmed.pdf"),
            Tool::ExtractPages => self.save_pdf_dialog(DialogTarget::SaveExtract, "extracted.pdf"),
            Tool::SortPages => self.save_pdf_dialog(DialogTarget::SaveSort, "sorted.pdf"),
            Tool::ImagesToPdf => self.save_pdf_dialog(DialogTarget::SaveImagesToPdf, "images.pdf"),
            Tool::ExtractImages => self.pick_folder_dialog(DialogTarget::ExtractImagesDir),
            Tool::Watermark => self.save_pdf_dialog(DialogTarget::SaveWatermark, "watermarked.pdf"),
            Tool::PageNumbers => {
                self.save_pdf_dialog(DialogTarget::SavePageNumbers, "numbered.pdf")
            }
            Tool::Overlay => self.save_pdf_dialog(DialogTarget::SaveOverlay, "overlaid.pdf"),
            Tool::Sign => self.save_pdf_dialog(DialogTarget::SaveSign, "signed.pdf"),
            Tool::Crop => self.save_pdf_dialog(DialogTarget::SaveCrop, "cropped.pdf"),
            Tool::PagesPerSheet => self.save_pdf_dialog(DialogTarget::SaveNup, "nup.pdf"),
            Tool::PageSize => self.save_pdf_dialog(DialogTarget::SavePageSize, "resized.pdf"),
            Tool::Flatten => self.save_pdf_dialog(DialogTarget::SaveFlatten, "flattened.pdf"),
            Tool::RemoveMetadata => self.save_pdf_dialog(DialogTarget::SaveRemoveMeta, "clean.pdf"),
            Tool::EditMetadata => self.save_pdf_dialog(DialogTarget::SaveEditMeta, "edited.pdf"),
            Tool::Bookmarks => self.save_pdf_dialog(DialogTarget::SaveBookmarks, "bookmarked.pdf"),
            Tool::Protect => self.save_pdf_dialog(DialogTarget::SaveProtect, "protected.pdf"),
            Tool::Unlock => self.save_pdf_dialog(DialogTarget::SaveUnlock, "unlocked.pdf"),
            Tool::Repair => self.save_pdf_dialog(DialogTarget::SaveRepair, "repaired.pdf"),
            Tool::Compare => {
                if let (Some(a), Some(b)) = (self.single_pdf.clone(), self.second_pdf.clone()) {
                    self.run_compare_async(a, b);
                }
            }
            Tool::WebOptimize => self.save_pdf_dialog(DialogTarget::SaveWebOpt, "webopt.pdf"),
            Tool::PdfToImages => self.pick_folder_dialog(DialogTarget::PdfToImagesDir),
            Tool::PdfToText => {
                let default_name = self
                    .single_pdf
                    .as_ref()
                    .and_then(|p| p.file_stem())
                    .and_then(|s| s.to_str())
                    .map(|s| format!("{}_text.txt", s))
                    .unwrap_or_else(|| "extracted.txt".to_string());
                let initial = self.last_used_dir.clone();
                self.open_dialog(move || {
                    let mut d = rfd::FileDialog::new()
                        .set_title("Save Extracted Text")
                        .set_file_name(&default_name)
                        .add_filter("Text File", &["txt"]);
                    if let Some(dir) = initial {
                        d = d.set_directory(dir);
                    }
                    DialogResult::File(DialogTarget::SavePdfToText, d.save_file())
                });
            }
            Tool::Redact => self.save_pdf_dialog(DialogTarget::SaveRedact, "redacted.pdf"),
            Tool::Home | Tool::Settings | Tool::View | Tool::Batch => {}
        }
    }

    pub(crate) fn navigate_to(&mut self, tool: Tool) {
        if self.active_tool != tool {
            if self.active_tool == Tool::View && tool != Tool::Home && !self.viewer.confirm_leave()
            {
                return;
            }
            self.history_back.push(self.active_tool);
            self.history_forward.clear();
            self.active_tool = tool;
            self.status = StatusMessage::Idle;
            self.last_output_path = None;
            if tool == Tool::RemovePages {
                if let Some(ref info) = self.single_info {
                    let all_expr = format!("1-{}", info.page_count.max(1));
                    if self.page_ranges.trim() == all_expr {
                        self.page_ranges.clear();
                    }
                }
            }
            if tool != Tool::Home && tool != Tool::Settings {
                self.recent_tools.retain(|&t| t != tool);
                self.recent_tools.insert(0, tool);
                self.recent_tools.truncate(12);
                self.sync_config_collections();
                self.save_settings();
            }
        }
    }

    pub(crate) fn go_back(&mut self) {
        if self.active_tool == Tool::View
            && self.history_back.last().is_some_and(|t| *t != Tool::Home)
            && !self.viewer.confirm_leave()
        {
            return;
        }
        if let Some(prev) = self.history_back.pop() {
            self.history_forward.push(self.active_tool);
            self.active_tool = prev;
            self.status = StatusMessage::Idle;
            self.last_output_path = None;
        }
    }

    pub(crate) fn go_forward(&mut self) {
        if self.active_tool == Tool::View
            && self
                .history_forward
                .last()
                .is_some_and(|t| *t != Tool::Home)
            && !self.viewer.confirm_leave()
        {
            return;
        }
        if let Some(next) = self.history_forward.pop() {
            self.history_back.push(self.active_tool);
            self.active_tool = next;
            self.status = StatusMessage::Idle;
            self.last_output_path = None;
        }
    }

    pub(crate) fn ingest_paths(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let pdfs: Vec<PathBuf> = paths
            .iter()
            .filter(|p| {
                !p.is_dir()
                    && p.extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case("pdf"))
                        .unwrap_or(false)
            })
            .cloned()
            .collect();
        let imgs: Vec<PathBuf> = paths
            .iter()
            .filter(|p| {
                !p.is_dir()
                    && p.extension()
                        .and_then(|e| e.to_str())
                        .map(|e| {
                            matches!(
                                e.to_ascii_lowercase().as_str(),
                                "png" | "jpg" | "jpeg" | "webp" | "bmp"
                            )
                        })
                        .unwrap_or(false)
            })
            .cloned()
            .collect();

        match self.active_tool {
            Tool::Home => {
                if pdfs.len() > 1 {
                    for p in &pdfs {
                        self.request_file_meta(p, true);
                        self.merge_files.push(p.clone());
                        self.merge_ranges.push(String::new());
                    }
                    self.navigate_to(Tool::Merge);
                } else if let Some(p) = pdfs.into_iter().next() {
                    self.navigate_to(Tool::View);
                    self.load_single_pdf(p);
                } else if !imgs.is_empty() {
                    for p in &imgs {
                        self.request_file_meta(p, false);
                    }
                    self.img2pdf_files.extend(imgs);
                    self.navigate_to(Tool::ImagesToPdf);
                } else {
                    self.last_output_path = None;
                    self.status = StatusMessage::Error(
                        "Unsupported file type. Drop PDF or PNG/JPG/WebP/BMP image files.".into(),
                    );
                }
            }
            Tool::Merge => {
                if pdfs.is_empty() {
                    self.last_output_path = None;
                    self.status = StatusMessage::Error("Merge PDF only accepts .pdf files.".into());
                } else {
                    for p in pdfs {
                        self.request_file_meta(&p, true);
                        self.merge_files.push(p);
                        self.merge_ranges.push(String::new());
                    }
                }
            }
            Tool::Batch => {
                if pdfs.is_empty() {
                    self.last_output_path = None;
                    self.status =
                        StatusMessage::Error("Batch processing only accepts .pdf files.".into());
                } else {
                    for p in pdfs {
                        self.request_file_meta(&p, true);
                        self.batch_files.push(p);
                        self.batch_statuses.push(pdf_engine::BatchStatus::Pending);
                    }
                }
            }
            Tool::ImagesToPdf => {
                if imgs.is_empty() {
                    self.last_output_path = None;
                    self.status = StatusMessage::Error(
                        "Images to PDF only accepts PNG, JPG, WebP, or BMP image files.".into(),
                    );
                } else {
                    for p in &imgs {
                        self.request_file_meta(p, false);
                    }
                    self.img2pdf_files.extend(imgs);
                }
            }
            Tool::Sign => {
                if let Some(img) = imgs.into_iter().next() {
                    self.sig_preview = None;
                    self.sig_image = Some(img);
                } else if let Some(p) = pdfs.into_iter().next() {
                    self.load_single_pdf(p);
                } else {
                    self.last_output_path = None;
                    self.status = StatusMessage::Error(
                        "Sign PDF accepts a .pdf document or a PNG/JPG/WebP/BMP signature image."
                            .into(),
                    );
                }
            }
            Tool::View => {
                if !pdfs.is_empty() {
                    for path in pdfs {
                        self.load_single_pdf(path);
                        self.sync_viewer_with_active_pdf();
                    }
                } else {
                    self.last_output_path = None;
                    self.status = StatusMessage::Error("View PDF only accepts a .pdf file.".into());
                }
            }
            Tool::Overlay | Tool::Compare => {
                if pdfs.len() >= 2 {
                    self.load_single_pdf(pdfs[0].clone());
                    self.second_pdf = Some(pdfs[1].clone());
                } else if let Some(p) = pdfs.into_iter().next() {
                    if self.single_pdf.is_none() {
                        self.load_single_pdf(p);
                    } else {
                        self.second_pdf = Some(p);
                        self.compare_report = None;
                    }
                } else {
                    self.last_output_path = None;
                    self.status = StatusMessage::Error("This tool only accepts .pdf files.".into());
                }
            }
            _ => {
                if let Some(p) = pdfs.into_iter().next() {
                    self.load_single_pdf(p);
                } else {
                    self.last_output_path = None;
                    self.status = StatusMessage::Error("This tool only accepts .pdf files.".into());
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // M3 -> M4 crate-internal inspection & state-driver test seams
    // -----------------------------------------------------------------------
    #[allow(dead_code)]
    pub(crate) fn active_tool(&self) -> Tool {
        self.active_tool
    }

    #[allow(dead_code)]
    pub(crate) fn history_back(&self) -> &[Tool] {
        &self.history_back
    }

    #[allow(dead_code)]
    pub(crate) fn history_forward(&self) -> &[Tool] {
        &self.history_forward
    }

    #[allow(dead_code)]
    pub(crate) fn status_error(&self) -> Option<&str> {
        match &self.status {
            StatusMessage::Error(e) => Some(e.as_str()),
            _ => None,
        }
    }

    #[allow(dead_code)]
    pub(crate) fn status_success(&self) -> Option<&str> {
        match &self.status {
            StatusMessage::Success(s) => Some(s.as_str()),
            _ => None,
        }
    }

    #[allow(dead_code)]
    pub(crate) fn single_pdf(&self) -> Option<&PathBuf> {
        self.single_pdf.as_ref()
    }

    #[allow(dead_code)]
    pub(crate) fn single_info(&self) -> Option<&PdfInfo> {
        self.single_info.as_ref()
    }

    #[allow(dead_code)]
    pub(crate) fn viewer_path(&self) -> Option<&std::path::Path> {
        self.viewer.path()
    }

    #[allow(dead_code)]
    pub(crate) fn viewer_bookmarks(&self) -> &[Bookmark] {
        self.viewer.bookmarks()
    }

    #[allow(dead_code)]
    pub(crate) fn merge_files(&self) -> &[PathBuf] {
        &self.merge_files
    }

    #[allow(dead_code)]
    pub(crate) fn img2pdf_files(&self) -> &[PathBuf] {
        &self.img2pdf_files
    }

    #[allow(dead_code)]
    pub(crate) fn second_pdf(&self) -> Option<&PathBuf> {
        self.second_pdf.as_ref()
    }

    #[allow(dead_code)]
    pub(crate) fn sig_image(&self) -> Option<&PathBuf> {
        self.sig_image.as_ref()
    }

    #[allow(dead_code)]
    pub(crate) fn page_ranges(&self) -> &str {
        &self.page_ranges
    }

    #[allow(dead_code)]
    pub(crate) fn organize_pages(&self) -> &[PageTransform] {
        &self.organize_pages
    }

    #[allow(dead_code)]
    pub(crate) fn bookmarks(&self) -> &[(String, u32)] {
        &self.bookmarks
    }

    #[allow(dead_code)]
    pub(crate) fn sig_page(&self) -> u32 {
        self.sig_page
    }

    #[allow(dead_code)]
    pub(crate) fn compare_report(&self) -> Option<&PdfCompareReport> {
        self.compare_report.as_ref()
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.processing.is_some() || self.pending_dialog.is_some()
    }

    #[allow(dead_code)]
    pub(crate) fn set_page_ranges(&mut self, expr: impl Into<String>) {
        self.page_ranges = expr.into();
    }

    #[allow(dead_code)]
    pub(crate) fn set_wm_text(&mut self, text: impl Into<String>) {
        self.wm_text = text.into();
    }

    #[allow(dead_code)]
    pub(crate) fn set_passwords(
        &mut self,
        user: impl Into<String>,
        owner: impl Into<String>,
        unlock: impl Into<String>,
    ) {
        self.sec_user_pw = user.into();
        self.sec_owner_pw = owner.into();
        self.sec_unlock_pw = unlock.into();
    }

    #[allow(dead_code)]
    pub(crate) fn set_single_pdf_with_info(&mut self, path: PathBuf, info: PdfInfo) {
        self.redact_source_mtime = Self::file_mtime(&path);
        self.redact_rects.clear();
        self.redact_drag_start = None;
        self.next_request_id += 1;
        self.active_doc_request_id = self.next_request_id;
        self.pending_inspect = None;
        self.pending_preview = None;
        self.preview_textures.clear();
        self.preview_total_pages = info.page_count;
        self.preview_page_idx = 0;
        self.preview_error = None;
        self.status = StatusMessage::Idle;
        self.last_output_path = None;
        self.apply_loaded_pdf_info(path, info);
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if !dropped.is_empty() {
            let paths: Vec<PathBuf> = dropped.into_iter().filter_map(|f| f.path).collect();
            self.ingest_paths(paths);
        }
    }
}

impl RustPdfApp {
    fn tool_content(&mut self, ui: &mut egui::Ui) {
        match self.active_tool {
            Tool::Home => self.ui_home(ui),
            Tool::View => self.ui_view(ui),
            Tool::Organize => self.ui_organize(ui),
            Tool::Merge => self.ui_merge(ui),
            Tool::Split => self.ui_split(ui),
            Tool::Compress => self.ui_compress(ui),
            Tool::Protect => self.ui_protect(ui),
            Tool::Unlock => self.ui_unlock(ui),
            Tool::Rotate => self.ui_rotate(ui),
            Tool::RemovePages => self.ui_remove_pages(ui),
            Tool::ExtractPages => self.ui_extract_pages(ui),
            Tool::SortPages => self.ui_sort_pages(ui),
            Tool::ImagesToPdf => self.ui_images_to_pdf(ui),
            Tool::ExtractImages => self.ui_extract_images(ui),
            Tool::Watermark => self.ui_watermark(ui),
            Tool::PageNumbers => self.ui_page_numbers(ui),
            Tool::Overlay => self.ui_overlay(ui),
            Tool::Sign => self.ui_sign(ui),
            Tool::Crop => self.ui_crop(ui),
            Tool::PagesPerSheet => self.ui_pages_per_sheet(ui),
            Tool::PageSize => self.ui_page_size(ui),
            Tool::Flatten => self.ui_flatten(ui),
            Tool::RemoveMetadata => self.ui_remove_metadata(ui),
            Tool::EditMetadata => self.ui_edit_metadata(ui),
            Tool::Bookmarks => self.ui_bookmarks(ui),
            Tool::Repair => self.ui_repair(ui),
            Tool::Compare => self.ui_compare(ui),
            Tool::WebOptimize => self.ui_web_optimize(ui),
            Tool::PdfToImages => self.ui_pdf_to_images(ui),
            Tool::PdfToText => self.ui_pdf_to_text(ui),
            Tool::Redact => self.ui_redact(ui),
            Tool::Batch => self.ui_batch_workspace(ui),
            Tool::Settings => self.ui_settings(ui),
        }
    }

    fn framed_panel(ui: &mut egui::Ui, width: f32, add_contents: impl FnOnce(&mut egui::Ui)) {
        let t = crate::theme::tokens(ui.ctx());
        Frame::new()
            .fill(t.surface)
            .stroke(t.hairline())
            .corner_radius(CornerRadius::same(crate::theme::RADIUS_CARD))
            .inner_margin(Margin::same(crate::theme::SP_16 as i8))
            .shadow(t.shadow_soft())
            .show(ui, |ui| {
                ui.set_width((width - crate::theme::SP_32 - 2.0).max(160.0));
                ui.vertical(add_contents);
            });
    }

    /// Responsive 2-column studio layout inside every tool (Left = big Dropzone/Files, Right = Options + Action)
    fn studio_split(
        &mut self,
        ui: &mut egui::Ui,
        left_fn: impl FnOnce(&mut Self, &mut egui::Ui, f32),
        right_fn: impl FnOnce(&mut Self, &mut egui::Ui, f32),
    ) {
        let avail_w = ui.available_width();
        if avail_w >= 740.0 {
            let gap = SP_16;
            let right_w = ((avail_w - gap) * 0.36).clamp(344.0, 400.0);
            let left_w = avail_w - right_w - gap;
            let height = ui.available_height();
            // Short option panels have room for the file controls. Give the
            // preview that extra height while keeping long forms unobstructed.
            let file_in_rail = self.single_pdf.is_some()
                && matches!(
                    self.active_tool,
                    Tool::ExtractImages
                        | Tool::PdfToText
                        | Tool::PdfToImages
                        | Tool::Flatten
                        | Tool::RemoveMetadata
                        | Tool::Repair
                        | Tool::WebOptimize
                        | Tool::ExtractPages
                        | Tool::RemovePages
                        | Tool::Unlock
                        | Tool::PageSize
                        | Tool::PagesPerSheet
                        | Tool::SortPages
                        | Tool::Compare
                        | Tool::Overlay
                        | Tool::Crop
                        | Tool::Sign
                );
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.x = SP_8;
                    ui.set_width(left_w);
                    ui.set_max_height(height);
                    if file_in_rail {
                        self.render_live_preview_card(ui, left_w);
                    } else {
                        left_fn(self, ui, left_w);
                    }
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.x = SP_8;
                    ui.set_width(right_w);
                    // Long forms scroll independently of the live page preview.
                    egui::ScrollArea::vertical()
                        .id_salt(("tool_options", self.active_tool))
                        .max_height(height.max(260.0))
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            let w = right_w - SP_8;
                            ui.set_width(w);
                            if file_in_rail {
                                self.single_pdf_header(ui);
                                ui.add_space(SP_8);
                            }
                            right_fn(self, ui, w);
                            if !matches!(self.status, StatusMessage::Idle) {
                                ui.add_space(SP_12);
                                self.ui_status_banner(ui, w);
                            }
                        });
                });
            });
        } else {
            ui.scope(|ui| {
                ui.set_max_height(ui.available_height().min(380.0));
                left_fn(self, ui, avail_w);
            });
            ui.add_space(SP_12);
            right_fn(self, ui, avail_w);
            ui.add_space(12.0);
            self.ui_status_banner(ui, avail_w);
        }
    }

    /// Crisp square vector-icon button delegating to ui_kit::icon_button.
    fn action_icon_button(
        ui: &mut egui::Ui,
        icon: UiIcon,
        enabled: bool,
        danger: bool,
        tooltip: &str,
    ) -> bool {
        ui_kit::icon_button(ui, 30.0, false, enabled, danger, tooltip, |p, r, c| {
            icons::paint_ui_icon(p, r, icon, c);
        })
        .clicked()
    }

    /// Clean bordered radio option card with a calm rust selected state.
    fn option_tile(ui: &mut egui::Ui, selected: bool, title: &str, subtitle: &str) -> bool {
        let t = crate::theme::tokens(ui.ctx());
        let w = ui.available_width();
        let title = ui.painter().layout(
            title.to_owned(),
            theme::font_body(),
            t.text_primary,
            (w - 48.0).max(1.0),
        );
        let detail = ui.painter().layout(
            subtitle.to_owned(),
            theme::font_caption(),
            t.text_secondary,
            (w - 48.0).max(1.0),
        );
        let h = 20.0 + title.size().y + detail.size().y;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
        let hovered = resp.hovered();
        let hover_t = ui.ctx().animate_bool_with_time(
            resp.id.with("opt_hov"),
            hovered,
            crate::theme::ANIM_FAST_S,
        );
        let k = crate::theme::ease_out_cubic(hover_t);
        let (fill, stroke) = if selected {
            (t.accent_soft, Stroke::new(1.0_f32, t.accent_border))
        } else {
            (
                ui_kit::lerp_color(t.surface_elevated, t.card_hover_bg, k),
                Stroke::new(1.0_f32, ui_kit::lerp_color(t.border, t.accent_border, k)),
            )
        };
        let radius = CornerRadius::same(crate::theme::RADIUS_CONTROL + 2);
        ui.painter()
            .rect(rect, radius, fill, stroke, StrokeKind::Middle);
        if resp.has_focus() {
            ui.painter()
                .rect_stroke(rect, radius, t.focus_ring(), StrokeKind::Middle);
        }
        let dot_c = Pos2::new(rect.left() + 16.0, rect.center().y);
        ui.painter().circle_stroke(
            dot_c,
            6.5,
            Stroke::new(1.5_f32, if selected { t.accent } else { t.border_strong }),
        );
        if selected {
            ui.painter().circle_filled(dot_c, 3.5, t.accent);
        }
        let start = rect.min + Vec2::new(34.0, 8.0);
        let detail_pos = start + Vec2::new(0.0, title.size().y + 4.0);
        ui.painter().galley(start, title, t.text_primary);
        ui.painter().galley(detail_pos, detail, t.text_secondary);
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp.clicked()
    }

    /// Shared file picker for secondary inputs.
    fn clickable_drop_box(
        ui: &mut egui::Ui,
        width: f32,
        height: f32,
        _icon: IconKind,
        title: &str,
        subtitle: &str,
    ) -> bool {
        ui_kit::drop_zone(ui, width, height, title, subtitle)
    }

    fn single_pdf_header(&mut self, ui: &mut egui::Ui) {
        if let Some(p) = self.single_pdf.clone() {
            let fname = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("document.pdf");
            let meta_line = if self.pending_inspect.is_some() {
                "Inspecting…".to_string()
            } else if let Some(info) = &self.single_info {
                let enc = if info.is_encrypted {
                    " · Encrypted"
                } else {
                    ""
                };
                format!(
                    "{} page{} · {} · v{}{}",
                    info.page_count,
                    if info.page_count == 1 { "" } else { "s" },
                    pdf_engine::format_bytes(info.file_size_bytes),
                    info.version,
                    enc
                )
            } else {
                String::new()
            };
            let (change, clear) = ui_kit::file_header(ui, fname, &meta_line);
            if change {
                self.pick_single_pdf_async();
            } else if clear {
                self.clear_single_pdf();
            }
        }
    }

    fn single_pdf_panel(&mut self, ui: &mut egui::Ui, width: f32) {
        let box_h = ui.available_height().max(260.0);
        if self.single_pdf.is_some() {
            self.single_pdf_header(ui);
            if self.single_pdf.is_none() {
                return;
            }
            ui.add_space(SP_12);
            self.render_live_preview_card(ui, width);
        } else if ui_kit::drop_zone(
            ui,
            width,
            box_h,
            "Drop your PDF here",
            "Your file stays on this device",
        ) {
            self.pick_single_pdf_async();
        }
    }

    fn ui_status_banner(&mut self, ui: &mut egui::Ui, _width: f32) {
        let mut clear_status = false;
        let mut jump_repair = false;
        match self.status.clone() {
            StatusMessage::Idle => {}
            StatusMessage::Info(msg) => {
                ui_kit::status_banner(ui, ToastKind::Info, &msg, "", |ui| {
                    if ui_kit::ghost_button(ui, "Dismiss", false, true).clicked() {
                        clear_status = true;
                    }
                });
            }
            StatusMessage::Success(msg) => {
                let out_path = self.last_output_path.clone();
                ui_kit::status_banner(ui, ToastKind::Success, "Done", &msg, |ui| {
                    if ui_kit::ghost_button(ui, "Dismiss", false, true).clicked() {
                        clear_status = true;
                    }
                    if let Some(ref p) = out_path {
                        if ui_kit::secondary_button(ui, "Open Folder", true).clicked() {
                            #[cfg(windows)]
                            {
                                if p.is_dir() {
                                    let _ =
                                        std::process::Command::new("explorer.exe").arg(p).spawn();
                                } else {
                                    let _ = std::process::Command::new("explorer.exe")
                                        .arg(format!("/select,{}", p.display()))
                                        .spawn();
                                }
                            }
                            #[cfg(not(windows))]
                            {
                                let dir = if p.is_dir() {
                                    p.as_path()
                                } else {
                                    p.parent().unwrap_or(p.as_path())
                                };
                                let _ = std::process::Command::new(if cfg!(target_os = "macos") {
                                    "/usr/bin/open"
                                } else {
                                    "xdg-open"
                                })
                                .arg(dir)
                                .spawn();
                            }
                        }
                        if !p.is_dir()
                            && ui_kit::primary_button(ui, "Open File", true, false).clicked()
                        {
                            #[cfg(windows)]
                            {
                                let _ = std::process::Command::new("cmd")
                                    .args(["/C", "start", "", &p.to_string_lossy()])
                                    .spawn();
                            }
                            #[cfg(not(windows))]
                            {
                                let _ = std::process::Command::new(if cfg!(target_os = "macos") {
                                    "/usr/bin/open"
                                } else {
                                    "xdg-open"
                                })
                                .arg(p)
                                .spawn();
                            }
                        }
                    }
                });
            }
            StatusMessage::Error(err) => {
                let friendly = crate::config::friendly_error_message(&err);
                let is_corrupt = {
                    let l = err.to_ascii_lowercase();
                    l.contains("corrupt")
                        || l.contains("xref")
                        || l.contains("trailer")
                        || l.contains("malformed")
                        || l.contains("eof")
                };
                if self.last_error_raw.as_deref() != Some(err.as_str()) {
                    crate::config::append_log(self.config.enable_local_log, "ERROR", &err);
                    self.last_error_raw = Some(err.clone());
                }
                ui_kit::status_banner(
                    ui,
                    ToastKind::Error,
                    "Something went wrong",
                    &friendly,
                    |ui| {
                        if ui_kit::ghost_button(ui, "Dismiss", false, true).clicked() {
                            clear_status = true;
                        }
                        if ui_kit::secondary_button(ui, "Copy details", true).clicked() {
                            ui.ctx().copy_text(err.clone());
                        }
                        if is_corrupt
                            && ui_kit::primary_button(ui, "Open Repair PDF", true, false).clicked()
                        {
                            jump_repair = true;
                        }
                    },
                );
            }
        }
        if jump_repair {
            self.navigate_to(Tool::Repair);
        }
        if clear_status {
            self.status = StatusMessage::Idle;
            self.last_output_path = None;
            self.last_error_raw = None;
        }
    }

    fn ui_view(&mut self, ui: &mut egui::Ui) {
        if self.single_pdf.is_none() && self.viewer.path().is_none() {
            ui_kit::tool_header(
                ui,
                IconKind::View,
                "View PDF",
                "Read, zoom and navigate your document.",
            );
            ui.add_space(SP_12);
            if ui_kit::drop_zone(
                ui,
                ui.available_width(),
                ui.available_height().clamp(260.0, 420.0),
                "Drop a PDF here",
                "Open a document to start reading",
            ) {
                self.pick_single_pdf_async();
            }
            return;
        }
        // Poppler can reuse the page dimensions already being read by the inspector.
        #[cfg(target_os = "linux")]
        if self.pending_inspect.is_some() && self.single_info.is_none() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Opening PDF...");
            });
            return;
        }
        self.sync_viewer_with_active_pdf();
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        self.prepare_tabs();
        let allow_shortcuts = !self.show_shortcuts
            && !self.is_busy()
            && self.pending_overwrite.is_none()
            && self.pending_clear_queue.is_none()
            && self.password_prompt_path.is_none();
        let mut tools = false;
        let mut open = false;
        self.viewer.ui(ui, allow_shortcuts, |ui| {
            tools = ui_kit::ghost_button_with_icon(ui, Some(UiIcon::Tools), "Tools", false, true)
                .on_hover_text("Back to all PDF tools")
                .clicked();
            open = ui_kit::ghost_button_with_icon(ui, Some(UiIcon::Folder), "Open", false, true)
                .on_hover_text(if cfg!(target_os = "macos") {
                    "Open another PDF (Cmd+O)"
                } else {
                    "Open another PDF (Ctrl+O)"
                })
                .clicked();
            ui.separator();
        });
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        if let Some(action) = self.viewer.take_action() {
            use crate::viewer::ViewerAction;
            match action {
                ViewerAction::Navigate(tool) => {
                    if tool == Tool::Home {
                        self.home_filter = HomeFilter::All;
                        self.search_query.clear();
                    }
                    self.navigate_to(tool);
                    if self.active_tool != Tool::View {
                        self.viewer.set_fullscreen(false, ui.ctx());
                    }
                }
                ViewerAction::Open => open = true,
                ViewerAction::Select(id) => self.select_tab(id),
                ViewerAction::Close(id) => self.close_tab(id),
                ViewerAction::Help => self.show_shortcuts = true,
                ViewerAction::Theme => {
                    let dark = !theme::tokens(ui.ctx()).dark;
                    self.config.theme_mode = if dark {
                        crate::config::ThemeMode::Dark
                    } else {
                        crate::config::ThemeMode::Light
                    };
                    theme::apply_studio_theme(ui.ctx(), dark);
                    self.save_settings();
                }
            }
        }
        if tools {
            self.viewer.set_fullscreen(false, ui.ctx());
            self.navigate_to(Tool::Home);
        } else if open {
            self.pick_single_pdf_async();
        }
    }
}

#[cfg(test)]
#[test]
fn tool_layouts_fit_workspace() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    let mut failures = Vec::new();
    for (width, height) in [
        (748.0, 524.0),
        (864.0, 524.0),
        (948.0, 648.0),
        (1244.0, 748.0),
        (3440.0, 1440.0),
    ] {
        for tool in std::iter::once(Tool::Organize)
            .chain(
                ALL_TOOLS
                    .iter()
                    .map(|m| m.tool)
                    .filter(|t| *t != Tool::Organize),
            )
            .chain([Tool::Home, Tool::Batch, Tool::Settings])
        {
            let mut app = RustPdfApp {
                active_tool: tool,
                ..Default::default()
            };
            app.config.recent_files.clear();
            for loaded in [false, true] {
                if loaded && tool != Tool::Home {
                    app.single_pdf =
                        Some(PathBuf::from(format!("{}.pdf", "long name ".repeat(14))));
                    app.organize_pages = (1..=12)
                        .map(|original_page| PageTransform {
                            original_page,
                            rotation_delta: 0,
                        })
                        .collect();
                    app.organize_selected.insert(2);
                    let path = app.single_pdf.clone().unwrap();
                    app.single_info = Some(PdfInfo {
                        page_count: 12,
                        file_size_bytes: 1200000,
                        version: "1.7".into(),
                        is_encrypted: false,
                        metadata: Default::default(),
                        bookmarks: vec![],
                        page_sizes_pt: vec![(595.0, 842.0); 12],
                    });
                    app.viewer.set_layout_fixture(path.clone(), 12);
                    app.viewer_synced_request_id = app.active_doc_request_id;
                    app.merge_files = vec![path.clone(), "second.pdf".into()];
                    app.batch_files = app.merge_files.clone();
                    app.img2pdf_files = vec![path.with_extension("png")];
                }
                for dark in [false, true] {
                    theme::apply_studio_theme(&ctx, dark);
                    let size = Vec2::new(width, height);
                    let input = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        ..Default::default()
                    };
                    let output = ctx.run(input, |ctx| {
                        egui::CentralPanel::default()
                            .frame(Frame::NONE)
                            .show(ctx, |ui| {
                                app.tool_content(ui);
                                if ui.min_rect().width() > width + 1.0 {
                                    failures.push(format!(
                                        "{tool:?} dark={dark} loaded={loaded}: {} > {width}",
                                        ui.min_rect().width()
                                    ));
                                }
                            });
                    });
                    let mut labels = Vec::new();
                    for shape in output.shapes {
                        if let egui::Shape::Text(text) = shape.shape {
                            for row in &text.galley.rows {
                                let rect = row
                                    .rect()
                                    .translate(text.pos.to_vec2())
                                    .intersect(shape.clip_rect);
                                if rect.width() < 4.0 || rect.height() < 5.0 {
                                    continue;
                                }
                                let label = text.galley.text().to_owned();
                                for (bounds, other) in &labels {
                                    if rect.shrink(1.5).intersects(*bounds) {
                                        failures.push(format!("{tool:?} {width} dark={dark} loaded={loaded}: {label} overlaps {other}"));
                                    }
                                }
                                labels.push((rect, label));
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[cfg(test)]
#[test]
fn organize_group_drag_moves_all_selected_pages() {
    let make = |n: usize| -> Vec<PageTransform> {
        (1..=n)
            .map(|p| PageTransform {
                original_page: p as u32,
                rotation_delta: 0,
            })
            .collect()
    };
    let order =
        |pages: &[PageTransform]| -> Vec<u32> { pages.iter().map(|p| p.original_page).collect() };

    let mut pages = make(5);
    let mut selected: HashSet<usize> = [1, 3].into_iter().collect();
    assert_eq!(
        reorder_organize_pages(&mut pages, &mut selected, 1, 4),
        Some(3)
    );
    assert_eq!(order(&pages), vec![1, 3, 5, 2, 4]);
    let mut sel: Vec<usize> = selected.iter().copied().collect();
    sel.sort_unstable();
    assert_eq!(sel, vec![3, 4]);

    let before = order(&pages);
    let mut inside = selected.clone();
    assert_eq!(reorder_organize_pages(&mut pages, &mut inside, 3, 4), None);
    assert_eq!(order(&pages), before);
    assert_eq!(inside, selected);

    let mut single_sel: HashSet<usize> = [0, 2].into_iter().collect();
    assert_eq!(
        reorder_organize_pages(&mut pages, &mut single_sel, 1, 0),
        Some(0)
    );
    assert_eq!(order(&pages), vec![3, 1, 5, 2, 4]);
    assert_eq!(single_sel, HashSet::from([0]));
    assert_eq!(
        reorder_organize_pages(&mut pages, &mut single_sel, 0, 0),
        None
    );
}

#[cfg(test)]
#[test]
fn recent_picker_and_organize_save_paths() {
    fn finish(app: &mut RustPdfApp) {
        let ctx = egui::Context::default();
        let deadline = Instant::now() + std::time::Duration::from_secs(30);
        while app.processing.is_some() || app.pending_inspect.is_some() {
            assert!(Instant::now() < deadline);
            app.poll_background(&ctx);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    let dir = crate::tests::TempDirGuard::new("organize_picker");
    let input = dir.join("recent document.pdf");
    let copy = dir.join("copy.pdf");
    crate::tests::p2_make_pdf(&input, 3, "Original");
    let original = std::fs::read(&input).unwrap();
    let mut app = RustPdfApp::default();
    app.config.recent_files = vec![input.clone()];
    app.handle_dialog_result(DialogResult::File(
        DialogTarget::SinglePdf,
        Some(input.clone()),
    ));
    finish(&mut app);
    assert_eq!(app.active_tool, Tool::View);
    assert_eq!(app.organize_pages.len(), 3);
    assert_eq!(app.config.recent_files.len(), 1);
    app.navigate_to(Tool::Organize);
    app.organize_pages.swap(0, 2);
    let id = app.active_doc_request_id;
    app.handle_dialog_result(DialogResult::File(
        DialogTarget::SaveOrganize(id),
        Some(input.clone()),
    ));
    assert!(app.processing.is_none());
    app.handle_dialog_result(DialogResult::File(
        DialogTarget::SaveOrganize(id),
        Some(copy.clone()),
    ));
    finish(&mut app);
    assert!(std::fs::read(&input).unwrap() == original);
    let first_page = |path: &Path| {
        lopdf::Document::load(path)
            .unwrap()
            .extract_text(&[1])
            .unwrap()
    };
    assert!(first_page(&copy).contains("Original 3"));
    app.trigger_active_tool_save();
    let pending = app.pending_overwrite.take().unwrap();
    assert!(std::fs::read(&input).unwrap() == original);
    app.execute_dialog_result(pending);
    finish(&mut app);
    assert!(matches!(app.status, StatusMessage::Success(_)));
    assert!(std::fs::read(&input).unwrap() != original);
    assert!(first_page(&input).contains("Original 3"));
    assert_eq!(app.organize_pages[0].original_page, 1);
}

#[cfg(test)]
#[test]
fn native_save_results_do_not_add_duplicate_confirmation() {
    let dir = crate::tests::TempDirGuard::new("overwrite_guard");
    let pdf_out = dir.join("existing.pdf");
    let txt_out = dir.join("existing.txt");
    std::fs::write(&pdf_out, b"old pdf").unwrap();
    std::fs::write(&txt_out, b"old text").unwrap();

    let mut app = RustPdfApp::default();
    assert!(app.config.ask_before_overwrite);

    app.handle_dialog_result(DialogResult::File(
        DialogTarget::SaveCompress,
        Some(pdf_out.clone()),
    ));
    assert!(app.pending_overwrite.is_none());

    app.handle_dialog_result(DialogResult::File(
        DialogTarget::SaveSelectedText,
        Some(txt_out.clone()),
    ));
    assert!(app.pending_overwrite.is_none());
}

#[cfg(test)]
#[test]
fn direct_save_original_still_asks_before_overwrite() {
    let dir = crate::tests::TempDirGuard::new("save_original_guard");
    let target = dir.join("original.pdf");
    std::fs::write(&target, b"keep me").unwrap();

    let mut app = RustPdfApp::default();
    app.handle_dialog_result(DialogResult::File(
        DialogTarget::SaveOriginal(1),
        Some(target.clone()),
    ));
    assert!(
        app.pending_overwrite.is_some(),
        "the direct save has no native picker, so the app must confirm"
    );
    assert_eq!(std::fs::read(&target).unwrap(), b"keep me");

    app.pending_overwrite = None;
    app.config.ask_before_overwrite = false;
    let res = DialogResult::File(DialogTarget::SaveOriginal(2), Some(target.clone()));
    assert!(!app.needs_overwrite_confirmation(&res));
}

#[cfg(test)]
#[test]
fn organize_export_does_not_replace_source_pdf() {
    let dir = crate::tests::TempDirGuard::new("organize_source_guard");
    let input = dir.join("source.pdf");
    let mut app = organize_app_with_selection(&input);
    let original = std::fs::read(&input).unwrap();

    app.handle_dialog_result(DialogResult::File(
        DialogTarget::SaveOrganize(7),
        Some(input.clone()),
    ));
    assert_source_pdf_untouched(&app, &input, &original);
}

#[cfg(test)]
fn organize_app_with_selection(input: &Path) -> RustPdfApp {
    crate::tests::p2_make_pdf(input, 3, "Selected Source");

    let ctx = egui::Context::default();
    let mut app = RustPdfApp::default();
    app.handle_dialog_result(DialogResult::File(
        DialogTarget::SinglePdf,
        Some(input.to_path_buf()),
    ));
    let deadline = Instant::now() + std::time::Duration::from_secs(30);
    while app.processing.is_some() || app.pending_inspect.is_some() {
        assert!(Instant::now() < deadline);
        app.poll_background(&ctx);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    app.navigate_to(Tool::Organize);
    app.organize_selected.insert(0);
    app
}

#[cfg(test)]
fn assert_source_pdf_untouched(app: &RustPdfApp, input: &Path, original: &[u8]) {
    assert!(app.processing.is_none());
    assert!(app.pending_overwrite.is_none());
    assert!(
        matches!(app.status, StatusMessage::Error(ref msg)
            if msg.contains("different filename")),
        "expected a redirect to choose another filename, got {:?}",
        app.status
    );
    assert_eq!(std::fs::read(input).unwrap(), original);
}

#[cfg(test)]
#[test]
fn selected_pdf_export_does_not_replace_source_pdf() {
    let dir = crate::tests::TempDirGuard::new("selected_export_source_guard");
    let input = dir.join("source.pdf");
    let mut app = organize_app_with_selection(&input);
    let original = std::fs::read(&input).unwrap();

    app.handle_dialog_result(DialogResult::File(
        DialogTarget::SaveSelectedPdf,
        Some(input.clone()),
    ));
    assert_source_pdf_untouched(&app, &input, &original);
}

#[cfg(test)]
#[test]
fn selected_text_export_does_not_replace_source_pdf() {
    let dir = crate::tests::TempDirGuard::new("selected_text_source_guard");
    let input = dir.join("source.pdf");
    let mut app = organize_app_with_selection(&input);
    let original = std::fs::read(&input).unwrap();

    // A typed name in the text dialog can keep the source ".pdf" extension, so
    // the guard has to reject it before anything is written.
    app.handle_dialog_result(DialogResult::File(
        DialogTarget::SaveSelectedText,
        Some(input.clone()),
    ));
    assert_source_pdf_untouched(&app, &input, &original);
}
