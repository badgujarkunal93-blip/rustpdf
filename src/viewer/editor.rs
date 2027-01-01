#[path = "boxes.rs"]
mod boxes;
#[path = "workspace.rs"]
mod workspace;
use super::*;
use crate::pdf_engine::editor::{Change, Hit, Index};
use std::sync::Arc;

use std::path::Path;
#[derive(Clone)]
struct Revision {
    id: u64,
    page: usize,
    patch: Option<Arc<Index>>,
    highlights: Vec<Hit>,
}
struct Output {
    base: Arc<Index>,
    patches: Vec<Arc<Index>>,
    marks: Vec<Hit>,
}
impl Output {
    fn write(&self, path: &Path) -> anyhow::Result<()> {
        self.base.export(path, &self.patches, &self.marks)
    }
}
// Preserve unmodified documents byte for byte, even before indexing finishes.
fn copy_document(original: &Path, out: &Path) -> anyhow::Result<()> {
    let mut input = std::fs::File::open(original)?;
    let mut output = tempfile::NamedTempFile::new_in(out.parent().unwrap_or(Path::new(".")))?;
    std::io::copy(&mut input, &mut output)?;
    output.as_file().sync_all()?;
    output.persist_noclobber(out)?;
    Ok(())
}
struct Drag {
    page: usize,
    start: Pos2,
    end: Pos2,
    area: Rect,
    rotation: u16,
}
struct Inline {
    hit: Hit,
    text: String,
    focus: bool,
}
#[derive(Default)]
pub(super) struct Editor {
    desk: workspace::Desk,
    open: bool,
    edit: bool,
    query: String,
    loading: Option<Receiver<(Option<usize>, anyhow::Result<Index>)>>,
    only: Option<usize>,
    index: Option<Arc<Index>>,
    drag: Option<Drag>,
    hits: Vec<Hit>,
    active: usize,
    history: Vec<Revision>,
    redo: Vec<Revision>,
    next: u64,
    saved: u64,
    checkpoint: Vec<Revision>,
    selection: Vec<Hit>,
    inline: Option<Inline>,
    selected: Option<boxes::Selection>,
    message: String,
    saving: Option<Receiver<(Vec<Revision>, anyhow::Result<PathBuf>)>>,
    scroll: bool,
}
fn position(pos: Pos2, area: Rect, rotation: u16) -> (f32, f32) {
    let x = (pos.x - area.left()) / area.width();
    let y = (pos.y - area.top()) / area.height();
    match rotation {
        90 => (y, 1. - x),
        180 => (1. - x, 1. - y),
        270 => (1. - y, x),
        _ => (x, y),
    }
}
fn rect(hit: &Hit, page: Rect, rotation: u16) -> Rect {
    let [x, y, u, v] = hit.visual;
    let point = |x, y| {
        let (a, b) = match rotation {
            90 => (1. - y, x),
            180 => (1. - x, 1. - y),
            270 => (y, 1. - x),
            _ => (x, y),
        };
        page.min + Vec2::new(page.width() * a, page.height() * b)
    };
    Rect::from_two_pos(point(x, y), point(u, v))
}

#[derive(Clone, Copy)]
enum ActionIcon {
    Done,
    Copy,
    Edit,
    Highlight,
    Apply,
    Cancel,
    Move,
}

fn action_icon(p: &egui::Painter, center: Pos2, icon: ActionIcon, color: Color32) {
    let rect = Rect::from_center_size(center, Vec2::splat(16.));
    let pt = |x, y| center + Vec2::new(x, y);
    let stroke = Stroke::new(1.5_f32, color);
    let glyph = match icon {
        ActionIcon::Done | ActionIcon::Apply => UiIcon::Check,
        ActionIcon::Copy => UiIcon::Copy,
        ActionIcon::Cancel => UiIcon::X,
        ActionIcon::Edit => {
            p.line(
                vec![
                    pt(-6., 6.),
                    pt(-5., 2.),
                    pt(3., -6.),
                    pt(6., -3.),
                    pt(-2., 5.),
                    pt(-6., 6.),
                ],
                stroke,
            );
            p.line_segment([pt(1., -4.), pt(4., -1.)], stroke);
            return;
        }
        ActionIcon::Highlight => {
            p.line(
                vec![
                    pt(-5., 0.),
                    pt(1., -6.),
                    pt(6., -1.),
                    pt(0., 5.),
                    pt(-5., 0.),
                ],
                stroke,
            );
            p.line_segment([pt(-3., 2.), pt(-6., 5.)], Stroke::new(3_f32, color));
            p.line_segment([pt(-7., 7.), pt(6., 7.)], stroke);
            return;
        }
        ActionIcon::Move => {
            for d in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
                let tip = center + d * 7.;
                p.line_segment([center, tip], stroke);
                p.line(
                    vec![
                        tip - d * 3. + d.rot90() * 3.,
                        tip,
                        tip - d * 3. - d.rot90() * 3.,
                    ],
                    stroke,
                );
            }
            return;
        }
    };
    icons::paint_ui_icon(p, rect, glyph, color);
}

