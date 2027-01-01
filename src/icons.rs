use egui::{Color32, Pos2, Rect, Stroke, Vec2};

/// Exact dual-tone icon palette from the approved RustPDF UI Icon Library sheet.
pub const INK: Color32 = Color32::from_rgb(30, 36, 46); // Dark Slate Ink (#1E242E)
pub const RUST: Color32 = Color32::from_rgb(194, 94, 49); // Rust-Terracotta Accent (#C25E31)
#[allow(dead_code)]
pub const FILL_TINT: Color32 = Color32::from_rgba_premultiplied(30, 36, 46, 14);
pub const WHITE: Color32 = Color32::from_rgb(255, 255, 255);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Organize,
    Merge,
    Split,
    Compress,
    Protect,
    Unlock,
    Rotate,
    Remove,
    Extract,
    Sort,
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
    RemoveMeta,
    EditMeta,
    Bookmarks,
    Repair,
    Compare,
    WebOptimize,
    PdfToImages,
    PdfToText,
    View,
    Redact,
    #[allow(dead_code)]
    Upload,
    #[allow(dead_code)]
    RustPdfLogo,
}

/// Stationery-inspired color families shared by the launcher and tool headers.
pub fn tool_color(kind: IconKind) -> Color32 {
    match kind {
        IconKind::Organize | IconKind::Merge | IconKind::Split | IconKind::Sort => {
            Color32::from_rgb(88, 69, 245)
        }
        IconKind::Protect | IconKind::Unlock | IconKind::Sign | IconKind::Redact => {
            Color32::from_rgb(212, 32, 176)
        }
        IconKind::Compress | IconKind::Repair | IconKind::WebOptimize => {
            Color32::from_rgb(230, 104, 40)
        }
        IconKind::ImagesToPdf
        | IconKind::PdfToImages
        | IconKind::PdfToText
        | IconKind::ExtractImages => Color32::from_rgb(0, 157, 205),
        _ => Color32::from_rgb(22, 175, 105),
    }
}

fn draw_arrow_head(painter: &egui::Painter, tip: Pos2, dir: Vec2, size: f32, stroke: Stroke) {
    let d = dir.normalized();
    let perp = Vec2::new(-d.y, d.x);
    let p1 = tip - d * size + perp * (size * 0.65);
    let p2 = tip - d * size - perp * (size * 0.65);
    painter.line_segment([p1, tip], stroke);
    painter.line_segment([p2, tip], stroke);
}

fn draw_doc(painter: &egui::Painter, rect: Rect, fill: Color32, stroke: Stroke) {
    let l = rect.left();
    let r = rect.right();
    let t = rect.top();
    let b = rect.bottom();
    let fold = (rect.width().min(rect.height()) * 0.28).max(2.5);
    let pts = vec![
        Pos2::new(l, t),
        Pos2::new(r - fold, t),
        Pos2::new(r, t + fold),
        Pos2::new(r, b),
        Pos2::new(l, b),
    ];
    painter.add(egui::Shape::convex_polygon(pts.clone(), fill, Stroke::NONE));
    let mut closed = pts;
    closed.push(closed[0]);
    painter.add(egui::Shape::line(closed, stroke));
    painter.line_segment(
        [Pos2::new(r - fold, t), Pos2::new(r - fold, t + fold)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(r - fold, t + fold), Pos2::new(r, t + fold)],
        stroke,
    );
}

fn draw_arc_arrow(
    painter: &egui::Painter,
    center: Pos2,
    r: f32,
    start: f32,
    sweep: f32,
    stroke: Stroke,
) {
    let steps = 14;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = start + (i as f32 / steps as f32) * sweep;
        pts.push(Pos2::new(center.x + r * a.cos(), center.y + r * a.sin()));
    }
    let tip = pts[steps];
    let prev = pts[steps - 1];
    painter.add(egui::Shape::line(pts, stroke));
    draw_arrow_head(painter, tip, tip - prev, (r * 0.55).clamp(2.5, 4.5), stroke);
}

pub fn paint_star(painter: &egui::Painter, rect: Rect, filled: bool, color: Color32) {
    let c = rect.center();
    let r_out = rect.width().min(rect.height()) * 0.46;
    let r_in = r_out * 0.44;
    let mut pts = Vec::with_capacity(10);
    for i in 0..10 {
        let angle = -std::f32::consts::FRAC_PI_2 + (i as f32) * std::f32::consts::PI / 5.0;
        let r = if i % 2 == 0 { r_out } else { r_in };
        pts.push(Pos2::new(c.x + r * angle.cos(), c.y + r * angle.sin()));
    }
    // A star is concave. Share the center vertex so the fill has no internal seams.
    if filled {
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(c, color);
        for point in &pts {
            mesh.colored_vertex(*point, color);
        }
        for i in 0..10 {
            mesh.add_triangle(0, i + 1, (i + 1) % 10 + 1);
        }
        painter.add(mesh);
    }
    painter.add(egui::Shape::closed_line(
        pts,
        Stroke::new(crate::theme::ICON_STROKE, color),
    ));
}

