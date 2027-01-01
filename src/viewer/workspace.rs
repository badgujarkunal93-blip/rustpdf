use super::*;
use crate::app::{viewer_tools, Tool};
use egui::{pos2, vec2, Align2, FontId, Ui};
use UiIcon::*;

#[derive(Default, PartialEq, Copy, Clone)]
enum Panel {
    #[default]
    Tools,
    Read,
    Convert,
    Sign,
    Info,
}

#[derive(Default)]
pub(super) struct Desk {
    panel: Panel,
    action: Option<ViewerAction>,
    search: String,
    focus: bool,
    pub(super) find: bool,
    pub(super) pan: bool,
    more: bool,
}

pub(super) fn surface(dark: bool) -> Color32 {
    Ink::new(dark).panel
}
struct Ink {
    bg: Color32,
    panel: Color32,
    line: Color32,
    fg: Color32,
    muted: Color32,
    blue: Color32,
    hover: Color32,
}
impl Ink {
    fn new(dark: bool) -> Self {
        let c = |a, b| {
            let n: u32 = if dark { a } else { b };
            Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
        };
        Self {
            bg: c(0x1d1d20, 0xe9e9ec),
            panel: c(0x252529, 0xffffff),
            line: c(0x35353b, 0xe6e6ea),
            fg: c(0xededf0, 0x222226),
            muted: c(0xbcbcc4, 0x575761),
            blue: c(0x72aaff, 0x1466db),
            hover: c(0x38383f, 0xf0f0f3),
        }
    }
    fn button(&self, ui: &mut Ui, r: Rect, icon: UiIcon, name: &str, on: bool) -> bool {
        let resp = ui
            .interact(r, ui.id().with((name, r.left().to_bits())), Sense::click())
            .on_hover_text(name)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if on || resp.hovered() {
            ui.painter().rect_filled(
                r,
                7.,
                if on {
                    self.blue.gamma_multiply(0.18)
                } else {
                    self.hover
                },
            );
        }
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
        let c = if !ui.is_enabled() {
            self.muted.gamma_multiply(0.5)
        } else if on {
            self.blue
        } else {
            self.fg
        };
        let line = |points: &[(f32, f32)]| {
            ui.painter().add(egui::Shape::line(
                points
                    .iter()
                    .map(|&(x, y)| r.center() + vec2(x, y))
                    .collect(),
                Stroke::new(1.55_f32, c),
            ));
        };
        match icon {
            SelectAll => {
                line(&[(-7., -8.), (8., -2.), (1., 0.), (-2., 7.), (-7., -8.)]);
                line(&[(1., 0.), (7., 7.)]);
            }
            Tools => {
                ui.painter().rect_stroke(
                    Rect::from_center_size(r.center(), vec2(17., 15.)),
                    3.,
                    Stroke::new(1.55_f32, c),
                    StrokeKind::Middle,
                );
                line(&[(-2., -7.), (-2., 7.)]);
            }
            Monitor => {
                line(&[
                    (-5., 1.),
                    (-5., -5.),
                    (-4., -6.),
                    (-2., -6.),
                    (-2., -2.),
                    (-2., -8.),
                    (0., -9.),
                    (1., -8.),
                    (1., -2.),
                    (1., -6.),
                    (3., -7.),
                    (4., -6.),
                    (4., -1.),
                    (4., -4.),
                    (6., -5.),
                    (7., -4.),
                    (7., 3.),
                    (5., 7.),
                    (2., 8.),
                    (-2., 8.),
                    (-5., 6.),
                    (-9., 0.),
                    (-8., -2.),
                    (-5., 1.),
                ]);
            }
            ArrowUp => line(&[(-6., 3.), (0., -3.), (6., 3.)]),
            ArrowDown => line(&[(-6., -3.), (0., 3.), (6., -3.)]),
            Contents => line(&[
                (-6., 8.),
                (-6., -8.),
                (6., -8.),
                (6., 8.),
                (0., 4.),
                (-6., 8.),
            ]),
            Sliders => {
                line(&[
                    (-7., 7.),
                    (-6., 3.),
                    (5., -8.),
                    (8., -5.),
                    (-3., 6.),
                    (-7., 7.),
                ]);
                line(&[(2., -5.), (5., -2.)]);
            }
            _ => icons::paint_ui_icon(
                ui.painter(),
                Rect::from_center_size(r.center(), Vec2::splat(18.)),
                icon,
                c,
            ),
        }
        resp.clicked()
    }
}
fn region(ui: &mut Ui, id: &str, r: Rect) -> Ui {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(id)
            .max_rect(r)
            .layout(Layout::top_down(Align::Min)),
    );
    child.set_clip_rect(r.intersect(ui.clip_rect()));
    child
}
fn window_buttons(ui: &Ui) -> f32 {
    if !ui.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
        126.
    } else {
        0.
    }
}