fn toolbar_action(ui: &mut egui::Ui, label: &str, icon: ActionIcon) -> egui::Response {
    let t = theme::tokens(ui.ctx());
    let (fill, ink) = match icon {
        ActionIcon::Apply => (t.accent, t.accent_fg),
        ActionIcon::Edit => (t.accent_soft, t.accent),
        ActionIcon::Highlight => (t.warning_bg, t.warning),
        ActionIcon::Done => (t.success_bg, t.success),
        ActionIcon::Cancel => (Color32::TRANSPARENT, t.text_secondary),
        _ => (t.surface_subtle, t.text_primary),
    };
    let text = ui
        .painter()
        .layout_no_wrap(label.into(), theme::font_emphasis(13.), ink);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(text.size().x + 43., 32.), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let p = ui.painter();
    p.rect_filled(rect, 9., fill);
    if response.hovered() || response.has_focus() {
        p.rect_stroke(rect, 9., Stroke::new(1_f32, ink), egui::StrokeKind::Inside);
    }
    action_icon(p, rect.left_center() + Vec2::new(18., 0.), icon, ink);
    p.galley(
        rect.left_center() + Vec2::new(32., -text.size().y * 0.5 - 0.5),
        text,
        ink,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn toolbar_style(ui: &mut egui::Ui) {
    let t = theme::tokens(ui.ctx());
    let spacing = ui.spacing_mut();
    spacing.interact_size.y = 32.;
    spacing.button_padding = Vec2::new(10., 5.);
    spacing.item_spacing = Vec2::new(5., 6.);
    ui.style_mut()
        .text_styles
        .insert(egui::TextStyle::Button, theme::font_emphasis(13.));
    let widgets = &mut ui.visuals_mut().widgets;
    for (widget, fill, ink, line) in [
        (
            &mut widgets.inactive,
            t.surface_subtle,
            t.text_primary,
            t.border,
        ),
        (
            &mut widgets.hovered,
            t.surface_hover,
            t.accent,
            t.accent_border,
        ),
        (
            &mut widgets.active,
            t.accent_soft,
            t.accent,
            t.accent_border,
        ),
    ] {
        widget.corner_radius = egui::CornerRadius::same(8);
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(1_f32, line);
        widget.fg_stroke.color = ink;
        widget.expansion = 0.;
    }
}

fn history_button(ui: &mut egui::Ui, redo: bool, enabled: bool) -> egui::Response {
    let t = theme::tokens(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(
        Vec2::splat(32.),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let name = if redo { "Redo" } else { "Undo" };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, name));
    if enabled && response.hovered() {
        ui.painter().rect_filled(rect, 8., t.accent_soft);
    }
    crate::icons::paint_ui_icon(
        ui.painter(),
        rect.shrink(7.),
        if redo {
            crate::icons::UiIcon::Redo
        } else {
            crate::icons::UiIcon::Undo
        },
        if enabled {
            t.text_primary
        } else {
            t.text_muted.gamma_multiply(0.55)
        },
    );
    response.on_hover_text(if redo { "Redo  Ctrl+Y" } else { "Undo  Ctrl+Z" })
}

impl Editor {
    pub(super) fn target(&mut self, page: usize, area: Rect, rotation: u16) -> Option<Rect> {
        if !self.scroll {
            return None;
        }
        self.scroll = false;
        self.hits
            .get(self.active)
            .filter(|h| h.page == page)
            .map(|h| rect(h, area, rotation))
    }

    pub(super) fn paint(
        &mut self,
        ui: &mut egui::Ui,
        page: usize,
        area: Rect,
        rotation: u16,
        texture: Option<egui::TextureId>,
    ) {
        let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
        for h in self
            .history
            .iter()
            .flat_map(|r| &r.highlights)
            .filter(|h| h.page == page)
        {
            painter.rect_filled(
                rect(h, area, rotation),
                0.,
                Color32::from_rgba_unmultiplied(255, 225, 0, 115),
            );
        }
        if self.panning() {
            return;
        }
        let resp = ui.interact(
            area,
            ui.id().with(("pdf_text", page)),
            Sense::click_and_drag(),
        );
        if self.edit && self.inline.is_none() && !self.open {
            if self.only.is_some() {
                return;
            }
            self.box_page(ui, page, area, rotation, &resp, texture);
            return;
        }
        if resp.drag_started() && self.commit() {
            self.selection.clear();
            if let Some(start) = ui.input(|i| i.pointer.press_origin()) {
                self.drag = Some(Drag {
                    page,
                    start,
                    end: start,
                    area,
                    rotation,
                });
            }
        }
        if resp.dragged() || resp.drag_stopped() {
            if let (Some(d), Some(end)) = (&mut self.drag, resp.interact_pointer_pos()) {
                d.end = end;
                d.area = area;
                ui.ctx().request_repaint();
            }
        }
        if self.drag.as_ref().is_some_and(|d| d.page == page) {
            if self.index.is_none() || self.only.is_some_and(|p| p != page) {
                return;
            }
            let d = self.drag.as_ref().unwrap();
            let idx = self.source(page).unwrap();
            let (x, y) = position(d.start, d.area, d.rotation);
            let (u, v) = position(d.end, d.area, d.rotation);
            if let (Some(a), Some(b)) = (idx.pick(page, x, y, true), idx.pick(page, u, v, true)) {
                self.selection = idx.selection(&a, &b);
            }
            if d.start == d.end && self.selection.len() == 1 {
                self.selection[0] = idx.word(&self.selection[0]);
            }
            if !resp.dragged() {
                self.drag = None;
                ui.ctx().request_repaint();
            }
        }
        if resp.double_clicked() && (self.index.is_none() || self.only.is_some_and(|p| p != page)) {
            if let Some(pos) = resp.interact_pointer_pos() {
                self.drag = Some(Drag {
                    page,
                    start: pos,
                    end: pos,
                    area,
                    rotation,
                });
                ui.ctx().request_repaint();
            }
        }
        if self.only.is_some_and(|p| p != page) {
            return;
        }
        let Some(idx) = self.source(page) else { return };
        let pick = |pos: Pos2| {
            let (x, y) = position(pos, area, rotation);
            idx.pick(page, x, y, false)
        };
        if let Some(h) = resp.hover_pos().and_then(pick) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
            if self.edit && self.inline.is_none() {
                painter.rect_stroke(
                    rect(&idx.word(&h), area, rotation).expand(2.),
                    2.,
                    Stroke::new(1.0_f32, ui.visuals().selection.stroke.color),
                    StrokeKind::Outside,
                );
            }
        }
        if resp.clicked() && self.commit() {
            let current = self.source(page).unwrap();
            self.selection.clear();
            if let Some(h) = resp.interact_pointer_pos().and_then(|p| {
                let (x, y) = position(p, area, rotation);
                current.pick(page, x, y, false)
            }) {
                let word = current.word(&h);
                if resp.double_clicked() {
                    self.selection.push(word)
                } else if self.edit {
                    self.begin(word)
                }
            }
            ui.ctx().request_repaint();
        }
        for h in self.selection.iter().filter(|h| h.page == page) {
            painter.rect_filled(
                rect(h, area, rotation),
                0.,
                Color32::from_rgba_unmultiplied(45, 130, 255, 90),
            );
        }
        if self.inline.as_ref().is_some_and(|f| f.hit.page == page) {
            let idx = self.source(page).unwrap();
            let f = self.inline.as_mut().unwrap();
            let r = rect(&f.hit, area, rotation);
            let mut apply = false;
            let mut cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if r.intersects(ui.clip_rect()) {
                let size = (r.height().min(r.width().max(14.)) / 1.05).clamp(13., 44.);
                egui::Area::new(ui.id().with("edit_in_place"))
                    .order(egui::Order::Foreground)
                    .movable(false)
                    .fixed_pos(r.min - Vec2::splat(5.))
                    .show(ui.ctx(), |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            let mut out = egui::TextEdit::singleline(&mut f.text)
                                .font(egui::FontId::proportional(size))
                                .desired_width(r.width().clamp(165., 450.))
                                .show(ui);
                            if f.focus {
                                out.response.request_focus();
                                out.state.cursor.set_char_range(Some(
                                    egui::text::CCursorRange::select_all(&out.galley),
                                ));
                                out.state.store(ui.ctx(), out.response.id);
                                f.focus = false;
                            }
                            apply = out.response.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            ui.horizontal(|ui| {
                                apply |= ui
                                    .button(if f.text.is_empty() { "Delete" } else { "Apply" })
                                    .clicked();
                                cancel |= ui.button("Cancel").clicked();
                                ui.small(idx.font(&f.hit));
                            });
                        });
                    });
            }
            if cancel {
                self.inline = None;
                self.message.clear();
            } else if apply {
                self.commit();
            }
        }
        if self.open {
            let start = self.hits.partition_point(|h| h.page < page);
            for (i, h) in self
                .hits
                .iter()
                .enumerate()
                .skip(start)
                .take_while(|(_, h)| h.page == page)
            {
                let r = rect(h, area, rotation);
                let active = i == self.active;
                painter.rect_filled(
                    r,
                    1.,
                    Color32::from_rgba_unmultiplied(255, if active { 140 } else { 230 }, 0, 95),
                );
                if active {
                    painter.rect_stroke(
                        r,
                        1.,
                        Stroke::new(1.0_f32, Color32::from_rgb(225, 105, 0)),
                        StrokeKind::Outside,
                    );
                }
            }
        }
    }

    fn source(&self, page: usize) -> Option<Arc<Index>> {
        self.committed(page).or_else(|| self.index.clone())
    }
    pub(super) fn patch(&self, page: usize) -> Option<Arc<Index>> {
        self.selected
            .as_ref()
            .filter(|s| s.page() == page)
            .and_then(|s| s.preview.as_ref())
            .map(|p| p.1.clone())
            .or_else(|| self.committed(page))
    }
    fn committed(&self, page: usize) -> Option<Arc<Index>> {
        self.history
            .iter()
            .rev()
            .filter(|r| r.page == page)
            .find_map(|r| r.patch.clone())
    }
    pub(super) fn revision(&self, page: usize) -> u64 {
        if let Some((id, _)) = self
            .selected
            .as_ref()
            .filter(|s| s.page() == page)
            .and_then(|s| s.preview.as_ref())
        {
            return *id;
        }
        self.history
            .iter()
            .rev()
            .find(|r| r.page == page && r.patch.is_some())
            .map_or(0, |r| r.id)
    }
    fn head(&self) -> u64 {
        self.history.last().map_or(0, |r| r.id)
    }
    pub(crate) fn dirty(&self) -> bool {
        self.box_dirty()
            || self.head() != self.saved
            || self.inline.as_ref().is_some_and(|f| {
                self.source(f.hit.page)
                    .is_some_and(|i| i.text(&f.hit) != f.text)
            })
    }
    fn begin(&mut self, hit: Hit) {
        let text = self.source(hit.page).unwrap().text(&hit).to_owned();
        self.inline = Some(Inline {
            hit,
            text,
            focus: true,
        });
        self.message.clear();
    }
    fn commit(&mut self) -> bool {
        if !self.finish_box() {
            return false;
        }
        let Some(f) = self.inline.take() else {
            return true;
        };
        let idx = self.source(f.hit.page).unwrap();
        if idx.text(&f.hit) == f.text {
            return true;
        }
        match idx.edited(&[Change {
            hit: f.hit.clone(),
            replacement: Some(f.text.clone()),
        }]) {
            Ok(patch) => {
                self.push(f.hit.page, Some(Arc::new(patch)), vec![]);
                true
            }
            Err(e) => {
                self.message = e.to_string();
                self.inline = Some(Inline { focus: true, ..f });
                false
            }
        }
    }
    fn push(&mut self, page: usize, patch: Option<Arc<Index>>, highlights: Vec<Hit>) {
        self.next += 1;
        self.history.push(Revision {
            id: self.next,
            page,
            patch,
            highlights,
        });
        self.redo.clear();
        self.refresh();
    }
    fn refresh(&mut self) {
        self.message.clear();
        self.selection.clear();
        self.drag = None;
        self.inline = None;
        self.selected = None;
        self.search();
    }
    fn search(&mut self) {
        self.active = 0;
        self.hits.clear();
        if self.query.is_empty() || self.only.is_some() {
            return;
        }
        if let Some(base) = &self.index {
            self.hits = base.find(&self.query);
            let mut seen = HashSet::new();
            for r in self.history.iter().rev() {
                if let Some(p) = &r.patch {
                    if seen.insert(r.page) {
                        self.hits.retain(|h| h.page != r.page);
                        self.hits.extend(p.find(&self.query));
                    }
                }
            }
            self.hits.sort_by_key(|h| h.page);
        }
    }
    fn output(&self) -> Output {
        let mut seen = HashSet::new();
        let patches = self
            .history
            .iter()
            .rev()
            .filter_map(|r| {
                let p = r.patch.as_ref()?;
                seen.insert(r.page).then(|| p.clone())
            })
            .collect();
        Output {
            base: self.index.clone().unwrap(),
            patches,
            marks: self
                .history
                .iter()
                .flat_map(|r| r.highlights.clone())
                .collect(),
        }
    }
    fn destination(path: &Path) -> Option<PathBuf> {
        let stem = path.file_stem()?.to_string_lossy();
        let mut out = rfd::FileDialog::new()
            .set_title("Save edited PDF as a new file")
            .set_directory(path.parent()?)
            .add_filter("PDF", &["pdf"])
            .set_file_name(format!("{stem}-edited.pdf"))
            .save_file()?;
        if out.extension().is_none() {
            out.set_extension("pdf");
        }
        Some(out)
    }
    fn export(&mut self, ctx: &egui::Context, path: &Path) {
        if self.saving.is_some() || !self.commit() {
            return;
        }
        let Some(out) = Self::destination(path) else {
            return;
        };
        let snapshot = (!self.history.is_empty()).then(|| self.output());
        let original = path.to_owned();
        let checkpoint = self.history.clone();
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.saving = Some(rx);
        std::thread::spawn(move || {
            let result = match snapshot {
                Some(snapshot) => snapshot.write(&out),
                None => copy_document(&original, &out),
            }
            .map(|_| out);
            let _ = tx.send((checkpoint, result));
            ctx.request_repaint();
        });
    }
    pub(super) fn escape(&mut self) -> bool {
        if self.selected.take().is_some() || self.inline.take().is_some() {
            self.message.clear();
        } else if !self.selection.is_empty() {
            self.selection.clear();
        } else if self.open {
            self.open = false;
        } else if self.edit {
            self.edit = false;
        } else {
            return false;
        }
        true
    }
    fn discard(&mut self) {
        self.history = self.checkpoint.clone();
        self.redo.clear();
        self.refresh();
        self.edit = false;
    }
    fn poll_export(&mut self) {
        if let Some(rx) = &self.saving {
            match rx.try_recv() {
                Ok((id, res)) => {
                    self.saving = None;
                    match res {
                        Ok(out) => {
                            self.saved = id.last().map_or(0, |r| r.id);
                            self.checkpoint = id;
                            self.message = format!("Exported {}", out.display())
                        }
                        Err(e) => self.message = e.to_string(),
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.saving = None;
                    self.message = "Export failed".into()
                }
                _ => {}
            }
        }
    }
    pub(super) fn confirm_leave(&mut self, path: &Path) -> bool {
        self.poll_export();
        if self.saving.is_some() {
            self.message = "Finishing export. Please wait before closing.".into();
            return false;
        }
        if !self.dirty() {
            return true;
        }
        use rfd::{MessageButtons, MessageDialog, MessageDialogResult};
        let answer = MessageDialog::new()
            .set_title("Save changes?")
            .set_description(format!(
                "Save changes to {} as a new PDF before leaving? Your original stays unchanged.",
                path.file_name().unwrap_or_default().to_string_lossy()
            ))
            .set_buttons(MessageButtons::YesNoCancelCustom(
                "Save".into(),
                "Discard".into(),
                "Cancel".into(),
            ))
            .show();
        if answer == MessageDialogResult::No
            || answer == MessageDialogResult::Custom("Discard".into())
        {
            self.discard();
            return true;
        }
        if answer != MessageDialogResult::Yes
            && answer != MessageDialogResult::Custom("Save".into())
        {
            return false;
        }
        if !self.commit() {
            return false;
        }
        let Some(out) = Self::destination(path) else {
            return false;
        };
        if let Err(e) = self.output().write(&out) {
            self.message = e.to_string();
            return false;
        }
        self.saved = self.head();
        self.checkpoint = self.history.clone();
        self.edit = false;
        true
    }
    pub(super) fn ui(
        &mut self,
        ui: &mut egui::Ui,
        path: PathBuf,
        shortcuts: bool,
    ) -> Option<usize> {
        let mut jump = None;
        let focus = std::mem::take(&mut self.desk.find)
            || shortcuts && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F));
        if focus && self.commit() {
            self.edit = false;
            self.desk.pan = false;
            self.open = true
        }
        if let Some(rx) = &self.loading {
            match rx.try_recv() {
                Ok((page, res)) => {
                    self.loading = None;
                    match res {
                        Ok(idx) => {
                            self.index = Some(Arc::new(idx));
                            self.only = page;
                            self.selection.clear();
                            self.search();
                            if self.open {
                                jump = self.hits.first().map(|h| h.page)
                            }
                        }
                        Err(e) => {
                            self.message = e.to_string();
                            self.edit = false;
                            self.open = false;
                            self.drag = None;
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.loading = None;
                    self.edit = false;
                    self.open = false;
                    self.drag = None;
                    self.message = "Unable to read PDF text".into()
                }
                _ => {}
            }
        }
        self.poll_export();
        let save =
            shortcuts && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S));
        let undo = shortcuts
            && !ui.ctx().wants_keyboard_input()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z));
        let redo = shortcuts
            && !ui.ctx().wants_keyboard_input()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y));
        let theme = theme::tokens(ui.ctx());
        let wide = ui.available_width() >= 1280.;
        if save {
            self.export(ui.ctx(), &path);
        }
        if self.open
            || self.edit
            || !self.selection.is_empty()
            || self.dirty()
            || !self.redo.is_empty()
            || self.loading.is_some()
            || self.saving.is_some()
            || undo
            || redo
        {
            egui::Frame::new()
                .fill(workspace::surface(theme.dark))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        toolbar_style(ui);
                        if self.open && ui.button("Close find").clicked() {
                            self.open = false;
                        }
                        if self.edit
                            && toolbar_action(ui, "Done", ActionIcon::Done).clicked()
                            && self.commit()
                        {
                            self.edit = false;
                        }
                        if self.edit
                            || !self.history.is_empty()
                            || !self.redo.is_empty()
                            || self.dirty()
                            || self.saving.is_some()
                        {
                            ui.separator();
                            if (history_button(
                                ui,
                                false,
                                !self.history.is_empty() || self.box_dirty(),
                            )
                            .clicked()
                                || undo)
                                && self.commit()
                            {
                                if let Some(r) = self.history.pop() {
                                    self.redo.push(r);
                                    self.refresh()
                                }
                            }
                            if (history_button(ui, true, !self.redo.is_empty()).clicked() || redo)
                                && self.commit()
                            {
                                if let Some(r) = self.redo.pop() {
                                    self.history.push(r);
                                    self.refresh()
                                }
                            }
                            if wide && self.selected.is_some() {
                                ui.separator();
                                self.format_bar(ui);
                            }
                            if self.edit
                                && self.selected.is_none()
                                && self.index.is_some()
                                && !self.open
                            {
                                ui.separator();
                                for (icon, hint) in [
                                    (ActionIcon::Move, "Drag to move"),
                                    (ActionIcon::Edit, "Double-click to edit text"),
                                ] {
                                    let (r, _) =
                                        ui.allocate_exact_size(Vec2::splat(20.), Sense::hover());
                                    action_icon(ui.painter(), r.center(), icon, theme.accent);
                                    ui.label(theme::type_caption(hint, theme));
                                    ui.add_space(9.);
                                }
                            }
                            if !self.open && self.selection.is_empty() && self.loading.is_none() {
                                let space = ui.available_size_before_wrap().x
                                    - if self.dirty() { 262. } else { 140. };
                                if space > 0. {
                                    ui.add_space(space)
                                }
                            }
                            if self.dirty() {
                                ui.label(theme::type_caption("Unsaved changes", theme));
                            }
                            if self.saving.is_some() {
                                ui.spinner();
                                ui.small("Exporting...");
                            } else if ui_kit::primary_button_with_icon(
                                ui,
                                Some(UiIcon::SaveCopy),
                                "Export PDF",
                                self.index.is_some(),
                                false,
                            )
                            .on_hover_text("Save a new PDF (Ctrl+S)")
                            .clicked()
                            {
                                self.export(ui.ctx(), &path)
                            }
                        }
                        if self.loading.is_some() {
                            ui.spinner();
                            ui.small(if self.edit {
                                "Preparing editable text..."
                            } else {
                                "Reading text..."
                            });
                        }
                        if !self.selection.is_empty() {
                            let copy = shortcuts
                                && !ui.ctx().wants_keyboard_input()
                                && ui.input(|i| {
                                    i.events.iter().any(|e| matches!(e, egui::Event::Copy))
                                        || (i.modifiers.command && i.key_pressed(egui::Key::C))
                                });
                            if toolbar_action(ui, "Copy", ActionIcon::Copy)
                                .on_hover_text("Ctrl+C")
                                .clicked()
                                || copy
                            {
                                ui.ctx().copy_text(
                                    self.source(self.selection[0].page)
                                        .unwrap()
                                        .copy(&self.selection),
                                );
                            }
                            if !self.edit
                                && self.selection.len() == 1
                                && toolbar_action(ui, "Edit selection", ActionIcon::Edit).clicked()
                            {
                                let hit = self.selection.remove(0);
                                self.begin(hit);
                            }
                            if !self.selection.is_empty()
                                && toolbar_action(ui, "Highlight", ActionIcon::Highlight).clicked()
                            {
                                let marks = std::mem::take(&mut self.selection);
                                self.push(marks[0].page, None, marks);
                            }
                        }
                        if self.open {
                            let response = ui.add(
                                egui::TextEdit::singleline(&mut self.query)
                                    .desired_width(155.)
                                    .hint_text("Find in PDF"),
                            );
                            if focus {
                                response.request_focus()
                            }
                            let enter = response.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if enter {
                                response.request_focus()
                            }
                            if response.changed() || focus {
                                self.search();
                                jump = self.hits.first().map(|h| h.page)
                            }
                            let count = self.hits.len();
                            if count > 0 {
                                let prev = ui.button("Previous").clicked()
                                    || (enter && ui.input(|i| i.modifiers.shift));
                                let next = ui.button("Next").clicked() || enter;
                                if prev || next {
                                    self.active =
                                        (self.active + if prev { count - 1 } else { 1 }) % count;
                                    jump = Some(self.hits[self.active].page)
                                }
                                ui.label(format!("{} / {}", self.active + 1, count));
                                if ui.button("Highlight match").clicked() && self.inline.is_none() {
                                    let h = self.hits[self.active].clone();
                                    self.push(h.page, None, vec![h]);
                                }
                            } else if self.loading.is_none() && !self.query.is_empty() {
                                ui.small("No matches");
                            }
                        }
                    });
                });
        }
        if !wide && self.edit {
            egui::Frame::new()
                .fill(workspace::surface(theme.dark))
                .stroke(theme.hairline())
                .inner_margin(Margin::symmetric(10, 5))
                .corner_radius(8)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.set_min_height(36.);
                        if self.selected.is_some() {
                            toolbar_style(ui);
                            self.format_bar(ui);
                        } else {
                            ui.label(theme::type_caption(
                                "Corner handles scale text. Side handles wrap lines.",
                                theme,
                            ));
                        }
                    });
                });
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        let full = self.edit || self.open;
        let page = if full {
            None
        } else {
            self.drag.as_ref().map(|d| d.page)
        };
        if self.loading.is_none()
            && (full || page.is_some())
            && (self.index.is_none() || (self.only.is_some() && self.only != page))
        {
            let old = self.index.clone();
            let (tx, rx) = mpsc::channel();
            self.loading = Some(rx);
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let result = match page {
                    Some(p) => Index::page(&path, old.as_deref(), p),
                    None => match old {
                        Some(i) => i.full(),
                        None => Index::load(&path),
                    },
                };
                let _ = tx.send((page, result));
                ctx.request_repaint();
            });
        }
        if jump.is_some() {
            self.scroll = true
        }
        jump
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton};
    #[test]
    fn unedited_export_preserves_bytes_and_refuses_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("original.pdf");
        let copy = dir.path().join("export.pdf");
        let data = b"%PDF-1.7\n%\xff\x00\n%%EOF";
        std::fs::write(&original, data).unwrap();
        copy_document(&original, &copy).unwrap();
        assert_eq!(std::fs::read(&copy).unwrap(), data);
        assert!(copy_document(&original, &original).is_err());
        assert_eq!(std::fs::read(&original).unwrap(), data);
    }

    #[test]
    fn mouse_selection_copy_and_inline_edit() {
        use lopdf::{dictionary, Document, Object, Stream};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mouse.pdf");
        let mut doc = Document::with_version("1.5");
        let pages = doc.new_object_id();
        let font=doc.add_object(dictionary!{"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Courier","Encoding"=>"WinAnsiEncoding"});
        let stream = doc.add_object(Stream::new(
            dictionary! {},
            b"BT /F1 20 Tf 20 100 Td (Alpha beta) Tj 0 -30 Td (Next line) Tj ET".to_vec(),
        ));
        let page=doc.add_object(dictionary!{"Type"=>"Page","Parent"=>pages,"Resources"=>dictionary!{"Font"=>dictionary!{"F1"=>font}},"MediaBox"=>vec![0.into(),0.into(),200.into(),200.into()],"Contents"=>stream});
        doc.objects.insert(
            pages,
            Object::Dictionary(dictionary! {"Type"=>"Pages","Kids"=>vec![page.into()],"Count"=>1}),
        );
        let root = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages});
        doc.trailer.set("Root", root);
        doc.save(&path).unwrap();
        let mut editor = Editor::default();
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let frame = |ed: &mut Editor, events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440., 800.))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let boundary = ui.max_rect().right();
                        ed.ui(ui, path.clone(), true);
                        assert!(
                            ui.min_rect().right() <= boundary + 1.,
                            "Toolbar expanded beyond viewport"
                        );
                        ed.paint(
                            ui,
                            0,
                            Rect::from_min_size(Pos2::new(50., 100.), Vec2::splat(400.)),
                            0,
                            None,
                        );
                    });
                },
            )
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let a = Pos2::new(96., 290.);
        let b = Pos2::new(199., 290.);
        frame(&mut editor, vec![]);
        assert!(editor.index.is_none() && editor.loading.is_none());
        frame(&mut editor, vec![Event::PointerMoved(a), button(a, true)]);
        frame(&mut editor, vec![Event::PointerMoved(b)]);
        frame(&mut editor, vec![button(b, false)]);
        let wait = |editor: &mut Editor| {
            let start = std::time::Instant::now();
            while editor.loading.is_some() && start.elapsed().as_secs() < 20 {
                std::thread::sleep(std::time::Duration::from_millis(8));
                frame(editor, vec![]);
            }
        };
        wait(&mut editor);
        assert_eq!(editor.only, Some(0));
        assert_eq!(
            editor.index.as_ref().unwrap().copy(&editor.selection),
            "Alpha"
        );
        let output = frame(&mut editor, vec![Event::Copy]);
        assert!(output
            .platform_output
            .commands
            .iter()
            .any(|o| matches!(o,egui::OutputCommand::CopyText(t) if t=="Alpha")));
        editor.edit = true;
        frame(&mut editor, vec![]);
        wait(&mut editor);
        assert!(editor.only.is_none());
        frame(&mut editor, vec![Event::PointerMoved(a), button(a, true)]);
        frame(&mut editor, vec![button(a, false)]);
        assert!(editor.selected.is_some());
        let drag_end = Pos2::new(a.x + 20., a.y + 30.);
        frame(&mut editor, vec![button(a, true)]);
        frame(&mut editor, vec![Event::PointerMoved(drag_end)]);
        frame(&mut editor, vec![button(drag_end, false)]);
        frame(&mut editor, vec![]);
        assert!(editor.box_dirty(), "{}", editor.message);
        assert!(
            editor.selected.as_ref().unwrap().preview.is_some(),
            "{}",
            editor.message
        );
        let screen = Rect::from_min_size(Pos2::new(50., 100.), Vec2::splat(400.));
        let selected = editor.selected.as_ref().unwrap().screen(screen, 0);
        assert!(selected.height() > 95. && selected.width() > 230.);
        let corner = selected.right_bottom();
        let scaled = corner - Vec2::new(48., 20.);
        frame(
            &mut editor,
            vec![Event::PointerMoved(corner), button(corner, true)],
        );
        frame(&mut editor, vec![Event::PointerMoved(scaled)]);
        frame(&mut editor, vec![button(scaled, false)]);
        frame(&mut editor, vec![]);
        assert!(
            editor.selected.as_ref().unwrap().screen(screen, 0).width() < selected.width() - 30.
        );
        assert!(editor.commit());
        assert!(editor.dirty(), "{}", editor.message);
        assert_eq!(editor.history.len(), 1);
        let idx = editor.source(0).unwrap();
        assert_eq!(idx.find("Beta").len(), 1);
        let span = idx.selection(&idx.find("Alpha")[0], &idx.find("Next")[0]);
        assert_eq!(idx.copy(&span), "Alpha beta\nNext");
        {
            let page_bytes = idx.preview().unwrap();
            let rendered = crate::pdf_preview::render_edited_page(&page_bytes, 400).unwrap();
            assert_eq!(rendered.width, 400);
        }
        let rev = editor.revision(0);
        editor.saved = editor.head();
        editor.checkpoint = editor.history.clone();
        assert!(!editor.dirty());
        editor.push(0, None, span);
        assert_eq!(editor.revision(0), rev);
        assert_eq!(editor.revision(1), 0);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        let out = dir.path().join("copy.pdf");
        editor.output().write(&out).unwrap();
        assert!(editor.output().write(&path).is_err());
        let pdf = Document::load(&out).unwrap();
        assert_eq!(
            pdf.get_dictionary(page)
                .unwrap()
                .get(b"Annots")
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(Index::load(&path).unwrap().find("Alpha").len(), 1);
        assert!(editor.dirty());
        editor.discard();
        assert!(!editor.dirty());
        assert_eq!(editor.history.len(), 1);
        assert_eq!(editor.revision(0), rev);
        assert!(editor.output().marks.is_empty());
        assert!(editor.confirm_leave(&path));
    }
}