/// Paint any tool icon in a single consistent color with uniform 1.5px stroke.
#[allow(dead_code)]
pub fn paint_icon_mono(painter: &egui::Painter, rect: Rect, kind: IconKind, color: Color32) {
    let w = rect.width();
    let h = rect.height();
    let c = rect.center();
    let p = |nx: f32, ny: f32| Pos2::new(rect.left() + nx * w, rect.top() + ny * h);
    let sw = crate::theme::ICON_STROKE;
    let s = Stroke::new(sw, color);
    let tint = color.linear_multiply(0.22);

    match kind {
        IconKind::Organize => {
            for (gx, gy) in [(0.10, 0.10), (0.55, 0.10), (0.10, 0.55), (0.55, 0.55)] {
                let r = Rect::from_min_size(p(gx, gy), Vec2::new(w * 0.35, h * 0.35));
                painter.rect(r, 3.0, tint, s, egui::StrokeKind::Middle);
            }
        }
        IconKind::Merge => {
            let r1 = Rect::from_min_size(p(0.08, 0.20), Vec2::new(w * 0.34, h * 0.58));
            let r2 = Rect::from_min_size(p(0.58, 0.20), Vec2::new(w * 0.34, h * 0.58));
            draw_doc(painter, r1, tint, s);
            draw_doc(painter, r2, tint, s);
            painter.line_segment([p(0.32, 0.50), p(0.64, 0.50)], s);
            draw_arrow_head(painter, p(0.66, 0.50), Vec2::new(1.0, 0.0), w * 0.15, s);
        }
        IconKind::Split => {
            let r1 = Rect::from_min_size(p(0.08, 0.22), Vec2::new(w * 0.31, h * 0.56));
            let r2 = Rect::from_min_size(p(0.61, 0.22), Vec2::new(w * 0.31, h * 0.56));
            draw_doc(painter, r1, tint, s);
            draw_doc(painter, r2, tint, s);
            for y in [0.12, 0.34, 0.56, 0.78] {
                painter.line_segment([p(0.50, y), p(0.50, y + 0.10)], s);
            }
        }
        IconKind::Extract => {
            let r = Rect::from_min_size(p(0.14, 0.12), Vec2::new(w * 0.52, h * 0.74));
            draw_doc(painter, r, tint, s);
            painter.line_segment([p(0.46, 0.52), p(0.88, 0.52)], s);
            draw_arrow_head(painter, p(0.90, 0.52), Vec2::new(1.0, 0.0), w * 0.18, s);
        }
        IconKind::Remove => {
            let r = Rect::from_min_size(p(0.18, 0.12), Vec2::new(w * 0.54, h * 0.76));
            draw_doc(painter, r, tint, s);
            painter.line_segment([p(0.60, 0.60), p(0.86, 0.86)], s);
            painter.line_segment([p(0.86, 0.60), p(0.60, 0.86)], s);
        }
        IconKind::Sort => {
            painter.line_segment([p(0.32, 0.20), p(0.32, 0.80)], s);
            draw_arrow_head(painter, p(0.32, 0.18), Vec2::new(0.0, -1.0), w * 0.15, s);
            painter.line_segment([p(0.68, 0.20), p(0.68, 0.80)], s);
            draw_arrow_head(painter, p(0.68, 0.82), Vec2::new(0.0, 1.0), w * 0.15, s);
        }
        IconKind::Rotate => {
            let r = Rect::from_min_size(p(0.20, 0.12), Vec2::new(w * 0.60, h * 0.76));
            draw_doc(painter, r, tint, s);
            draw_arc_arrow(painter, p(0.50, 0.56), w * 0.16, -0.4, 4.7, s);
        }
        IconKind::ImagesToPdf => {
            let frame = Rect::from_min_size(p(0.10, 0.16), Vec2::new(w * 0.66, h * 0.58));
            painter.rect_stroke(frame, 2.0, s, egui::StrokeKind::Middle);
            painter.circle_filled(p(0.28, 0.34), (w * 0.055).max(1.0), color);
            painter.line_segment([p(0.16, 0.64), p(0.36, 0.44)], s);
            painter.line_segment([p(0.36, 0.44), p(0.52, 0.56)], s);
            painter.line_segment([p(0.52, 0.56), p(0.68, 0.40)], s);
        }
        IconKind::ExtractImages => {
            let r = Rect::from_min_size(p(0.14, 0.12), Vec2::new(w * 0.54, h * 0.76));
            draw_doc(painter, r, tint, s);
            painter.line_segment([p(0.52, 0.54), p(0.88, 0.54)], s);
            draw_arrow_head(painter, p(0.90, 0.54), Vec2::new(1.0, 0.0), w * 0.16, s);
        }
        IconKind::PagesPerSheet => {
            let outer = Rect::from_min_size(p(0.14, 0.12), Vec2::new(w * 0.72, h * 0.76));
            painter.rect_stroke(outer, 2.0, s, egui::StrokeKind::Middle);
            painter.line_segment([p(0.50, 0.12), p(0.50, 0.88)], s);
            painter.line_segment([p(0.14, 0.50), p(0.86, 0.50)], s);
        }
        IconKind::Watermark => {
            let r = Rect::from_min_size(p(0.18, 0.12), Vec2::new(w * 0.64, h * 0.76));
            draw_doc(painter, r, tint, s);
            painter.line_segment([p(0.24, 0.68), p(0.76, 0.36)], s);
        }
        IconKind::PageNumbers => {
            painter.line_segment([p(0.38, 0.18), p(0.30, 0.82)], s);
            painter.line_segment([p(0.70, 0.18), p(0.62, 0.82)], s);
            painter.line_segment([p(0.20, 0.38), p(0.82, 0.38)], s);
            painter.line_segment([p(0.18, 0.62), p(0.80, 0.62)], s);
        }
        IconKind::Overlay => {
            let r_back = Rect::from_min_size(p(0.34, 0.12), Vec2::new(w * 0.52, h * 0.64));
            let r_front = Rect::from_min_size(p(0.14, 0.24), Vec2::new(w * 0.52, h * 0.64));
            draw_doc(painter, r_back, tint, s);
            draw_doc(painter, r_front, tint, s);
        }
        IconKind::Sign => {
            let r = Rect::from_min_size(p(0.14, 0.12), Vec2::new(w * 0.54, h * 0.76));
            draw_doc(painter, r, tint, s);
            painter.line_segment([p(0.24, 0.70), p(0.40, 0.58)], s);
            painter.line_segment([p(0.56, 0.68), p(0.88, 0.32)], s);
        }
        IconKind::Protect => {
            let body = Rect::from_min_size(p(0.20, 0.44), Vec2::new(w * 0.60, h * 0.42));
            painter.rect_stroke(body, 2.0, s, egui::StrokeKind::Middle);
            painter.line_segment([p(0.32, 0.44), p(0.32, 0.26)], s);
            painter.line_segment([p(0.32, 0.26), p(0.68, 0.26)], s);
            painter.line_segment([p(0.68, 0.26), p(0.68, 0.44)], s);
        }
        IconKind::Unlock => {
            let body = Rect::from_min_size(p(0.20, 0.44), Vec2::new(w * 0.60, h * 0.42));
            painter.rect_stroke(body, 2.0, s, egui::StrokeKind::Middle);
            painter.line_segment([p(0.32, 0.44), p(0.32, 0.24)], s);
            painter.line_segment([p(0.32, 0.24), p(0.68, 0.24)], s);
            painter.line_segment([p(0.68, 0.24), p(0.68, 0.34)], s);
        }
        IconKind::Flatten => {
            painter.line_segment([p(0.50, 0.12), p(0.50, 0.40)], s);
            draw_arrow_head(painter, p(0.50, 0.42), Vec2::new(0.0, 1.0), w * 0.15, s);
            for dy in [0.54, 0.72] {
                let pts = vec![
                    p(0.50, dy - 0.10),
                    p(0.86, dy),
                    p(0.50, dy + 0.10),
                    p(0.14, dy),
                    p(0.50, dy - 0.10),
                ];
                painter.add(egui::Shape::line(pts, s));
            }
        }
        IconKind::RemoveMeta => {
            let r = Rect::from_min_size(p(0.16, 0.12), Vec2::new(w * 0.54, h * 0.76));
            draw_doc(painter, r, tint, s);
            painter.line_segment([p(0.62, 0.60), p(0.86, 0.84)], s);
            painter.line_segment([p(0.86, 0.60), p(0.62, 0.84)], s);
        }
        IconKind::Compress => {
            let r = Rect::from_min_size(p(0.30, 0.14), Vec2::new(w * 0.40, h * 0.72));
            draw_doc(painter, r, tint, s);
            painter.line_segment([p(0.06, 0.50), p(0.24, 0.50)], s);
            draw_arrow_head(painter, p(0.26, 0.50), Vec2::new(1.0, 0.0), w * 0.12, s);
            painter.line_segment([p(0.94, 0.50), p(0.76, 0.50)], s);
            draw_arrow_head(painter, p(0.74, 0.50), Vec2::new(-1.0, 0.0), w * 0.12, s);
        }
        IconKind::WebOptimize => {
            painter.circle_stroke(c, w * 0.34, s);
            painter.line_segment([p(0.16, 0.50), p(0.84, 0.50)], s);
            painter.line_segment([p(0.50, 0.16), p(0.50, 0.84)], s);
        }
        IconKind::Crop => {
            painter.line_segment([p(0.26, 0.10), p(0.26, 0.74)], s);
            painter.line_segment([p(0.26, 0.74), p(0.90, 0.74)], s);
            painter.line_segment([p(0.10, 0.26), p(0.74, 0.26)], s);
            painter.line_segment([p(0.74, 0.26), p(0.74, 0.90)], s);
        }
        IconKind::Repair => {
            let r = Rect::from_min_size(p(0.14, 0.12), Vec2::new(w * 0.54, h * 0.76));
            draw_doc(painter, r, tint, s);
            painter.line_segment([p(0.54, 0.82), p(0.82, 0.52)], s);
            painter.circle_stroke(p(0.84, 0.48), w * 0.09, s);
        }
        IconKind::Compare => {
            let r1 = Rect::from_min_size(p(0.08, 0.20), Vec2::new(w * 0.34, h * 0.60));
            let r2 = Rect::from_min_size(p(0.58, 0.20), Vec2::new(w * 0.34, h * 0.60));
            draw_doc(painter, r1, tint, s);
            draw_doc(painter, r2, tint, s);
        }
        IconKind::Bookmarks => {
            let pts = vec![
                p(0.26, 0.14),
                p(0.74, 0.14),
                p(0.74, 0.86),
                p(0.50, 0.68),
                p(0.26, 0.86),
                p(0.26, 0.14),
            ];
            painter.add(egui::Shape::line(pts, s));
        }
        IconKind::PageSize => {
            let outer = Rect::from_min_size(p(0.14, 0.14), Vec2::new(w * 0.72, h * 0.72));
            painter.rect_stroke(outer, 2.0, s, egui::StrokeKind::Middle);
            painter.line_segment([p(0.30, 0.70), p(0.70, 0.30)], s);
        }
        IconKind::EditMeta => {
            let r = Rect::from_min_size(p(0.14, 0.12), Vec2::new(w * 0.54, h * 0.76));
            draw_doc(painter, r, tint, s);
            painter.line_segment([p(0.56, 0.80), p(0.86, 0.48)], s);
        }
        IconKind::PdfToImages => {
            let r = Rect::from_min_size(p(0.10, 0.14), Vec2::new(w * 0.40, h * 0.72));
            draw_doc(painter, r, tint, s);
            let img = Rect::from_min_size(p(0.56, 0.34), Vec2::new(w * 0.36, h * 0.40));
            painter.rect_stroke(img, 1.5, s, egui::StrokeKind::Middle);
        }
        IconKind::PdfToText => {
            let r = Rect::from_min_size(p(0.16, 0.12), Vec2::new(w * 0.68, h * 0.76));
            draw_doc(painter, r, tint, s);
            painter.line_segment([p(0.30, 0.40), p(0.70, 0.40)], s);
            painter.line_segment([p(0.30, 0.56), p(0.70, 0.56)], s);
            painter.line_segment([p(0.30, 0.72), p(0.56, 0.72)], s);
        }
        IconKind::View => {
            let r = Rect::from_min_size(p(0.18, 0.10), Vec2::new(w * 0.64, h * 0.80));
            draw_doc(painter, r, tint, s);
            painter.circle_stroke(p(0.50, 0.54), w * 0.16, s);
            painter.circle_filled(p(0.50, 0.54), w * 0.055, color);
        }
        IconKind::Redact => {
            let r = Rect::from_min_size(p(0.16, 0.12), Vec2::new(w * 0.68, h * 0.76));
            draw_doc(painter, r, tint, s);
            painter.rect_filled(Rect::from_min_max(p(0.28, 0.42), p(0.72, 0.54)), 1.0, color);
            painter.rect_filled(Rect::from_min_max(p(0.28, 0.60), p(0.58, 0.72)), 1.0, color);
        }
        IconKind::Upload => {
            painter.line_segment([p(0.50, 0.74), p(0.50, 0.22)], s);
            draw_arrow_head(painter, p(0.50, 0.18), Vec2::new(0.0, -1.0), w * 0.22, s);
            painter.line_segment([p(0.18, 0.82), p(0.82, 0.82)], s);
        }
        IconKind::RustPdfLogo => {
            let page = Rect::from_center_size(c, Vec2::new(w * 0.62, h * 0.76));
            let fold = w * 0.18;
            let pts = vec![
                Pos2::new(page.left(), page.top()),
                Pos2::new(page.right() - fold, page.top()),
                Pos2::new(page.right(), page.top() + fold),
                Pos2::new(page.right(), page.bottom()),
                Pos2::new(page.left(), page.bottom()),
            ];
            painter.add(egui::Shape::convex_polygon(
                pts.clone(),
                WHITE,
                Stroke::NONE,
            ));
            painter.add(egui::Shape::line(pts, Stroke::new(1.4_f32, color)));
            painter.line_segment(
                [
                    Pos2::new(page.right() - fold, page.top()),
                    Pos2::new(page.right() - fold, page.top() + fold),
                ],
                Stroke::new(1.2_f32, color),
            );
            painter.line_segment(
                [
                    Pos2::new(page.right() - fold, page.top() + fold),
                    Pos2::new(page.right(), page.top() + fold),
                ],
                Stroke::new(1.2_f32, color),
            );
            for i in 0..3 {
                let y = page.top() + h * (0.43 + i as f32 * 0.14);
                painter.line_segment(
                    [
                        Pos2::new(page.left() + w * 0.13, y),
                        Pos2::new(page.right() - w * 0.12, y),
                    ],
                    Stroke::new(1.1_f32, tool_color(IconKind::Organize)),
                );
            }
        }
    }
}