fn label(ui: &Ui, p: Pos2, s: &str, size: f32, c: Color32) {
    ui.painter()
        .text(p, Align2::LEFT_CENTER, s, FontId::proportional(size), c);
}
impl Editor {
    pub(in crate::viewer) fn panning(&self) -> bool {
        self.desk.pan && !self.open && !self.edit
    }
    fn mode(&mut self, panel: Panel, edit: bool, pan: bool) {
        if !self.commit() {
            return;
        }
        self.open = false;
        self.edit = edit;
        self.drag = None;
        self.selection.clear();
        self.message.clear();
        self.desk.pan = pan;
        self.desk.panel = panel;
        self.desk.search.clear();
    }
}
impl ViewerState {
    pub(crate) fn take_action(&mut self) -> Option<ViewerAction> {
        self.editor.desk.action.take()
    }
    pub(crate) fn focus_tools(&mut self) {
        self.editor.desk.focus = true;
    }
    pub(in crate::viewer) fn workspace(&mut self, ui: &mut Ui, shortcuts: bool) {
        let dark = theme::tokens(ui.ctx()).dark;
        let ink = Ink::new(dark);
        let r = ui.available_rect_before_wrap();
        let w = r.width();
        ui.style_mut()
            .text_styles
            .insert(egui::TextStyle::Button, crate::theme::font_emphasis(14.));
        ui.style_mut()
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(14.));
        let spacing = ui.spacing().item_spacing.y;
        ui.spacing_mut().item_spacing.y = 0.;
        let (header, _) = ui.allocate_exact_size(vec2(w, 90.), Sense::hover());
        let mut bar = region(ui, "document bar", header);
        self.header(&mut bar, header, &ink, dark);
        if let Some(page) = self.editor.ui(ui, self.path.clone().unwrap(), shortcuts) {
            self.jump_to_page(page)
        }
        ui.spacing_mut().item_spacing.y = spacing;
        let body = ui.available_rect_before_wrap();
        if body.height() < 100. {
            return;
        }
        ui.allocate_rect(body, Sense::hover());
        let mut canvas = body;
        canvas.max.x -= 52.;
        let rail = Rect::from_min_max(canvas.right_top(), body.max);
        let mut controls = region(ui, "view rail", rail);
        self.rail(&mut controls, rail, &ink);
        let panel = self.editor.desk.panel;
        if self.sidebar_open && w < 830. && panel != Panel::Read {
            self.sidebar_open = false;
        }
        if self.editor.desk.panel != Panel::Read && w > 480. {
            let side =
                Rect::from_min_size(body.min, vec2((w * 0.32).clamp(222., 302.), body.height()));
            canvas.min.x = side.right();
            let mut left = region(ui, "tools panel", side);
            self.tools_panel(&mut left, side, &ink, panel);
        }
        if self.sidebar_open {
            let sw = (canvas.width() * 0.35).clamp(178., 258.);
            canvas.max.x -= sw;
            let right = Rect::from_min_size(canvas.right_top(), vec2(sw, body.height()));
            let mut sidebar = region(ui, "navigation", right);
            self.sidebar_ui(&mut sidebar, sw, body.height());
        }
        let mut pages = region(ui, "document", canvas);
        self.pages_ui(&mut pages, canvas.width(), canvas.height());
        self.dock(ui, canvas, &ink);
    }
    pub(crate) fn home_tabs(&mut self, ui: &mut Ui) {
        let k = Ink::new(theme::tokens(ui.ctx()).dark);
        let (_, r) = ui.allocate_space(vec2(ui.available_width(), 36.));
        ui.painter().rect_filled(r, 0., k.bg);
        self.tabs(ui, r, &k, true);
    }
    fn tabs(&mut self, ui: &mut Ui, r: Rect, k: &Ink, home: bool) {
        let p = ui.painter().clone();
        let rect = |x, y, w, h| Rect::from_min_size(r.min + vec2(x, y), vec2(w, h));
        let radius = CornerRadius {
            nw: 8,
            ne: 8,
            ..Default::default()
        };
        let h = rect(6., 4., 102., 32.);
        let resp = ui
            .interact(h, ui.id().with("home_tab"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Home"));
        if home || resp.hovered() {
            p.rect_filled(h, radius, if home { k.panel } else { k.hover });
        }
        icons::paint_ui_icon(&p, rect(19., 11., 18., 18.), Home, k.fg);
        label(ui, r.min + vec2(45., 20.), "Home", 15., k.fg);
        if resp.clicked() {
            self.editor.desk.action = Some(ViewerAction::Navigate(Tool::Home));
        }
        let mut x = 112.;
        let reserve = if window_buttons(ui) > 0. {
            126. + if home { 0. } else { 46. }
        } else {
            0.
        };
        let available = (r.width() - 276. - reserve).max(110.);
        let count = self.tabs.len();
        let visible = ((available / 120.) as usize).max(1);
        let current = self
            .tabs
            .iter()
            .position(|t| Some(&t.1) == self.path.as_ref())
            .unwrap_or(0);
        let start = current
            .saturating_sub(visible / 2)
            .min(count.saturating_sub(visible));
        for (id, path, dirty) in self.tabs.iter().skip(start).take(visible) {
            let active = !home && Some(path) == self.path.as_ref();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let title = format!("{}{}", if *dirty { "•  " } else { "" }, name);
            let tw = (p
                .layout_no_wrap(title.clone(), FontId::proportional(15.), k.fg)
                .size()
                .x
                + 80.)
                .min((available / count.min(visible) as f32).min(410.));
            let tab = rect(x, 4., tw, 32.);
            let resp = ui
                .interact(
                    rect(x, 4., tw - 34., 32.),
                    ui.id().with(("pdf_tab", id)),
                    Sense::click(),
                )
                .on_hover_text(path.display().to_string())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &title));
            if active || resp.hovered() {
                p.rect_filled(tab, radius, if active { k.panel } else { k.hover });
            }
            if resp.clicked() {
                self.editor.desk.action = Some(ViewerAction::Select(*id));
            }
            crate::ui_kit::pdf_badge(&p, r.min + vec2(x + 19., 20.));
            let mut job =
                egui::text::LayoutJob::simple_singleline(title, FontId::proportional(15.), k.fg);
            job.wrap = egui::text::TextWrapping::truncate_at_width(tw - 70.);
            let galley = p.layout_job(job);
            p.galley(
                r.min + vec2(x + 36., 20. - galley.size().y / 2.),
                galley,
                k.fg,
            );
            if k.button(
                ui,
                rect(x + tw - 32., 6., 28., 28.),
                X,
                "Close document",
                false,
            ) {
                self.editor.desk.action = Some(ViewerAction::Close(*id));
            }
            x += tw;
        }
        if count > visible {
            let next = (current + 1) % count;
            if k.button(ui, rect(x, 0., 32., 36.), ArrowDown, "Next document", false) {
                self.editor.desk.action = Some(ViewerAction::Select(self.tabs[next].0));
            }
            x += 32.;
        }
        if k.button(
            ui,
            rect(x + 5., 0., 36., 36.),
            Plus,
            "Open PDF (Ctrl+O)",
            false,
        ) {
            self.editor.desk.action = Some(ViewerAction::Open);
        }
        if window_buttons(ui) > 0. {
            let end = r.right() - window_buttons(ui) - if home { 0. } else { 84. };
            let drag =
                Rect::from_min_max(r.min + vec2(x + 42., 4.), egui::pos2(end, r.top() + 36.));
            let response = ui.interact(drag, ui.id().with("window_drag"), Sense::click_and_drag());
            let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            use egui::ViewportCommand as Cmd;
            if response.double_clicked() {
                ui.ctx().send_viewport_cmd(Cmd::Maximized(!maximized));
            } else if response.drag_started_by(egui::PointerButton::Primary) {
                ui.ctx().send_viewport_cmd(Cmd::StartDrag);
            }
            for (i, name) in [
                "Minimize",
                if maximized { "Restore" } else { "Maximize" },
                "Close window",
            ]
            .iter()
            .enumerate()
            {
                let cell = rect(r.width() - 126. + i as f32 * 42., 0., 42., 36.);
                let button = ui
                    .interact(cell, ui.id().with(name), Sense::click())
                    .on_hover_text(*name);
                let mut color = k.fg;
                if button.hovered() {
                    p.rect_filled(
                        cell,
                        0.,
                        if i == 2 {
                            color = Color32::WHITE;
                            Color32::from_rgb(196, 43, 28)
                        } else {
                            k.hover
                        },
                    );
                }
                let c = cell.center();
                let stroke = Stroke::new(1.2_f32, color);
                let square = Rect::from_center_size(c, vec2(10., 10.));
                match i {
                    0 => {
                        p.line_segment([c - vec2(5., 0.), c + vec2(5., 0.)], stroke);
                    }
                    1 => {
                        if maximized {
                            p.line(
                                vec![
                                    c + vec2(-3., -5.),
                                    c + vec2(-3., -7.),
                                    c + vec2(7., -7.),
                                    c + vec2(7., 3.),
                                    c + vec2(5., 3.),
                                ],
                                stroke,
                            );
                        }
                        p.rect_stroke(square, 1., stroke, egui::StrokeKind::Inside);
                    }
                    _ => {
                        p.line_segment([square.min, square.max], stroke);
                        p.line_segment([square.left_bottom(), square.right_top()], stroke);
                    }
                }
                if button.clicked() {
                    ui.ctx().send_viewport_cmd(match i {
                        0 => Cmd::Minimized(true),
                        1 => Cmd::Maximized(!maximized),
                        _ => Cmd::Close,
                    });
                }
            }
        }
    }
    fn header(&mut self, ui: &mut Ui, r: Rect, k: &Ink, dark: bool) {
        let w = r.width();
        let at = |x, y| r.min + vec2(x, y);
        let rect = |x, y, a, b| Rect::from_min_size(at(x, y), vec2(a, b));
        let p = ui.painter().clone();
        p.rect_filled(r, 0., k.bg);
        p.rect_filled(rect(0., 36., w, 54.), 0., k.panel);
        p.hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1_f32, k.line));
        self.tabs(ui, r, k, false);
        let path = self.path.as_ref().unwrap();
        let e = &mut self.editor;
        if k.button(
            ui,
            rect(w - window_buttons(ui) - 81., 0., 36., 36.),
            Help,
            "Keyboard shortcuts",
            false,
        ) {
            e.desk.action = Some(ViewerAction::Help)
        }
        if k.button(
            ui,
            rect(w - window_buttons(ui) - 41., 0., 36., 36.),
            if dark { Sun } else { Moon },
            "Switch theme",
            false,
        ) {
            e.desk.action = Some(ViewerAction::Theme)
        }
        let palette = theme::tokens(ui.ctx());
        let compact = w < 780.;
        let gap = if compact { 4. } else { 8. };
        let divider_gap = if compact { 8. } else { 12. };
        let menu = rect(12., 46., if compact { 34. } else { 82. }, 34.);
        let toggle = ui
            .interact(menu, ui.id().with("menu"), Sense::click())
            .on_hover_text("Toggle tools")
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if toggle.hovered() {
            p.rect_filled(menu, 8., k.hover);
        }
        icons::paint_ui_icon(&p, rect(20., 54., 18., 18.), Tools, k.fg);
        if toggle.clicked() {
            e.desk.panel = if e.desk.panel == Panel::Read {
                Panel::Tools
            } else {
                Panel::Read
            };
        }
        if !compact {
            label(ui, at(46., 62.), "Menu", 14., k.fg);
        }
        p.vline(
            menu.right() + divider_gap,
            at(0., 51.).y..=at(0., 75.).y,
            Stroke::new(1_f32, k.line),
        );
        let mut x = menu.right() - r.left() + 2. * divider_gap;
        for (title, mode) in [
            ("All tools", Panel::Tools),
            ("Read", Panel::Read),
            ("Edit", Panel::Read),
            ("Convert", Panel::Convert),
            ("E-Sign", Panel::Sign),
        ] {
            let edit = title == "Edit";
            let active = if e.edit {
                edit
            } else {
                !edit && e.desk.panel == mode
            };
            let width = p
                .layout_no_wrap(title.into(), theme::font_emphasis(14.), k.fg)
                .size()
                .x
                .ceil()
                + if compact { 16. } else { 28. };
            if x + width > w - 126. {
                break;
            }
            let b = rect(x, 46., width, 34.);
            let resp = ui
                .interact(b, ui.id().with(title), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
            if active || resp.hovered() {
                p.rect_filled(b, 9., if active { palette.accent_soft } else { k.hover });
            }
            p.text(
                b.center() - vec2(0., 1.),
                Align2::CENTER_CENTER,
                title,
                if active {
                    theme::font_emphasis(14.)
                } else {
                    FontId::proportional(15.)
                },
                if active { palette.accent } else { k.fg },
            );
            if resp.clicked() {
                e.mode(mode, edit, false);
            }
            x += width + gap;
        }
        let sw = (w - x - 152.).min(288.);
        if sw > 125. || e.desk.focus || !e.desk.search.is_empty() {
            let sw = if sw <= 125. { (w - 150.).min(288.) } else { sw };
            let b = rect(w - 136. - sw, 45., sw, 36.);
            p.rect_filled(b, 18., k.hover);
            icons::paint_ui_icon(
                &p,
                Rect::from_center_size(b.left_center() + vec2(19., 0.), Vec2::splat(16.)),
                Search,
                k.muted,
            );
            let response = ui.put(
                Rect::from_min_max(b.min + vec2(34., 3.), b.max - vec2(12., 3.)),
                egui::TextEdit::singleline(&mut e.desk.search)
                    .frame(false)
                    .hint_text("Find tools and commands")
                    .desired_width(sw),
            );
            if std::mem::take(&mut e.desk.focus) {
                response.request_focus();
                e.desk.panel = Panel::Tools;
            }
            if response.changed() {
                e.desk.panel = Panel::Tools;
            }
            if sw > 255. && e.desk.search.is_empty() && !response.has_focus() {
                label(ui, b.right_center() - vec2(47., 0.), "Ctrl K", 12., k.muted);
            }
        }
        if k.button(
            ui,
            rect(w - 124., 45., 36., 36.),
            Info,
            "Document information",
            e.desk.panel == Panel::Info,
        ) {
            e.desk.panel = Panel::Info;
        }
        if k.button(
            ui,
            rect(w - 84., 45., 36., 36.),
            Save,
            "Export PDF (Ctrl+S)",
            false,
        ) {
            e.export(ui.ctx(), path);
        }
        if k.button(
            ui,
            rect(w - 44., 45., 36., 36.),
            if self.fullscreen {
                ExitFullscreen
            } else {
                Fullscreen
            },
            "Toggle full screen",
            false,
        ) {
            self.toggle_fullscreen(ui.ctx());
        }
    }
    fn tools_panel(&mut self, ui: &mut Ui, r: Rect, k: &Ink, panel: Panel) {
        let e = &mut self.editor;
        let p = ui.painter().clone();
        p.rect_filled(r, 0., k.panel);
        p.vline(r.right() - 0.5, r.y_range(), Stroke::new(1_f32, k.line));
        let title = match panel {
            Panel::Convert => "Convert",
            Panel::Sign => "E-Sign",
            Panel::Info => "Document information",
            _ => "All tools",
        };
        ui.painter().text(
            r.min + vec2(18., 27.),
            Align2::LEFT_CENTER,
            title,
            crate::theme::font_emphasis(17.),
            k.fg,
        );
        if k.button(
            ui,
            Rect::from_center_size(r.right_top() + vec2(-26., 27.), Vec2::splat(32.)),
            X,
            "Close panel",
            false,
        ) {
            e.desk.panel = Panel::Read;
            e.desk.search.clear();
        }
        ui.add_space(54.);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if panel == Panel::Info {
                    ui.add_space(8.);
                    egui::Frame::new().inner_margin(16).show(ui, |ui| {
                        ui.label(self.path.as_ref().unwrap().display().to_string());
                        ui.separator();
                        ui.label(format!("{} pages", self.total_pages));
                        ui.label(format!("{:.2} MB", self.file_size as f64 / 1e6));
                        let (a, b) = self.page_sizes[self.current_page];
                        ui.label(format!("{a:.1} × {b:.1} pt"));
                    });
                    return;
                }
                let q = e.desk.search.trim().to_lowercase();
                let mut rows = vec![];
                use Tool::*;
                let first = [
                    Sign,
                    ImagesToPdf,
                    Merge,
                    Organize,
                    PdfToText,
                    Protect,
                    Redact,
                    Compress,
                    Split,
                    Bookmarks,
                ];
                for tool in first.into_iter().chain(
                    viewer_tools()
                        .map(|m| m.0)
                        .filter(|t| !first.contains(t) && *t != View),
                ) {
                    if panel == Panel::Convert
                        && !matches!(tool, ImagesToPdf | PdfToText | PdfToImages | ExtractImages)
                    {
                        continue;
                    }
                    if panel == Panel::Sign && tool != Sign {
                        continue;
                    }
                    if let Some((_, icon, title)) = viewer_tools().find(|m| m.0 == tool) {
                        let name = match tool {
                            Sign => "Sign a PDF",
                            ImagesToPdf => "Create a PDF",
                            Merge => "Combine files",
                            Organize => "Organize pages",
                            Protect => "Protect a PDF",
                            Redact => "Redact a PDF",
                            Compress => "Compress a PDF",
                            _ => title,
                        };
                        if format!("{title} {name}").to_lowercase().contains(&q) {
                            rows.push((name, Some(icon), tool));
                        }
                    }
                }
                if panel == Panel::Tools {
                    for (i, title) in [(0, "Export a PDF"), (2, "Edit a PDF"), (6, "Find text")] {
                        if title.to_lowercase().contains(&q) {
                            rows.insert(i.min(rows.len()), (title, None, View));
                        }
                    }
                }
                if rows.is_empty() {
                    ui.label("    No matching tools");
                }
                ui.spacing_mut().item_spacing.y = 0.;
                let colors = [
                    k.blue,
                    Color32::from_rgb(164, 119, 246),
                    Color32::from_rgb(230, 91, 159),
                    Color32::from_rgb(235, 84, 83),
                    k.blue,
                    Color32::from_rgb(38, 176, 135),
                    Color32::from_rgb(234, 142, 53),
                ];
                for (i, (title, icon, tool)) in rows.into_iter().enumerate() {
                    if i == 13 && !e.desk.more && q.is_empty() {
                        ui.add_space(8.);
                        ui.horizontal(|ui| {
                            ui.add_space(18.);
                            if ui.link("View more").clicked() {
                                e.desk.more = true;
                            }
                        });
                        break;
                    }
                    let (b, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 44.5), Sense::click());
                    if resp.hovered() {
                        ui.painter()
                            .rect_filled(b.shrink2(vec2(8., 2.)), 7., k.hover);
                    }
                    let ir =
                        Rect::from_center_size(b.left_center() + vec2(26., 0.), Vec2::splat(21.));
                    let c = match tool {
                        Protect | Merge | PdfToImages => k.blue,
                        Sign | Bookmarks => colors[1],
                        Compress | Redact | ImagesToPdf => colors[3],
                        Organize | PdfToText => colors[5],
                        _ => colors[i % colors.len()],
                    };
                    if let Some(icon) = icon {
                        icons::paint_icon_mono(ui.painter(), ir, icon, c)
                    } else {
                        icons::paint_ui_icon(
                            ui.painter(),
                            ir,
                            match title {
                                "Export a PDF" => SaveCopy,
                                "Find text" => Search,
                                _ => Sliders,
                            },
                            c,
                        )
                    }
                    label(ui, b.left_center() + vec2(55., 0.), title, 15., k.fg);
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title)
                    });
                    if resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        match title {
                            "Edit a PDF" => e.mode(Panel::Read, true, false),
                            "Find text" => e.desk.find = true,
                            "Export a PDF" => e.export(ui.ctx(), self.path.as_ref().unwrap()),
                            _ => e.desk.action = Some(ViewerAction::Navigate(tool)),
                        }
                    }
                }
            });
    }
    fn rail(&mut self, ui: &mut Ui, r: Rect, k: &Ink) {
        ui.painter().rect_filled(r, 0., k.panel);
        let step = (r.height() / 14.).min(40.);
        let cell = |y: f32| Rect::from_center_size(pos2(r.center().x, y), vec2(38., step - 2.));
        let mut y = r.top() + step * 0.65;
        for (icon, name, tab) in [
            (Search, "Find in PDF", None),
            (Contents, "Bookmarks", Some(SidebarTab::Toc)),
            (Layers, "Page thumbnails", Some(SidebarTab::Thumbnails)),
            (Sliders, "Edit text boxes", None),
        ] {
            let active = tab.map_or(
                if name == "Find in PDF" {
                    self.editor.open
                } else {
                    self.editor.edit
                },
                |t| self.sidebar_open && self.sidebar_tab == t,
            );
            if k.button(ui, cell(y), icon, name, active) {
                if let Some(tab) = tab {
                    self.sidebar_open = !active;
                    if self.sidebar_open && ui.ctx().screen_rect().width() < 830. {
                        self.editor.desk.panel = Panel::Read;
                    }
                    self.sidebar_tab = tab;
                } else if name == "Find in PDF" {
                    if active {
                        self.editor.open = false
                    } else {
                        self.editor.desk.find = true
                    }
                } else {
                    self.editor.mode(Panel::Read, !active, false);
                }
            }
            y += step;
        }
        y = r.bottom() - step * 8.35;
        let input = ui.put(
            cell(y).shrink2(vec2(0., (step - 28.).max(0.) / 2.)),
            egui::TextEdit::singleline(&mut self.page_input)
                .horizontal_align(Align::Center)
                .desired_width(38.),
        );
        self.page_input_has_focus = input.has_focus();
        if input.lost_focus() {
            self.apply_page_input();
        }
        y += step * 0.75;
        ui.painter().text(
            cell(y).center(),
            Align2::CENTER_CENTER,
            self.total_pages.to_string(),
            FontId::proportional(13.),
            k.muted,
        );
        y += step;
        if k.button(ui, cell(y), ArrowUp, "Previous page", false) {
            self.jump_to_page(self.current_page.saturating_sub(1));
        }
        y += step;
        if k.button(ui, cell(y), ArrowDown, "Next page", false) {
            self.jump_to_page(self.current_page + 1);
        }
        y += step;
        ui.painter().text(
            cell(y).center(),
            Align2::CENTER_CENTER,
            format!("{:.0}%", self.last_scale * 100.),
            crate::theme::font_emphasis(12.),
            k.fg,
        );
        y += step;
        let fit = self.zoom_mode == ZoomMode::FitPage;
        if k.button(
            ui,
            cell(y),
            if fit { FitWidth } else { FitPage },
            "Fit width / page",
            false,
        ) {
            self.zoom_mode = if fit {
                ZoomMode::FitWidth
            } else {
                ZoomMode::FitPage
            };
            self.jump_to_page(self.current_page);
        }
        y += step;
        if k.button(ui, cell(y), RotateRight, "Rotate view", false) {
            self.rotate_by(90);
        }
        y += step;
        if k.button(ui, cell(y), ZoomIn, "Zoom in", false) {
            self.zoom_by(1.2);
        }
        y += step;
        if k.button(ui, cell(y), ZoomOut, "Zoom out", false) {
            self.zoom_by(1. / 1.2);
        }
    }
    fn dock(&mut self, ui: &mut Ui, r: Rect, k: &Ink) {
        let e = &mut self.editor;
        let b = Rect::from_min_size(r.min + vec2(16., 16.), vec2(46., 236.));
        let mut dock = region(ui, "quick tools", b.intersect(r));
        let ui = &mut dock;
        ui.painter().rect_filled(b, 11., k.panel);
        ui.painter()
            .rect_stroke(b, 11., Stroke::new(1_f32, k.line), StrokeKind::Inside);
        for (i, (icon, name, on)) in [
            (SelectAll, "Select text", !e.edit && !e.desk.pan && !e.open),
            (Monitor, "Pan by dragging", e.panning()),
            (Search, "Find text (Ctrl+F)", e.open),
            (Sliders, "Edit PDF", e.edit),
            (Undo, "Undo edit", false),
            (Redo, "Redo edit", false),
        ]
        .into_iter()
        .enumerate()
        {
            let btn = Rect::from_min_size(b.min + vec2(5., 5. + 38. * i as f32), Vec2::splat(36.));
            let enabled = match icon {
                Undo => !e.history.is_empty() || e.box_dirty(),
                Redo => !e.redo.is_empty(),
                _ => true,
            };
            let mut control = region(ui, name, btn);
            if !enabled {
                control.disable();
            }
            if k.button(&mut control, btn, icon, name, on) {
                match i {
                    0 | 1 | 3 => e.mode(Panel::Read, i == 3, i == 1),
                    2 => e.desk.find = true,
                    4 if e.commit() => {
                        if let Some(rev) = e.history.pop() {
                            e.redo.push(rev);
                            e.refresh();
                        }
                    }
                    5 if e.commit() => {
                        if let Some(rev) = e.redo.pop() {
                            e.history.push(rev);
                            e.refresh();
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}
