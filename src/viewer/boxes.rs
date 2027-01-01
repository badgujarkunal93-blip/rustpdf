use super::*;
use crate::pdf_engine::editor::{TextBox, TYPEFACES};

pub(super) struct Selection {
    base: TextBox,
    draft: TextBox,
    gesture: Option<(TextBox, Pos2, usize)>,
    typing: bool,
    focus: bool,
    pub(super) preview: Option<(u64, Arc<Index>)>,
    pending: bool,
}
impl Selection {
    fn new(b: TextBox) -> Self {
        Self {
            base: b.clone(),
            draft: b,
            gesture: None,
            typing: false,
            focus: false,
            preview: None,
            pending: false,
        }
    }
    pub(super) fn page(&self) -> usize {
        self.base.hit.page
    }
    pub(super) fn dirty(&self) -> bool {
        self.draft.changed(&self.base)
    }
    pub(super) fn screen(&self, area: Rect, rot: u16) -> Rect {
        let mut h = self.base.hit.clone();
        h.visual = self.draft.visual();
        rect(&h, area, rot)
    }
    fn start_typing(&mut self) {
        self.typing = true;
        self.focus = true
    }
    fn anchors(r: Rect) -> [Pos2; 6] {
        [
            r.left_top(),
            r.right_top(),
            r.right_bottom(),
            r.left_bottom(),
            r.left_center(),
            r.right_center(),
        ]
    }
    fn handle(&self, r: Rect, pos: Pos2) -> usize {
        Self::anchors(r)
            .iter()
            .position(|p| p.distance(pos) < 7.)
            .unwrap_or(6)
    }
    fn update_drag(&mut self, point: Pos2, area: Rect, rotation: u16) {
        let Some((original, start, which)) = &self.gesture else {
            return;
        };
        self.draft = original.clone();
        let old = self.screen(area, rotation);
        if *which == 6 {
            let (a, b) = position(*start, area, rotation);
            let (x, y) = position(point, area, rotation);
            self.draft.translate(x - a, y - b);
        } else {
            let anchors = Self::anchors(old);
            let opposite = [2, 3, 0, 1, 5, 4][*which];
            let fixed = anchors[opposite];
            let axis = anchors[*which] - fixed;
            let factor =
                (1. + (point - *start).dot(axis) / axis.length_sq().max(1.)).clamp(0.05, 20.);
            if *which < 4 {
                self.draft.resize(factor);
            } else {
                self.draft.width = (original.width * factor).max(5.);
                self.draft.reflow = true;
            }
            let new = Self::anchors(self.screen(area, rotation))[opposite];
            let (x, y) = position(fixed, area, rotation);
            let (a, b) = position(new, area, rotation);
            self.draft.translate(x - a, y - b);
        }
    }
}
impl Editor {
    pub(super) fn box_dirty(&self) -> bool {
        self.selected.as_ref().is_some_and(Selection::dirty)
    }
    pub(super) fn finish_box(&mut self) -> bool {
        let Some(s) = self.selected.take() else {
            return true;
        };
        if !s.dirty() {
            return true;
        }
        let idx = self.source(s.page()).unwrap();
        let result = if let Some((_, preview)) = s.preview.as_ref().filter(|_| !s.pending) {
            Ok(preview.clone())
        } else {
            idx.apply_box(&s.base, &s.draft).map(Arc::new)
        };
        match result {
            Ok(patch) => {
                self.push(s.page(), Some(patch), vec![]);
                true
            }
            Err(e) => {
                self.message = e.to_string();
                self.selected = Some(s);
                false
            }
        }
    }
    pub(super) fn format_bar(&mut self, ui: &mut egui::Ui) {
        let Some(sel) = self.selected.as_ref() else {
            return;
        };
        let idx = self.source(sel.page()).unwrap();
        let sel = self.selected.as_mut().unwrap();
        let old = sel.draft.clone();
        let t = theme::tokens(ui.ctx());
        let mut apply = false;
        let mut cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
        ui.spacing_mut().item_spacing.x = 6.;
        let font = idx.font(&sel.base.hit);
        let name = font.rsplit('+').next().unwrap_or(&font);
        egui::ComboBox::from_id_salt("box_font")
            .width(172.)
            .truncate()
            .selected_text(sel.draft.face.unwrap_or(name))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut sel.draft.face, None, format!("Original  ·  {name}"));
                ui.separator();
                for face in TYPEFACES {
                    ui.selectable_value(&mut sel.draft.face, Some(face), face);
                }
            });
        let mut size = sel.draft.size;
        egui::Frame::new()
            .fill(t.surface_subtle)
            .corner_radius(8)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.;
                    ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
                    if ui
                        .add_sized([30., 32.], egui::Button::new("−"))
                        .on_hover_text("Decrease size")
                        .clicked()
                    {
                        size -= 1.
                    }
                    ui.add(
                        egui::DragValue::new(&mut size)
                            .speed(0.25)
                            .max_decimals(2)
                            .range(1.0..=512.)
                            .suffix(" pt"),
                    )
                    .on_hover_text("Font size");
                    if ui
                        .add_sized([30., 32.], egui::Button::new("+"))
                        .on_hover_text("Increase size")
                        .clicked()
                    {
                        size += 1.
                    }
                });
            });
        if size != sel.draft.size {
            sel.draft.resize(size / sel.draft.size);
        }
        ui.separator();
        ui.scope(|ui| {
            ui.spacing_mut().interact_size = Vec2::splat(24.);
            ui.color_edit_button_srgb(&mut sel.draft.ink)
                .on_hover_text("Text color");
        });
        for color in [[24, 32, 51], [36, 91, 218], [183, 41, 69], [4, 123, 101]] {
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(20.), Sense::click());
            ui.painter().circle_filled(
                r.center(),
                7.,
                Color32::from_rgb(color[0], color[1], color[2]),
            );
            ui.painter().circle_stroke(
                r.center(),
                if sel.draft.ink == color || resp.hovered() {
                    9.
                } else {
                    7.5
                },
                Stroke::new(
                    1.0_f32,
                    if sel.draft.ink == color {
                        t.accent
                    } else {
                        t.border_strong
                    },
                ),
            );
            if sel.draft.ink == color {
                icons::paint_ui_icon(ui.painter(), r.shrink(4.), UiIcon::Check, Color32::WHITE);
            }
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                sel.draft.ink = color;
            }
        }
        ui.separator();
        if toolbar_action(ui, "Edit text", ActionIcon::Edit).clicked() {
            sel.start_typing()
        }
        if toolbar_action(ui, "Apply", ActionIcon::Apply).clicked() {
            apply = true
        }
        cancel |= toolbar_action(ui, "Cancel", ActionIcon::Cancel).clicked();
        if sel.draft.changed(&old) {
            sel.pending = true
        }
        if cancel {
            self.selected = None;
            self.message.clear();
            return;
        }
        if apply {
            self.finish_box();
            return;
        }
        if sel.pending
            && !sel.typing
            && sel.gesture.is_none()
            && !ui.input(|i| i.pointer.any_down())
        {
            sel.preview = None;
            sel.pending = false;
            self.message.clear();
            if sel.dirty() {
                match idx.apply_box(&sel.base, &sel.draft) {
                    Ok(p) => {
                        self.next += 1;
                        if let Some((w, h)) = p.updated_extent(&sel.base, &idx) {
                            sel.draft.height = h;
                            sel.draft.width = sel.draft.width.max(w);
                        }
                        sel.preview = Some((self.next, Arc::new(p)))
                    }
                    Err(e) => self.message = e.to_string(),
                }
            }
            ui.ctx().request_repaint();
        }
    }
    pub(super) fn box_page(
        &mut self,
        ui: &mut egui::Ui,
        page: usize,
        area: Rect,
        rot: u16,
        resp: &egui::Response,
        texture: Option<egui::TextureId>,
    ) {
        let Some(index) = self.source(page) else {
            return;
        };
        let pick = |idx: &Index, p: Pos2| {
            let (x, y) = position(p, area, rot);
            idx.pick(page, x, y, false).map(|h| idx.text_box(&h))
        };
        let inside =
            |s: &Selection, p: Pos2| s.page() == page && s.screen(area, rot).expand(8.).contains(p);
        let painter = ui
            .painter()
            .with_clip_rect(area.expand(6.).intersect(ui.clip_rect()));
        let accent = theme::tokens(ui.ctx()).accent;
        if let Some(pos) = resp.hover_pos() {
            if let Some(s) = self.selected.as_ref().filter(|s| inside(s, pos)) {
                let cursor = match s.handle(s.screen(area, rot), pos) {
                    0 | 2 => egui::CursorIcon::ResizeNwSe,
                    1 | 3 => egui::CursorIcon::ResizeNeSw,
                    4 | 5 => egui::CursorIcon::ResizeHorizontal,
                    _ => egui::CursorIcon::Grab,
                };
                ui.ctx().set_cursor_icon(cursor);
            } else if let Some(b) = pick(&index, pos) {
                let hover = Selection::new(b);
                painter.rect_stroke(
                    hover.screen(area, rot).expand(2.),
                    2.,
                    Stroke::new(1.0_f32, accent),
                    StrokeKind::Outside,
                );
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
        if resp.clicked() || resp.drag_started() {
            let pos = if resp.drag_started() {
                ui.input(|i| i.pointer.press_origin())
            } else {
                resp.interact_pointer_pos()
            };
            if let Some(pos) = pos {
                if !self.selected.as_ref().is_some_and(|s| inside(s, pos)) {
                    if !self.commit() {
                        return;
                    }
                    self.selection.clear();
                    self.selected = pick(&self.source(page).unwrap(), pos).map(Selection::new);
                    self.message.clear();
                }
                if let Some(sel) = &mut self.selected {
                    if resp.double_clicked() {
                        sel.start_typing()
                    }
                    if resp.drag_started() {
                        sel.typing = false;
                        sel.gesture = Some((
                            sel.draft.clone(),
                            pos,
                            sel.handle(sel.screen(area, rot), pos),
                        ));
                    }
                }
                ui.ctx().request_repaint();
            }
        }
        let Some(sel) = self.selected.as_mut().filter(|s| s.page() == page) else {
            return;
        };
        if sel.gesture.is_some() {
            if let Some(p) = resp.interact_pointer_pos() {
                sel.update_drag(p, area, rot)
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                sel.gesture = None;
                sel.pending = true;
                ui.ctx().request_repaint();
            }
        }
        let r = sel.screen(area, rot);
        if !r.intersects(ui.clip_rect()) {
            return;
        }
        if let Some((before, _, handle)) = &sel.gesture {
            // This translucent drag feedback is UI only. The committed page uses PDF operators.
            if let Some(tex) = texture.filter(|_| *handle < 4 || *handle == 6) {
                let src = Selection::new(before.clone()).screen(area, rot);
                let uv = |p: Pos2| {
                    Pos2::new(
                        (p.x - area.left()) / area.width(),
                        (p.y - area.top()) / area.height(),
                    )
                };
                painter.image(
                    tex,
                    r,
                    Rect::from_min_max(uv(src.min), uv(src.max)),
                    Color32::from_white_alpha(210),
                );
            }
            painter.rect_filled(r, 1., accent.gamma_multiply(0.13));
            painter.text(
                r.left_top() - Vec2::new(0., 6.),
                egui::Align2::LEFT_BOTTOM,
                format!("{:.1} pt", sel.draft.size),
                theme::font_caption(),
                accent,
            );
        }
        painter.rect_stroke(r, 1., Stroke::new(1.6_f32, accent), StrokeKind::Outside);
        for (i, p) in Selection::anchors(r).into_iter().enumerate() {
            if i >= 4 && r.height() < 20. {
                continue;
            }
            painter.circle(p, 4.3, Color32::WHITE, Stroke::new(1.4_f32, accent));
        }
        if sel.typing {
            let mut done =
                ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter));
            egui::Area::new(ui.id().with("box_type"))
                .order(egui::Order::Foreground)
                .movable(false)
                .fixed_pos(r.min - Vec2::splat(5.))
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        let mut out = egui::TextEdit::multiline(&mut sel.draft.text)
                            .desired_width(r.width().clamp(200., 600.))
                            .desired_rows(2)
                            .font(egui::FontId::proportional(
                                (r.height() / sel.base.text.lines().count().max(1) as f32)
                                    .clamp(14., 38.),
                            ))
                            .show(ui);
                        if sel.focus {
                            out.response.request_focus();
                            out.state.cursor.set_char_range(Some(
                                egui::text::CCursorRange::select_all(&out.galley),
                            ));
                            out.state.store(ui.ctx(), out.response.id);
                            sel.focus = false;
                        }
                        if out.response.changed() {
                            sel.pending = true;
                        }
                        done |= ui
                            .button("Finish typing")
                            .on_hover_text("Ctrl+Enter")
                            .clicked();
                    });
                });
            if done {
                sel.typing = false;
                sel.pending = true;
                ui.ctx().request_repaint();
            }
        }
    }
}