/// Utility icons use the same bundled Lucide font as the tool library.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiIcon {
    Tools,
    Home,
    Back,
    Forward,
    Search,
    Settings,
    Help,
    Folder,
    Clock,
    Star,
    Layers,
    Shield,
    Check,
    AlertTriangle,
    Info,
    X,
    Plus,
    Play,
    Stop,
    Eye,
    EyeOff,
    ChevronRight,
    ChevronDown,
    Undo,
    Redo,
    File,
    #[allow(dead_code)]
    Upload,
    Trash,
    RotateLeft,
    RotateRight,
    ArrowUp,
    ArrowDown,
    ZoomIn,
    ZoomOut,
    ExternalLink,
    Copy,
    Sun,
    Moon,
    Monitor,
    Sliders,
    Lock,
    SelectAll,
    Deselect,
    Contents,
    Fullscreen,
    ExitFullscreen,
    Image,
    Save,
    SaveCopy,
    FitPage,
    FitWidth,
    FileUp,
    AddFile,
}

#[allow(dead_code)]
pub fn paint_ui_icon(painter: &egui::Painter, rect: Rect, kind: UiIcon, color: Color32) {
    let glyph = match kind {
        UiIcon::Tools => '\u{e104}',          // layout-grid
        UiIcon::Home => '\u{e0f8}',           // house
        UiIcon::Back => '\u{e072}',           // chevron-left
        UiIcon::Forward => '\u{e073}',        // chevron-right
        UiIcon::Search => '\u{e154}',         // search
        UiIcon::Settings => '\u{e244}',       // settings-2
        UiIcon::Help => '\u{e082}',           // circle-help
        UiIcon::Folder => '\u{e246}',         // folder-open
        UiIcon::Clock => '\u{e1f4}',          // history
        UiIcon::Star => '\u{e179}',           // star
        UiIcon::Layers => '\u{e52e}',         // layers-2
        UiIcon::Shield => '\u{e1fe}',         // shield-check
        UiIcon::Check => '\u{e070}',          // check
        UiIcon::AlertTriangle => '\u{e192}',  // triangle-alert
        UiIcon::Info => '\u{e0fe}',           // info
        UiIcon::X => '\u{e1b1}',              // x
        UiIcon::Plus => '\u{e140}',           // plus
        UiIcon::Play => '\u{e13f}',           // play
        UiIcon::Stop => '\u{e16a}',           // square
        UiIcon::Eye => '\u{e0be}',            // eye
        UiIcon::EyeOff => '\u{e0bf}',         // eye-off
        UiIcon::ChevronRight => '\u{e073}',   // chevron-right
        UiIcon::ChevronDown => '\u{e071}',    // chevron-down
        UiIcon::Undo => '\u{e2a0}',           // undo-2
        UiIcon::Redo => '\u{e29f}',           // redo-2
        UiIcon::File => '\u{e0d0}',           // file-text
        UiIcon::Upload => '\u{e19d}',         // upload
        UiIcon::Trash => '\u{e18d}',          // trash-2
        UiIcon::RotateLeft => '\u{e14b}',     // rotate-ccw
        UiIcon::RotateRight => '\u{e14c}',    // rotate-cw
        UiIcon::ArrowUp => '\u{e04e}',        // arrow-up
        UiIcon::ArrowDown => '\u{e046}',      // arrow-down
        UiIcon::ZoomIn => '\u{e1b5}',         // zoom-in
        UiIcon::ZoomOut => '\u{e1b6}',        // zoom-out
        UiIcon::ExternalLink => '\u{e0bd}',   // external-link
        UiIcon::Copy => '\u{e0a2}',           // copy
        UiIcon::Sun => '\u{e17b}',            // sun
        UiIcon::Moon => '\u{e121}',           // moon
        UiIcon::Monitor => '\u{e120}',        // monitor
        UiIcon::Sliders => '\u{e299}',        // sliders-horizontal
        UiIcon::Lock => '\u{e535}',           // lock-keyhole
        UiIcon::SelectAll => '\u{e55d}',      // square-check
        UiIcon::Deselect => '\u{e174}',       // square-minus
        UiIcon::Contents => '\u{e12d}',       // panel-left
        UiIcon::Fullscreen => '\u{e219}',     // expand
        UiIcon::ExitFullscreen => '\u{e21f}', // shrink
        UiIcon::Image => '\u{e0f9}',          // image
        UiIcon::Save => '\u{e150}',           // save
        UiIcon::SaveCopy => '\u{e401}',       // copy-plus
        UiIcon::FitPage => '\u{e256}',        // scan
        UiIcon::FitWidth => '\u{e1c5}',       // move-horizontal
        UiIcon::FileUp => '\u{e32a}',         // file-up
        UiIcon::AddFile => '\u{e0ce}',        // file-plus-2
    };
    paint_glyph(
        painter,
        rect.center(),
        glyph,
        rect.width().min(rect.height()),
        color,
    );
}

/// Paint the exact dual-tone (Dark Slate `#1E242E` + Rust Terracotta `#C25E31`)
/// icon matching the user's uploaded RustPDF UI Icon Library sheet.
#[allow(dead_code)]
pub fn paint_icon(painter: &egui::Painter, rect: Rect, kind: IconKind, _fallback_color: Color32) {
    let w = rect.width();
    let h = rect.height();
    let c = rect.center();
    let p = |nx: f32, ny: f32| Pos2::new(rect.left() + nx * w, rect.top() + ny * h);
    let sw = (w * 0.068).clamp(1.25, 2.0);
    let ink = Stroke::new(sw, INK);
    let rust = Stroke::new(sw, RUST);
    let rust_thin = Stroke::new(sw * 0.85, RUST);
    let ink_thin = Stroke::new(sw * 0.80, INK);

    match kind {
        IconKind::Organize => {
            // 2x2 grid of 4 rust-terracotta folded pages
            for (gx, gy) in [(0.10, 0.10), (0.55, 0.10), (0.10, 0.55), (0.55, 0.55)] {
                let r = Rect::from_min_size(p(gx, gy), Vec2::new(w * 0.35, h * 0.35));
                draw_doc(
                    painter,
                    r,
                    Color32::from_rgba_premultiplied(194, 94, 49, 18),
                    rust,
                );
            }
        }
        IconKind::Merge => {
            let r1 = Rect::from_min_size(p(0.06, 0.18), Vec2::new(w * 0.35, h * 0.56));
            let r2 = Rect::from_min_size(p(0.58, 0.18), Vec2::new(w * 0.35, h * 0.56));
            draw_doc(painter, r1, FILL_TINT, ink);
            draw_doc(painter, r2, FILL_TINT, ink);
            painter.line_segment([p(0.32, 0.50), p(0.62, 0.50)], rust);
            draw_arrow_head(painter, p(0.64, 0.50), Vec2::new(1.0, 0.0), w * 0.16, rust);
        }
        IconKind::Split => {
            let r1 = Rect::from_min_size(p(0.06, 0.22), Vec2::new(w * 0.32, h * 0.56));
            let r2 = Rect::from_min_size(p(0.62, 0.22), Vec2::new(w * 0.32, h * 0.56));
            draw_doc(painter, r1, FILL_TINT, ink);
            draw_doc(painter, r2, FILL_TINT, ink);
            for y in [0.10, 0.30, 0.50, 0.70] {
                painter.line_segment([p(0.50, y), p(0.50, y + 0.12)], rust);
            }
        }
        IconKind::Extract => {
            let r = Rect::from_min_size(p(0.14, 0.12), Vec2::new(w * 0.52, h * 0.74));
            draw_doc(painter, r, FILL_TINT, ink);
            painter.line_segment([p(0.46, 0.54), p(0.88, 0.54)], rust);
            draw_arrow_head(painter, p(0.90, 0.54), Vec2::new(1.0, 0.0), w * 0.18, rust);
        }
        IconKind::Remove => {
            let r = Rect::from_min_size(p(0.18, 0.10), Vec2::new(w * 0.56, h * 0.78));
            draw_doc(painter, r, FILL_TINT, ink);
            painter.line_segment([p(0.62, 0.62), p(0.86, 0.86)], rust);
            painter.line_segment([p(0.86, 0.62), p(0.62, 0.86)], rust);
        }
        IconKind::Sort => {
            let r_back = Rect::from_min_size(p(0.16, 0.18), Vec2::new(w * 0.48, h * 0.64));
            let r_front = Rect::from_min_size(p(0.28, 0.12), Vec2::new(w * 0.54, h * 0.74));
            draw_doc(painter, r_back, WHITE, ink_thin);
            draw_doc(painter, r_front, WHITE, ink);
            painter.line_segment([p(0.46, 0.34), p(0.46, 0.72)], rust_thin);
            draw_arrow_head(
                painter,
                p(0.46, 0.32),
                Vec2::new(0.0, -1.0),
                w * 0.12,
                rust_thin,
            );
            painter.line_segment([p(0.66, 0.32), p(0.66, 0.70)], rust_thin);
            draw_arrow_head(
                painter,
                p(0.66, 0.72),
                Vec2::new(0.0, 1.0),
                w * 0.12,
                rust_thin,
            );
        }
        IconKind::Rotate => {
            let r = Rect::from_min_size(p(0.20, 0.10), Vec2::new(w * 0.60, h * 0.78));
            draw_doc(painter, r, FILL_TINT, ink);
            draw_arc_arrow(painter, p(0.50, 0.56), w * 0.16, -0.4, 4.7, rust_thin);
        }
        IconKind::ImagesToPdf => {
            let frame = Rect::from_min_size(p(0.06, 0.14), Vec2::new(w * 0.64, h * 0.56));
            painter.rect(frame, 2.0, FILL_TINT, ink, egui::StrokeKind::Middle);
            painter.circle_filled(p(0.24, 0.30), w * 0.06, INK);
            painter.line_segment([p(0.12, 0.62), p(0.32, 0.42)], ink_thin);
            painter.line_segment([p(0.32, 0.42), p(0.46, 0.54)], ink_thin);
            painter.line_segment([p(0.46, 0.54), p(0.62, 0.38)], ink_thin);
            // Overlapping rust PDF mini doc
            let mini = Rect::from_min_size(p(0.54, 0.40), Vec2::new(w * 0.38, h * 0.48));
            draw_doc(painter, mini, WHITE, rust);
        }
        IconKind::ExtractImages => {
            let r = Rect::from_min_size(p(0.14, 0.10), Vec2::new(w * 0.56, h * 0.78));
            draw_doc(painter, r, FILL_TINT, ink);
            let pic = Rect::from_min_size(p(0.24, 0.40), Vec2::new(w * 0.36, h * 0.30));
            painter.rect(pic, 1.5, WHITE, rust_thin, egui::StrokeKind::Middle);
            painter.line_segment([p(0.54, 0.54), p(0.90, 0.54)], rust);
            draw_arrow_head(painter, p(0.92, 0.54), Vec2::new(1.0, 0.0), w * 0.15, rust);
        }
        IconKind::PagesPerSheet => {
            let outer = Rect::from_min_size(p(0.14, 0.10), Vec2::new(w * 0.72, h * 0.80));
            painter.rect(outer, 2.5, FILL_TINT, ink, egui::StrokeKind::Middle);
            for (gx, gy) in [(0.22, 0.18), (0.52, 0.18), (0.22, 0.52), (0.52, 0.52)] {
                let mini = Rect::from_min_size(p(gx, gy), Vec2::new(w * 0.25, h * 0.28));
                draw_doc(painter, mini, WHITE, rust_thin);
            }
        }
        IconKind::Watermark => {
            let r = Rect::from_min_size(p(0.18, 0.10), Vec2::new(w * 0.62, h * 0.80));
            draw_doc(painter, r, FILL_TINT, ink);
            // Angled terracotta banner across middle
            let pts = vec![p(0.08, 0.62), p(0.84, 0.36), p(0.90, 0.52), p(0.14, 0.78)];
            painter.add(egui::Shape::convex_polygon(
                pts.clone(),
                WHITE,
                Stroke::NONE,
            ));
            let mut closed = pts;
            closed.push(closed[0]);
            painter.add(egui::Shape::line(closed, rust));
        }
        IconKind::PageNumbers => {
            let r = Rect::from_min_size(p(0.18, 0.10), Vec2::new(w * 0.62, h * 0.80));
            draw_doc(painter, r, FILL_TINT, ink);
            // Crisp # mark
            painter.line_segment([p(0.42, 0.26), p(0.38, 0.50)], rust_thin);
            painter.line_segment([p(0.56, 0.26), p(0.52, 0.50)], rust_thin);
            painter.line_segment([p(0.32, 0.34), p(0.62, 0.34)], rust_thin);
            painter.line_segment([p(0.30, 0.44), p(0.60, 0.44)], rust_thin);
            painter.line_segment([p(0.30, 0.68), p(0.68, 0.68)], ink_thin);
        }
        IconKind::Overlay => {
            let r_back = Rect::from_min_size(p(0.34, 0.10), Vec2::new(w * 0.52, h * 0.66));
            let r_front = Rect::from_min_size(p(0.12, 0.24), Vec2::new(w * 0.52, h * 0.66));
            draw_doc(
                painter,
                r_back,
                Color32::from_rgba_premultiplied(194, 94, 49, 20),
                rust,
            );
            draw_doc(painter, r_front, WHITE, ink);
        }
        IconKind::Sign => {
            let r = Rect::from_min_size(p(0.12, 0.10), Vec2::new(w * 0.56, h * 0.78));
            draw_doc(painter, r, FILL_TINT, ink);
            // Signature curve + rust pen
            painter.line_segment([p(0.22, 0.72), p(0.34, 0.60)], rust_thin);
            painter.line_segment([p(0.34, 0.60), p(0.46, 0.72)], rust_thin);
            painter.line_segment([p(0.58, 0.66), p(0.88, 0.30)], rust);
            painter.line_segment([p(0.54, 0.72), p(0.64, 0.68)], rust);
        }
        IconKind::Protect => {
            let r = Rect::from_min_size(p(0.14, 0.10), Vec2::new(w * 0.56, h * 0.78));
            draw_doc(painter, r, FILL_TINT, ink);
            let body = Rect::from_min_size(p(0.54, 0.56), Vec2::new(w * 0.34, h * 0.28));
            painter.rect(body, 2.0, WHITE, rust, egui::StrokeKind::Middle);
            painter.line_segment([p(0.62, 0.56), p(0.62, 0.42)], rust);
            painter.line_segment([p(0.62, 0.42), p(0.80, 0.42)], rust);
            painter.line_segment([p(0.80, 0.42), p(0.80, 0.56)], rust);
        }
        IconKind::Unlock => {
            let r = Rect::from_min_size(p(0.14, 0.10), Vec2::new(w * 0.56, h * 0.78));
            draw_doc(painter, r, FILL_TINT, ink);
            let body = Rect::from_min_size(p(0.54, 0.56), Vec2::new(w * 0.34, h * 0.28));
            painter.rect(body, 2.0, WHITE, rust, egui::StrokeKind::Middle);
            painter.line_segment([p(0.62, 0.56), p(0.62, 0.38)], rust);
            painter.line_segment([p(0.62, 0.38), p(0.80, 0.38)], rust);
            painter.line_segment([p(0.80, 0.38), p(0.80, 0.46)], rust);
        }
        IconKind::Flatten => {
            // Downward rust arrow + 3 stacked isometric diamonds
            painter.line_segment([p(0.50, 0.08), p(0.50, 0.36)], rust);
            draw_arrow_head(painter, p(0.50, 0.38), Vec2::new(0.0, 1.0), w * 0.14, rust);
            for dy in [0.46, 0.62, 0.78] {
                let pts = vec![
                    p(0.50, dy - 0.12),
                    p(0.88, dy),
                    p(0.50, dy + 0.12),
                    p(0.12, dy),
                ];
                painter.add(egui::Shape::convex_polygon(
                    pts.clone(),
                    WHITE,
                    Stroke::NONE,
                ));
                let mut closed = pts;
                closed.push(closed[0]);
                painter.add(egui::Shape::line(closed, ink));
            }
        }
        IconKind::RemoveMeta => {
            let r = Rect::from_min_size(p(0.14, 0.10), Vec2::new(w * 0.56, h * 0.78));
            draw_doc(painter, r, FILL_TINT, ink);
            // Tiny tag inside + rust X
            let tag = vec![
                p(0.28, 0.44),
                p(0.46, 0.44),
                p(0.58, 0.62),
                p(0.44, 0.76),
                p(0.28, 0.60),
            ];
            painter.add(egui::Shape::convex_polygon(
                tag.clone(),
                WHITE,
                Stroke::NONE,
            ));
            let mut closed = tag;
            closed.push(closed[0]);
            painter.add(egui::Shape::line(closed, ink_thin));
            painter.line_segment([p(0.64, 0.62), p(0.86, 0.84)], rust);
            painter.line_segment([p(0.86, 0.62), p(0.64, 0.84)], rust);
        }
        IconKind::Compress => {
            let r = Rect::from_min_size(p(0.28, 0.12), Vec2::new(w * 0.44, h * 0.76));
            draw_doc(painter, r, FILL_TINT, ink);
            painter.line_segment([p(0.06, 0.50), p(0.24, 0.50)], rust);
            draw_arrow_head(painter, p(0.26, 0.50), Vec2::new(1.0, 0.0), w * 0.13, rust);
            painter.line_segment([p(0.94, 0.50), p(0.76, 0.50)], rust);
            draw_arrow_head(painter, p(0.74, 0.50), Vec2::new(-1.0, 0.0), w * 0.13, rust);
        }
        IconKind::WebOptimize => {
            painter.circle_stroke(c, w * 0.34, ink);
            painter.line_segment([p(0.16, 0.50), p(0.84, 0.50)], ink_thin);
            painter.line_segment([p(0.50, 0.16), p(0.50, 0.84)], ink_thin);
            painter.line_segment([p(0.12, 0.76), p(0.88, 0.24)], rust);
            draw_arrow_head(
                painter,
                p(0.90, 0.22),
                Vec2::new(1.0, -0.65),
                w * 0.14,
                rust,
            );
        }
        IconKind::Crop => {
            painter.line_segment([p(0.26, 0.08), p(0.26, 0.74)], ink);
            painter.line_segment([p(0.26, 0.74), p(0.92, 0.74)], ink);
            painter.line_segment([p(0.08, 0.26), p(0.74, 0.26)], ink);
            painter.line_segment([p(0.74, 0.26), p(0.74, 0.92)], ink);
            painter.line_segment([p(0.26, 0.74), p(0.74, 0.26)], rust);
        }
        IconKind::Repair => {
            let r = Rect::from_min_size(p(0.14, 0.10), Vec2::new(w * 0.56, h * 0.78));
            draw_doc(painter, r, FILL_TINT, ink);
            painter.line_segment([p(0.54, 0.82), p(0.84, 0.50)], rust);
            painter.circle_stroke(p(0.84, 0.48), w * 0.10, rust);
        }
        IconKind::Compare => {
            let r1 = Rect::from_min_size(p(0.06, 0.20), Vec2::new(w * 0.34, h * 0.62));
            let r2 = Rect::from_min_size(p(0.60, 0.20), Vec2::new(w * 0.34, h * 0.62));
            draw_doc(painter, r1, FILL_TINT, ink);
            draw_doc(painter, r2, FILL_TINT, ink);
            painter.line_segment([p(0.32, 0.44), p(0.66, 0.44)], rust_thin);
            draw_arrow_head(
                painter,
                p(0.68, 0.44),
                Vec2::new(1.0, 0.0),
                w * 0.11,
                rust_thin,
            );
            painter.line_segment([p(0.68, 0.60), p(0.34, 0.60)], rust_thin);
            draw_arrow_head(
                painter,
                p(0.32, 0.60),
                Vec2::new(-1.0, 0.0),
                w * 0.11,
                rust_thin,
            );
        }
        IconKind::Bookmarks => {
            let book = Rect::from_min_size(p(0.18, 0.12), Vec2::new(w * 0.64, h * 0.76));
            painter.rect(book, 3.0, FILL_TINT, ink, egui::StrokeKind::Middle);
            painter.line_segment([p(0.30, 0.12), p(0.30, 0.88)], ink_thin);
            // Rust bookmark ribbon at top right
            let rib = vec![
                p(0.52, 0.12),
                p(0.70, 0.12),
                p(0.70, 0.56),
                p(0.61, 0.46),
                p(0.52, 0.56),
            ];
            painter.add(egui::Shape::convex_polygon(rib, RUST, Stroke::NONE));
        }
        IconKind::PageSize => {
            let outer = Rect::from_min_size(p(0.12, 0.12), Vec2::new(w * 0.76, h * 0.76));
            painter.rect(outer, 2.5, FILL_TINT, ink, egui::StrokeKind::Middle);
            painter.line_segment([p(0.28, 0.72), p(0.72, 0.28)], rust);
            draw_arrow_head(painter, p(0.74, 0.26), Vec2::new(1.0, -1.0), w * 0.15, rust);
            draw_arrow_head(painter, p(0.26, 0.74), Vec2::new(-1.0, 1.0), w * 0.15, rust);
        }
        IconKind::EditMeta => {
            let r = Rect::from_min_size(p(0.14, 0.10), Vec2::new(w * 0.56, h * 0.78));
            draw_doc(painter, r, FILL_TINT, ink);
            painter.line_segment([p(0.26, 0.40), p(0.56, 0.40)], ink_thin);
            painter.line_segment([p(0.26, 0.56), p(0.52, 0.56)], ink_thin);
            painter.line_segment([p(0.56, 0.82), p(0.86, 0.50)], rust);
            painter.line_segment([p(0.52, 0.86), p(0.60, 0.82)], rust);
        }
        IconKind::PdfToImages => {
            // Document on left, rust arrow to framed image on right
            let r = Rect::from_min_size(p(0.10, 0.14), Vec2::new(w * 0.42, h * 0.72));
            draw_doc(painter, r, FILL_TINT, ink);
            let img = Rect::from_min_size(p(0.54, 0.34), Vec2::new(w * 0.36, h * 0.42));
            painter.rect(img, 2.0, WHITE, ink, egui::StrokeKind::Middle);
            painter.circle_filled(p(0.65, 0.46), w * 0.045, RUST);
            painter.line_segment([p(0.58, 0.68), p(0.68, 0.56)], rust);
            painter.line_segment([p(0.68, 0.56), p(0.84, 0.68)], rust);
            painter.line_segment([p(0.40, 0.28), p(0.70, 0.28)], rust);
            draw_arrow_head(painter, p(0.72, 0.28), Vec2::new(1.0, 0.0), w * 0.13, rust);
        }
        IconKind::PdfToText => {
            // Document with clean horizontal text lines and rust cursor bar
            let r = Rect::from_min_size(p(0.16, 0.10), Vec2::new(w * 0.68, h * 0.80));
            draw_doc(painter, r, FILL_TINT, ink);
            painter.line_segment([p(0.28, 0.36), p(0.70, 0.36)], ink_thin);
            painter.line_segment([p(0.28, 0.50), p(0.72, 0.50)], ink_thin);
            painter.line_segment([p(0.28, 0.64), p(0.58, 0.64)], ink_thin);
            painter.line_segment([p(0.66, 0.58), p(0.66, 0.76)], rust);
            painter.line_segment([p(0.61, 0.58), p(0.71, 0.58)], rust);
            painter.line_segment([p(0.61, 0.76), p(0.71, 0.76)], rust);
        }
        IconKind::View => {
            // Document with a focused reading lens
            let r = Rect::from_min_size(p(0.16, 0.10), Vec2::new(w * 0.68, h * 0.80));
            draw_doc(painter, r, FILL_TINT, ink);
            painter.line_segment([p(0.28, 0.30), p(0.70, 0.30)], ink_thin);
            painter.line_segment([p(0.28, 0.42), p(0.58, 0.42)], ink_thin);
            painter.circle_stroke(p(0.48, 0.58), w * 0.13, rust);
            painter.line_segment([p(0.58, 0.68), p(0.70, 0.80)], rust);
            painter.circle_filled(p(0.48, 0.58), w * 0.04, RUST);
        }
        IconKind::Redact => {
            // Document with solid redacted black bars and rust warning strike
            let r = Rect::from_min_size(p(0.16, 0.10), Vec2::new(w * 0.68, h * 0.80));
            draw_doc(painter, r, FILL_TINT, ink);
            painter.line_segment([p(0.28, 0.32), p(0.68, 0.32)], ink_thin);
            painter.rect_filled(Rect::from_min_max(p(0.26, 0.42), p(0.72, 0.54)), 1.0, INK);
            painter.rect_filled(Rect::from_min_max(p(0.26, 0.60), p(0.58, 0.72)), 1.0, INK);
            painter.line_segment([p(0.22, 0.78), p(0.76, 0.24)], rust);
        }
        IconKind::Upload => {
            // Cloud outline + rust upward arrow
            painter.circle_stroke(p(0.32, 0.56), w * 0.18, ink);
            painter.circle_stroke(p(0.50, 0.42), w * 0.22, ink);
            painter.circle_stroke(p(0.68, 0.56), w * 0.18, ink);
            painter.rect_filled(Rect::from_min_max(p(0.24, 0.48), p(0.76, 0.74)), 0.0, WHITE);
            painter.line_segment([p(0.22, 0.74), p(0.78, 0.74)], ink_thin);
            painter.line_segment([p(0.50, 0.70), p(0.50, 0.38)], rust);
            draw_arrow_head(painter, p(0.50, 0.34), Vec2::new(0.0, -1.0), w * 0.16, rust);
        }
        IconKind::RustPdfLogo => {
            // Signature RustPDF hexagonal shutter logo in rust-terracotta
            let r_out = w * 0.44;
            let r_in = w * 0.20;
            let mut hex = Vec::with_capacity(6);
            for i in 0..6 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_3 - std::f32::consts::FRAC_PI_6;
                hex.push(Pos2::new(c.x + r_out * a.cos(), c.y + r_out * a.sin()));
            }
            painter.add(egui::Shape::convex_polygon(hex, RUST, Stroke::NONE));
            let mut inner = Vec::with_capacity(6);
            for i in 0..6 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_3 - std::f32::consts::FRAC_PI_6;
                inner.push(Pos2::new(c.x + r_in * a.cos(), c.y + r_in * a.sin()));
            }
            painter.add(egui::Shape::convex_polygon(inner, WHITE, Stroke::NONE));
        }
    }
}

/// Glyphs from the bundled subset of lucide-static 0.468.0.
#[derive(Clone, Copy)]
pub enum LibraryIcon {
    Tool(IconKind),
    Home,
    Star,
    Recent,
    Organize,
    Convert,
    Optimize,
    Security,
    Batch,
    Settings,
}

pub fn paint_library(
    p: &egui::Painter,
    center: Pos2,
    icon: LibraryIcon,
    size: f32,
    color: Color32,
) {
    let glyph = match icon {
        LibraryIcon::Tool(IconKind::Organize) => '\u{e104}', // layout-grid
        LibraryIcon::Tool(IconKind::Merge) => '\u{e443}',    // merge
        LibraryIcon::Tool(IconKind::Split) => '\u{e444}',    // split
        LibraryIcon::Tool(IconKind::Compress) => '\u{e21f}', // shrink
        LibraryIcon::Tool(IconKind::Protect) => '\u{e535}',  // lock-keyhole
        LibraryIcon::Tool(IconKind::Unlock) => '\u{e536}',   // lock-keyhole-open
        LibraryIcon::Tool(IconKind::Rotate) => '\u{e14c}',   // rotate-cw
        LibraryIcon::Tool(IconKind::Remove) => '\u{e0cb}',   // file-minus-2
        LibraryIcon::Tool(IconKind::Extract) => '\u{e0cc}',  // file-output
        LibraryIcon::Tool(IconKind::Sort) => '\u{e04a}',     // arrow-down-up
        LibraryIcon::Tool(IconKind::ImagesToPdf) => '\u{e5c8}', // images
        LibraryIcon::Tool(IconKind::ExtractImages) => '\u{e540}', // image-down
        LibraryIcon::Tool(IconKind::Watermark) => '\u{e3be}', // stamp
        LibraryIcon::Tool(IconKind::PageNumbers) => '\u{e0f2}', // hash
        LibraryIcon::Tool(IconKind::Overlay) => '\u{e52e}',  // layers-2
        LibraryIcon::Tool(IconKind::Sign) => '\u{e5f6}',     // signature
        LibraryIcon::Tool(IconKind::Crop) => '\u{e0af}',     // crop
        LibraryIcon::Tool(IconKind::PagesPerSheet) => '\u{e1c0}', // layout-dashboard
        LibraryIcon::Tool(IconKind::PageSize) => '\u{e2eb}', // scaling
        LibraryIcon::Tool(IconKind::Flatten) => '\u{e52d}',  // layers
        LibraryIcon::Tool(IconKind::RemoveMeta) => '\u{e0d2}', // file-x-2
        LibraryIcon::Tool(IconKind::EditMeta) => '\u{e5a4}', // file-sliders
        LibraryIcon::Tool(IconKind::Bookmarks) => '\u{e064}', // bookmark
        LibraryIcon::Tool(IconKind::Repair) => '\u{e318}',   // file-cog
        LibraryIcon::Tool(IconKind::Compare) => '\u{e319}',  // file-diff
        LibraryIcon::Tool(IconKind::WebOptimize) => '\u{e0eb}', // globe
        LibraryIcon::Tool(IconKind::PdfToImages) => '\u{e31c}', // file-image
        LibraryIcon::Tool(IconKind::PdfToText) => '\u{e53c}', // scan-text
        LibraryIcon::Tool(IconKind::View) => '\u{e54e}',     // book-open-text
        LibraryIcon::Tool(IconKind::Redact) => '\u{e28e}',   // eraser
        LibraryIcon::Tool(IconKind::Upload) => '\u{e19d}',   // upload
        LibraryIcon::Tool(IconKind::RustPdfLogo) => '\u{e0c4}', // file
        LibraryIcon::Home => '\u{e0f8}',                     // house
        LibraryIcon::Star => '\u{e179}',                     // star
        LibraryIcon::Recent => '\u{e1f4}',                   // history
        LibraryIcon::Organize => '\u{e12f}',                 // panels-top-left
        LibraryIcon::Convert => '\u{e249}',                  // arrow-left-right
        LibraryIcon::Optimize => '\u{e299}',                 // sliders-horizontal
        LibraryIcon::Security => '\u{e1fe}',                 // shield-check
        LibraryIcon::Batch => '\u{e52d}',                    // layers
        LibraryIcon::Settings => '\u{e244}',                 // settings-2
    };
    paint_glyph(p, center, glyph, size, color);
}

fn paint_glyph(p: &egui::Painter, center: Pos2, glyph: char, size: f32, color: Color32) {
    let font = egui::FontId::new(size, egui::FontFamily::Name("lucide".into()));
    p.text(
        center,
        egui::Align2::CENTER_CENTER,
        glyph.to_string(),
        font,
        color,
    );
}

pub fn paint_page_action(painter: &egui::Painter, center: Pos2, icon: UiIcon, color: Color32) {
    let icon = match icon {
        UiIcon::Check => UiIcon::SelectAll,
        UiIcon::X => UiIcon::Deselect,
        other => other,
    };
    paint_ui_icon(
        painter,
        Rect::from_center_size(center, Vec2::splat(20.0)),
        icon,
        color,
    );
}
