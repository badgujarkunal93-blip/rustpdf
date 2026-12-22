#![allow(dead_code)]
use crate::icons::{self, IconKind, UiIcon};
use crate::theme::{
    self, CONTROL_H, ICON_MD, ICON_SM, ICON_TOOL, INPUT_PAD_X, RADIUS_CARD, RADIUS_CONTROL, SP_12,
    SP_16, SP_20, SP_24, SP_32, SP_4, SP_8,
};
use egui::{
    Align, Align2, Color32, CornerRadius, FontFamily, FontId, Frame, Layout, Margin, Painter, Pos2,
    Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
};

// =============================================================================
// Text & Geometry Utilities
// =============================================================================

/// Truncate a string with an ellipsis so it fits approximately inside `max_chars`.
pub fn ellipsize(s: &str, max_chars: usize) -> String {
    if max_chars <= 3 {
        return s.chars().take(max_chars).collect();
    }
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_owned();
    }
    let mut out: String = s.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}

pub fn ellipsize_px(ui: &Ui, text: &str, font: &FontId, max_width: f32) -> String {
    if max_width <= 8.0 {
        return "…".to_owned();
    }
    let full = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE);
    if full.size().x <= max_width {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let mut candidate: String = chars[..mid].iter().collect();
        candidate.push('…');
        let w = ui
            .painter()
            .layout_no_wrap(candidate, font.clone(), Color32::WHITE)
            .size()
            .x;
        if w <= max_width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo == 0 {
        "…".to_owned()
    } else {
        let mut out: String = chars[..lo].iter().collect();
        out.push('…');
        out
    }
}

pub(crate) fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let k = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| ((x as f32) + ((y as f32) - (x as f32)) * k).round() as u8;
    Color32::from_rgba_unmultiplied(
        l(a.r(), b.r()),
        l(a.g(), b.g()),
        l(a.b(), b.b()),
        l(a.a(), b.a()),
    )
}

fn fit_rect_centered(bounds: Rect, aspect: f32) -> Rect {
    let bw = bounds.width().max(1.0);
    let bh = bounds.height().max(1.0);
    let (w, h) = if bw / bh > aspect {
        (bh * aspect, bh)
    } else {
        (bw, bw / aspect.max(0.01))
    };
    Rect::from_center_size(bounds.center(), Vec2::new(w, h))
}

fn draw_dashed_rect(painter: &Painter, rect: Rect, dash: f32, gap: f32, stroke: Stroke) {
    let edges = [
        (rect.left_top(), rect.right_top()),
        (rect.right_top(), rect.right_bottom()),
        (rect.right_bottom(), rect.left_bottom()),
        (rect.left_bottom(), rect.left_top()),
    ];
    for (p0, p1) in edges {
        let delta = p1 - p0;
        let len = delta.length();
        if len <= 0.1 {
            continue;
        }
        let dir = delta / len;
        let mut d = 0.0;
        while d < len {
            let end = (d + dash).min(len);
            painter.line_segment([p0 + dir * d, p0 + dir * end], stroke);
            d += dash + gap;
        }
    }
}

// =============================================================================
// 1. Buttons: PrimaryButton / SecondaryButton / GhostButton / IconButton
//    All 36px height, 6px radius, hover/pressed/disabled/focus states
// =============================================================================

pub fn primary_button(ui: &mut Ui, label: &str, enabled: bool, full_width: bool) -> Response {
    primary_button_with_icon(ui, None, label, enabled, full_width)
}

pub fn primary_button_with_icon(
    ui: &mut Ui,
    icon: Option<UiIcon>,
    label: &str,
    enabled: bool,
    full_width: bool,
) -> Response {
    let t = theme::tokens(ui.ctx());
    let font = theme::font_body();
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), t.accent_fg);
    let icon_extra = if icon.is_some() { ICON_SM + SP_8 } else { 0.0 };
    let w = if full_width {
        ui.available_width().max(120.0)
    } else {
        (galley.size().x + icon_extra + SP_24 * 1.4).max(88.0)
    };
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(w, CONTROL_H),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hover_t = ui.ctx().animate_bool_with_time(
        resp.id.with("h"),
        resp.hovered() && enabled,
        theme::ANIM_FAST_S,
    );
    let bg = if !enabled {
        t.surface_subtle
    } else if resp.is_pointer_button_down_on() {
        t.accent_pressed
    } else {
        lerp_color(t.accent, t.accent_hover, theme::ease_out_cubic(hover_t))
    };
    let fg = if enabled { t.accent_fg } else { t.text_muted };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), bg);
    if !enabled {
        painter.rect_stroke(
            rect,
            CornerRadius::same(RADIUS_CONTROL),
            t.hairline(),
            StrokeKind::Middle,
        );
    } else if resp.has_focus() {
        painter.rect_stroke(
            rect.expand(1.5),
            CornerRadius::same(RADIUS_CONTROL + 1),
            t.focus_ring(),
            StrokeKind::Middle,
        );
    }
    let content_w = galley.size().x + icon_extra;
    let mut x = rect.center().x - content_w * 0.5;
    if let Some(ic) = icon {
        let ir = Rect::from_center_size(
            Pos2::new(x + ICON_SM * 0.5, rect.center().y),
            Vec2::splat(ICON_SM),
        );
        icons::paint_ui_icon(painter, ir, ic, fg);
        x += ICON_SM + SP_8;
    }
    painter.text(
        Pos2::new(x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn secondary_button(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    secondary_button_with_icon(ui, None, label, enabled, false)
}

pub fn secondary_button_with_icon(
    ui: &mut Ui,
    icon: Option<UiIcon>,
    label: &str,
    enabled: bool,
    full_width: bool,
) -> Response {
    let t = theme::tokens(ui.ctx());
    let font = theme::font_body();
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), t.text_primary);
    let icon_extra = if icon.is_some() { ICON_SM + SP_8 } else { 0.0 };
    let w = if full_width {
        ui.available_width().max(100.0)
    } else {
        (galley.size().x + icon_extra + SP_24).max(76.0)
    };
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(w, CONTROL_H),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hover_t = ui.ctx().animate_bool_with_time(
        resp.id.with("h"),
        resp.hovered() && enabled,
        theme::ANIM_FAST_S,
    );
    let bg = if !enabled {
        t.surface_subtle
    } else if resp.is_pointer_button_down_on() {
        t.surface_pressed
    } else {
        lerp_color(t.surface, t.surface_hover, theme::ease_out_cubic(hover_t))
    };
    let fg = if enabled {
        t.text_primary
    } else {
        t.text_muted
    };
    let stroke = if resp.has_focus() && enabled {
        t.focus_ring()
    } else if resp.hovered() && enabled {
        t.hairline_strong()
    } else {
        t.hairline()
    };
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        bg,
        stroke,
        StrokeKind::Middle,
    );
    let content_w = galley.size().x + icon_extra;
    let mut x = rect.center().x - content_w * 0.5;
    if let Some(ic) = icon {
        let ir = Rect::from_center_size(
            Pos2::new(x + ICON_SM * 0.5, rect.center().y),
            Vec2::splat(ICON_SM),
        );
        icons::paint_ui_icon(painter, ir, ic, fg);
        x += ICON_SM + SP_8;
    }
    painter.text(
        Pos2::new(x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn ghost_button(ui: &mut Ui, label: &str, active: bool, enabled: bool) -> Response {
    ghost_button_with_icon(ui, None, label, active, enabled)
}

pub fn ghost_button_with_icon(
    ui: &mut Ui,
    icon: Option<UiIcon>,
    label: &str,
    active: bool,
    enabled: bool,
) -> Response {
    let t = theme::tokens(ui.ctx());
    let font = theme::font_body();
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), t.text_secondary);
    let icon_extra = if icon.is_some() { ICON_SM + 6.0 } else { 0.0 };
    let w = (galley.size().x + icon_extra + SP_16).max(36.0);
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(w, CONTROL_H),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hover_t = ui.ctx().animate_bool_with_time(
        resp.id.with("h"),
        resp.hovered() && enabled,
        theme::ANIM_FAST_S,
    );
    let bg = if active {
        t.accent_soft
    } else if resp.is_pointer_button_down_on() && enabled {
        t.surface_pressed
    } else if hover_t > 0.01 {
        t.surface_hover.linear_multiply(hover_t)
    } else {
        Color32::TRANSPARENT
    };
    let text_color = if !enabled {
        t.text_muted
    } else if active {
        t.accent
    } else if resp.hovered() {
        t.text_primary
    } else {
        t.text_secondary
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), bg);
    if resp.has_focus() && enabled {
        painter.rect_stroke(
            rect,
            CornerRadius::same(RADIUS_CONTROL),
            t.focus_ring(),
            StrokeKind::Middle,
        );
    }
    let content_w = galley.size().x + icon_extra;
    let mut x = rect.center().x - content_w * 0.5;
    if let Some(ic) = icon {
        let ir = Rect::from_center_size(
            Pos2::new(x + ICON_SM * 0.5, rect.center().y),
            Vec2::splat(ICON_SM),
        );
        icons::paint_ui_icon(painter, ir, ic, text_color);
        x += ICON_SM + 6.0;
    }
    painter.text(
        Pos2::new(x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        text_color,
    );
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn icon_button(
    ui: &mut Ui,
    size: f32,
    active: bool,
    enabled: bool,
    danger: bool,
    tooltip: &str,
    paint: impl FnOnce(&Painter, Rect, Color32),
) -> Response {
    let t = theme::tokens(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::splat(size),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hover_t = ui.ctx().animate_bool_with_time(
        resp.id.with("h"),
        resp.hovered() && enabled,
        theme::ANIM_FAST_S,
    );
    let bg = if active {
        t.accent_soft
    } else if resp.is_pointer_button_down_on() && enabled {
        t.surface_pressed
    } else if hover_t > 0.01 {
        if danger {
            t.error_bg.linear_multiply(hover_t)
        } else {
            t.surface_hover.linear_multiply(hover_t)
        }
    } else {
        Color32::TRANSPARENT
    };
    let fg = if !enabled {
        t.text_muted
    } else if danger && resp.hovered() {
        t.error
    } else if active {
        t.accent
    } else if resp.hovered() {
        t.text_primary
    } else {
        t.text_secondary
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), bg);
    if resp.has_focus() && enabled {
        painter.rect_stroke(
            rect,
            CornerRadius::same(RADIUS_CONTROL),
            t.focus_ring(),
            StrokeKind::Middle,
        );
    }
    let icon_size = ICON_SM.min((size - 8.0).max(12.0));
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(icon_size));
    paint(painter, icon_rect, fg);
    let resp = if !tooltip.is_empty() {
        resp.on_hover_text(tooltip)
    } else {
        resp
    };
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn danger_button(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    let t = theme::tokens(ui.ctx());
    let font = theme::font_body();
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), t.accent_fg);
    let w = (galley.size().x + SP_24).max(76.0);
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(w, CONTROL_H),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let bg = if !enabled {
        t.surface_subtle
    } else if resp.is_pointer_button_down_on() {
        t.error.linear_multiply(0.85)
    } else if resp.hovered() {
        t.error
    } else {
        t.error_bg
    };
    let fg = if !enabled {
        t.text_muted
    } else if resp.hovered() || resp.is_pointer_button_down_on() {
        t.accent_fg
    } else {
        t.error
    };
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        bg,
        Stroke::new(1.0_f32, if enabled { t.error_border } else { t.border }),
        StrokeKind::Middle,
    );
    painter.text(rect.center(), Align2::CENTER_CENTER, label, font, fg);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

// =============================================================================
// 2. ToggleSwitch
// =============================================================================

pub fn toggle_switch(ui: &mut Ui, value: &mut bool, enabled: bool) -> Response {
    let t = theme::tokens(ui.ctx());
    let size = Vec2::new(38.0, 22.0);
    let (rect, resp) = ui.allocate_exact_size(
        size,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if enabled && resp.clicked() {
        *value = !*value;
    }
    let anim = ui
        .ctx()
        .animate_bool_with_time(resp.id, *value, theme::ANIM_BASE_S);
    let track_bg = if !enabled {
        t.surface_subtle
    } else {
        lerp_color(t.border_strong, t.accent, theme::ease_out_cubic(anim))
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(11), track_bg);
    if resp.has_focus() && enabled {
        painter.rect_stroke(
            rect.expand(1.5),
            CornerRadius::same(12),
            t.focus_ring(),
            StrokeKind::Middle,
        );
    }
    let knob_r = 8.0_f32;
    let x0 = rect.left() + 11.0;
    let x1 = rect.right() - 11.0;
    let kx = x0 + (x1 - x0) * theme::ease_out_cubic(anim);
    painter.circle_filled(
        Pos2::new(kx, rect.center().y),
        knob_r,
        if enabled { t.accent_fg } else { t.text_muted },
    );
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

// =============================================================================
// 3. SegmentedControl (+ `segmented` alias)
// =============================================================================

pub fn segmented_control(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    options: &[&str],
    selected: &mut usize,
) -> bool {
    let t = theme::tokens(ui.ctx());
    let mut changed = false;
    Frame::new()
        .fill(t.surface_subtle)
        .stroke(t.hairline())
        .corner_radius(CornerRadius::same(RADIUS_CONTROL + 1))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(|ui| {
                for (i, label) in options.iter().enumerate() {
                    let is_sel = *selected == i;
                    let font = theme::font_caption();
                    let galley = ui.painter().layout_no_wrap(
                        (*label).to_owned(),
                        font.clone(),
                        t.text_primary,
                    );
                    let w = (galley.size().x + SP_16).max(48.0);
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::click());
                    let id = ui.id().with(&id_salt).with(i);
                    let anim = ui
                        .ctx()
                        .animate_bool_with_time(id, is_sel, theme::ANIM_BASE_S);
                    if anim > 0.01 {
                        let fill = t.surface.linear_multiply(theme::ease_out_cubic(anim));
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(RADIUS_CONTROL - 1),
                            fill,
                        );
                        if is_sel {
                            ui.painter().rect_stroke(
                                rect,
                                CornerRadius::same(RADIUS_CONTROL - 1),
                                t.hairline(),
                                StrokeKind::Middle,
                            );
                        }
                    } else if resp.hovered() {
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(RADIUS_CONTROL - 1),
                            t.surface_hover,
                        );
                    }
                    let fg = if is_sel || resp.hovered() {
                        t.text_primary
                    } else {
                        t.text_secondary
                    };
                    ui.painter()
                        .text(rect.center(), Align2::CENTER_CENTER, *label, font, fg);
                    if resp.has_focus() {
                        ui.painter().rect_stroke(
                            rect,
                            CornerRadius::same(RADIUS_CONTROL - 1),
                            t.focus_ring(),
                            StrokeKind::Middle,
                        );
                    }
                    if resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                        && !is_sel
                    {
                        *selected = i;
                        changed = true;
                    }
                }
            });
        });
    changed
}

pub fn segmented(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    options: &[&str],
    selected: &mut usize,
) -> bool {
    segmented_control(ui, id_salt, options, selected)
}

// =============================================================================
// 4. TextInput & PasswordInput
// =============================================================================

pub fn text_input(
    ui: &mut Ui,
    label: &str,
    value: &mut String,
    hint: &str,
    helper: Option<&str>,
    error: Option<&str>,
) -> Response {
    let t = theme::tokens(ui.ctx());
    if !label.is_empty() {
        ui.label(
            RichText::new(label)
                .font(theme::font_caption())
                .strong()
                .color(t.text_primary),
        );
        ui.add_space(SP_4);
    }
    let has_err = error.is_some();
    let frame_resp = Frame::new()
        .fill(t.surface)
        .stroke(if has_err {
            Stroke::new(1.0_f32, t.error)
        } else {
            t.hairline()
        })
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(INPUT_PAD_X as i8, 0))
        .show(ui, |ui| {
            ui.set_min_height(CONTROL_H);
            ui.centered_and_justified(|ui| {
                ui.add(
                    egui::TextEdit::singleline(value)
                        .frame(false)
                        .hint_text(hint)
                        .text_color(t.text_primary)
                        .desired_width(f32::INFINITY)
                        .font(theme::font_body()),
                )
            })
            .inner
        });
    let resp = frame_resp.inner;
    if resp.has_focus() && !has_err {
        ui.painter().rect_stroke(
            frame_resp.response.rect,
            CornerRadius::same(RADIUS_CONTROL),
            t.focus_ring(),
            StrokeKind::Middle,
        );
    }
    if let Some(err) = error {
        ui.add_space(SP_4);
        ui.label(theme::type_error(err, t));
    } else if let Some(help) = helper {
        ui.add_space(SP_4);
        ui.label(theme::type_muted(help, t));
    }
    resp
}

pub fn password_input(
    ui: &mut Ui,
    label: &str,
    value: &mut String,
    reveal: &mut bool,
    hint: &str,
    error: Option<&str>,
) -> Response {
    let t = theme::tokens(ui.ctx());
    if !label.is_empty() {
        ui.label(
            RichText::new(label)
                .font(theme::font_caption())
                .strong()
                .color(t.text_primary),
        );
        ui.add_space(SP_4);
    }
    let has_err = error.is_some();
    let frame_resp = Frame::new()
        .fill(t.surface)
        .stroke(if has_err {
            Stroke::new(1.0_f32, t.error)
        } else {
            t.hairline()
        })
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(INPUT_PAD_X as i8, 0))
        .show(ui, |ui| {
            ui.set_min_height(CONTROL_H);
            ui.horizontal(|ui| {
                let edit_w = (ui.available_width() - 32.0).max(60.0);
                let resp = ui.add_sized(
                    [edit_w, CONTROL_H - 4.0],
                    egui::TextEdit::singleline(value)
                        .password(!*reveal)
                        .frame(false)
                        .hint_text(hint)
                        .text_color(t.text_primary)
                        .font(theme::font_body()),
                );
                let tip = if *reveal {
                    "Hide password"
                } else {
                    "Show password"
                };
                if icon_button(ui, 28.0, *reveal, true, false, tip, |p, r, c| {
                    icons::paint_ui_icon(
                        p,
                        r,
                        if *reveal { UiIcon::EyeOff } else { UiIcon::Eye },
                        c,
                    );
                })
                .clicked()
                {
                    *reveal = !*reveal;
                }
                resp
            })
            .inner
        });
    let resp = frame_resp.inner;
    if resp.has_focus() && !has_err {
        ui.painter().rect_stroke(
            frame_resp.response.rect,
            CornerRadius::same(RADIUS_CONTROL),
            t.focus_ring(),
            StrokeKind::Middle,
        );
    }
    if let Some(err) = error {
        ui.add_space(SP_4);
        ui.label(theme::type_error(err, t));
    }
    resp
}

// =============================================================================
// 5. SelectInput (clean dropdown using ComboBox styled with theme tokens)
// =============================================================================

pub fn select_input(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    label: &str,
    options: &[&str],
    selected: &mut usize,
    width: f32,
) -> bool {
    let t = theme::tokens(ui.ctx());
    if !label.is_empty() {
        ui.label(
            RichText::new(label)
                .font(theme::font_caption())
                .strong()
                .color(t.text_primary),
        );
        ui.add_space(SP_4);
    }
    let current = options.get(*selected).copied().unwrap_or("Select…");
    let mut changed = false;
    egui::ComboBox::from_id_salt(id_salt)
        .width(width)
        .selected_text(
            RichText::new(current)
                .font(theme::font_body())
                .color(t.text_primary),
        )
        .show_ui(ui, |ui| {
            for (idx, opt) in options.iter().enumerate() {
                if ui
                    .selectable_label(
                        *selected == idx,
                        RichText::new(*opt)
                            .font(theme::font_body())
                            .color(t.text_primary),
                    )
                    .clicked()
                {
                    if *selected != idx {
                        *selected = idx;
                        changed = true;
                    }
                }
            }
        });
    changed
}

// =============================================================================
// 6. Card Container & Settings Row & Badge Pill
// =============================================================================

pub fn card<R>(ui: &mut Ui, pad: i8, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let t = theme::tokens(ui.ctx());
    Frame::new()
        .fill(t.surface)
        .stroke(t.hairline())
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .shadow(t.shadow_soft())
        .inner_margin(Margin::same(pad))
        .show(ui, |ui| ui.vertical(add_contents).inner)
        .inner
}

/// Elevated white (light) / raised charcoal (dark) card for Recent Files and key containers.
pub fn elevated_card<R>(ui: &mut Ui, pad: i8, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let t = theme::tokens(ui.ctx());
    Frame::new()
        .fill(t.surface_elevated)
        .stroke(t.hairline())
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .shadow(t.shadow_soft())
        .inner_margin(Margin::same(pad))
        .show(ui, |ui| ui.vertical(add_contents).inner)
        .inner
}

/// Category card with visible `#DDD9D3` hairline border, subtle `#FFF9F5` + `#C95D32` hover response.
pub fn category_card<R>(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    outer_width: f32,
    is_active: bool,
    add_contents: impl FnOnce(&mut Ui, f32) -> R,
) -> R {
    let t = theme::tokens(ui.ctx());
    let pad = SP_16 as i8;
    let inner_w = (outer_width - SP_32 - 2.0).max(120.0);
    let card_id = ui.id().with(("cat_card_hov", &id_salt));
    let was_hov = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(card_id))
        .unwrap_or(false);
    let bg = if t.dark {
        t.surface
    } else {
        let paper = Color32::from_rgb(0xF8, 0xF6, 0xE9);
        if is_active || was_hov {
            lerp_color(paper, t.card_hover_bg, 0.30)
        } else {
            paper
        }
    };
    let stroke = if is_active {
        Stroke::new(1.0_f32, t.accent_border)
    } else if was_hov {
        Stroke::new(1.0_f32, t.accent)
    } else {
        t.hairline()
    };
    let fr = Frame::new()
        .fill(bg)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .shadow(t.shadow_soft())
        .inner_margin(Margin::same(pad))
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.vertical(|ui| add_contents(ui, inner_w)).inner
        });
    let hov = ui.rect_contains_pointer(fr.response.rect);
    ui.ctx().data_mut(|d| d.insert_temp(card_id, hov));
    fr.inner
}

/// Shared tool row inside category cards: bordered card with a 26px icon tile, aligned label, far-right star.
pub fn tool_row(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    width: f32,
    icon: IconKind,
    title: &str,
    tooltip: &str,
    is_fav: bool,
) -> (bool, bool) {
    let t = theme::tokens(ui.ctx());
    let row_h = theme::TOOL_ROW_MIN_H;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(width.max(100.0), row_h), Sense::click());
    let hovered = resp.hovered();
    let star_r =
        Rect::from_center_size(Pos2::new(r.right() - 14.0, r.center().y), Vec2::splat(16.0));
    let star_resp = ui
        .interact(star_r, ui.id().with(&id_salt), Sense::click())
        .on_hover_text(if is_fav {
            "Remove from Favorites"
        } else {
            "Add to Favorites"
        });
    let star_hov = star_resp.hovered();

    let hot = hovered || star_hov;
    let hover_t =
        ui.ctx()
            .animate_bool_with_time(resp.id.with("tool_row_hov"), hot, theme::ANIM_FAST_S);
    let k = theme::ease_out_cubic(hover_t);
    let card_radius = CornerRadius::same(RADIUS_CONTROL + 2);
    ui.painter().rect(
        r,
        card_radius,
        if t.dark {
            lerp_color(t.surface_elevated, t.card_hover_bg, k)
        } else {
            let palette = [
                Color32::from_rgb(0xEE, 0xE9, 0xFF),
                Color32::from_rgb(0xE3, 0xF5, 0xFF),
                Color32::from_rgb(0xE7, 0xF9, 0xE8),
                Color32::from_rgb(0xFF, 0xED, 0xDD),
                Color32::from_rgb(0xFF, 0xE9, 0xF2),
                Color32::from_rgb(0xF4, 0xF8, 0xD8),
            ];
            let seed = title
                .bytes()
                .fold(0usize, |n, b| n.wrapping_add(b as usize));
            lerp_color(palette[seed % palette.len()], t.surface_elevated, k * 0.32)
        },
        Stroke::new(1.0_f32, lerp_color(t.border, icons::tool_color(icon), k)),
        StrokeKind::Middle,
    );
    if resp.has_focus() {
        ui.painter()
            .rect_stroke(r, card_radius, t.focus_ring(), StrokeKind::Middle);
    }

    // Fixed 26px icon tile so every tool name aligns on the exact same x-coordinate
    let ic_box =
        Rect::from_center_size(Pos2::new(r.left() + 19.0, r.center().y), Vec2::splat(26.0));
    ui.painter().rect_filled(
        ic_box,
        CornerRadius::same(RADIUS_CONTROL),
        icons::tool_color(icon).linear_multiply(0.16),
    );
    icons::paint_icon_mono(
        ui.painter(),
        Rect::from_center_size(ic_box.center(), Vec2::splat(ICON_SM)),
        icon,
        icons::tool_color(icon),
    );

    let text_x = ic_box.right() + SP_8;
    let max_tw = (star_r.left() - text_x - SP_8).max(40.0);
    let shown = ellipsize_px(ui, title, &theme::font_body(), max_tw);
    ui.painter().text(
        Pos2::new(text_x, r.center().y),
        Align2::LEFT_CENTER,
        shown,
        theme::font_body(),
        t.text_primary,
    );

    // Far-right favorite star: rust when active, muted gray on hover or inactive
    if is_fav || hovered || star_hov {
        icons::paint_star(
            ui.painter(),
            star_r.shrink(2.0),
            is_fav,
            if is_fav { t.accent } else { t.text_muted },
        );
    }

    let star_clicked = star_resp.clicked();
    let row_clicked = if star_clicked {
        false
    } else if !tooltip.is_empty() {
        resp.on_hover_text(tooltip).clicked()
    } else {
        resp.clicked()
    };
    if hot {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    (row_clicked, star_clicked)
}

/// Shared 2×2 Quick Action tile: equal height, bordered card, 16px pad, fixed 36px icon container, calm rust hover/active.
pub fn quick_action_tile(
    ui: &mut Ui,
    width: f32,
    height: f32,
    icon: IconKind,
    title: &str,
    subtitle: &str,
    highlighted: bool,
) -> bool {
    let t = theme::tokens(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(width.max(120.0), height.max(60.0)),
        Sense::click(),
    );
    let hovered = resp.hovered();
    let hover_t =
        ui.ctx()
            .animate_bool_with_time(resp.id.with("qa_hov"), hovered, theme::ANIM_FAST_S);
    let k = theme::ease_out_cubic(hover_t);
    let base_bg = if highlighted {
        t.accent_soft
    } else {
        t.surface_elevated
    };
    let base_stroke = if highlighted {
        t.accent_border
    } else {
        t.border
    };
    let radius = CornerRadius::same(RADIUS_CARD);
    ui.painter().rect(
        rect,
        radius,
        lerp_color(base_bg, t.accent_soft, k),
        Stroke::new(1.0_f32, lerp_color(base_stroke, t.accent, k)),
        StrokeKind::Middle,
    );
    if resp.has_focus() {
        ui.painter()
            .rect_stroke(rect, radius, t.focus_ring(), StrokeKind::Middle);
    }

    // Fixed 36px icon container with 16px left padding
    let ic_box = Rect::from_min_size(
        Pos2::new(rect.left() + SP_16, rect.center().y - 18.0),
        Vec2::splat(36.0),
    );
    ui.painter().rect_filled(
        ic_box,
        CornerRadius::same(RADIUS_CONTROL + 2),
        icons::tool_color(icon).linear_multiply(0.16 + k * 0.10),
    );
    icons::paint_icon_mono(
        ui.painter(),
        Rect::from_center_size(ic_box.center(), Vec2::splat(ICON_TOOL)),
        icon,
        icons::tool_color(icon),
    );

    let tx = ic_box.right() + SP_12;
    let max_tw = (rect.right() - SP_16 - tx).max(40.0);
    let shown_title = ellipsize_px(ui, title, &theme::font_body(), max_tw);
    let shown_sub = ellipsize_px(ui, subtitle, &theme::font_caption(), max_tw);
    ui.painter().text(
        Pos2::new(tx, rect.center().y - 9.0),
        Align2::LEFT_CENTER,
        shown_title,
        theme::font_body(),
        t.text_primary,
    );
    ui.painter().text(
        Pos2::new(tx, rect.center().y + 9.0),
        Align2::LEFT_CENTER,
        shown_sub,
        theme::font_caption(),
        t.text_secondary,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

pub fn options_card<R>(ui: &mut Ui, title: &str, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let t = theme::tokens(ui.ctx());
    card(ui, SP_16 as i8, |ui| {
        if !title.is_empty() {
            ui.label(theme::type_section_title(title, t));
            ui.add_space(SP_12);
        }
        add_contents(ui)
    })
}

pub fn badge_pill(ui: &mut Ui, text: &str, fg: Color32, bg: Color32, border: Color32) {
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text)
                    .font(theme::font_micro())
                    .strong()
                    .color(fg),
            );
        });
}

pub fn settings_row(ui: &mut Ui, title: &str, description: &str, right: impl FnOnce(&mut Ui)) {
    let t = theme::tokens(ui.ctx());
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(theme::type_body_strong(title, t));
            if !description.is_empty() {
                ui.label(theme::type_caption(description, t));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), right);
    });
    ui.add_space(SP_8);
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, t.border);
    ui.add_space(SP_8);
}

// =============================================================================
// 7. Toolbar Strip
// =============================================================================

pub fn toolbar<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let t = theme::tokens(ui.ctx());
    Frame::new()
        .fill(t.surface)
        .stroke(t.hairline())
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .shadow(t.shadow_soft())
        .inner_margin(Margin::symmetric(SP_16 as i8, SP_8 as i8))
        .show(ui, |ui| {
            ui.set_min_height(CONTROL_H);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = SP_8;
                add_contents(ui)
            })
            .inner
        })
        .inner
}

// =============================================================================
// 8. StatusBanner & Toast
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Warning,
    Error,
}

pub fn status_banner(
    ui: &mut Ui,
    kind: ToastKind,
    title: &str,
    detail: &str,
    actions: impl FnOnce(&mut Ui),
) {
    let t = theme::tokens(ui.ctx());
    let (bg, border, fg, icon) = match kind {
        ToastKind::Info => (t.info_bg, t.info_border, t.info, UiIcon::Info),
        ToastKind::Success => (t.success_bg, t.success_border, t.success, UiIcon::Check),
        ToastKind::Warning => (
            t.warning_bg,
            t.warning_border,
            t.warning,
            UiIcon::AlertTriangle,
        ),
        ToastKind::Error => (t.error_bg, t.error_border, t.error, UiIcon::AlertTriangle),
    };
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::symmetric(SP_16 as i8, SP_12 as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (ir, _) = ui.allocate_exact_size(Vec2::splat(ICON_MD), Sense::hover());
                icons::paint_ui_icon(ui.painter(), ir.shrink(1.0), icon, fg);
                ui.add_space(SP_4);
                if detail.is_empty() {
                    ui.label(
                        RichText::new(title)
                            .font(theme::font_body())
                            .strong()
                            .color(fg),
                    );
                } else {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        if !title.is_empty() {
                            ui.label(
                                RichText::new(title)
                                    .font(theme::font_body())
                                    .strong()
                                    .color(fg),
                            );
                        }
                        ui.label(
                            RichText::new(detail)
                                .font(theme::font_caption())
                                .color(t.text_secondary),
                        );
                    });
                }
                ui.with_layout(Layout::right_to_left(Align::Center), actions);
            });
        });
}

pub fn toast(ui: &mut Ui, kind: ToastKind, message: &str, actions: impl FnOnce(&mut Ui)) {
    status_banner(ui, kind, message, "", actions);
}

// =============================================================================
// 9. ProgressCard
// =============================================================================

pub fn progress_card(
    ui: &mut Ui,
    title: &str,
    step: &str,
    progress: f32,
    elapsed_secs: f32,
    cancel_clicked: &mut bool,
) {
    let t = theme::tokens(ui.ctx());
    let pct = (progress.clamp(0.0, 1.0) * 100.0).round() as u32;
    Frame::new()
        .fill(t.surface)
        .stroke(t.hairline())
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .shadow(t.shadow_modal())
        .inner_margin(Margin::same(SP_24 as i8))
        .show(ui, |ui| {
            ui.set_width(380.0);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    let (sr, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                    let time = ui.input(|i| i.time) as f32;
                    let a0 = time * 4.2;
                    let st = Stroke::new(2.0_f32, t.accent);
                    let mut pts = Vec::with_capacity(14);
                    for i in 0..=12 {
                        let a = a0 + (i as f32 / 12.0) * std::f32::consts::PI * 1.45;
                        pts.push(Pos2::new(
                            sr.center().x + 8.0 * a.cos(),
                            sr.center().y + 8.0 * a.sin(),
                        ));
                    }
                    ui.painter().add(egui::Shape::line(pts, st));
                    ui.add_space(SP_8);
                    ui.label(theme::type_section_title(title, t));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{}%", pct))
                                .font(theme::font_caption())
                                .strong()
                                .color(t.accent),
                        );
                    });
                });
                ui.add_space(SP_8);
                ui.label(theme::type_caption(step, t));
                ui.add_space(SP_12);
                let (bar, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
                ui.painter()
                    .rect_filled(bar, CornerRadius::same(3), t.surface_subtle);
                let fill_w = (bar.width() * progress.clamp(0.03, 1.0)).max(6.0);
                let fill_r = Rect::from_min_size(bar.min, Vec2::new(fill_w, bar.height()));
                ui.painter()
                    .rect_filled(fill_r, CornerRadius::same(3), t.accent);
                ui.add_space(SP_12);
                ui.horizontal(|ui| {
                    ui.label(theme::type_muted(
                        format!("{:.1}s elapsed · local processing", elapsed_secs),
                        t,
                    ));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if secondary_button(ui, "Cancel", true).clicked() {
                            *cancel_clicked = true;
                        }
                    });
                });
            });
        });
}

// =============================================================================
// 10. ModalCard & ConfirmDialog
// =============================================================================

pub fn modal_card<R>(
    ctx: &egui::Context,
    id: &str,
    width: f32,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let t = theme::tokens(ctx);
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new(id).with("backdrop"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (_, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(screen, 0.0, t.backdrop);
        });
    egui::Area::new(egui::Id::new(id))
        .order(egui::Order::Tooltip)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            Frame::new()
                .fill(t.surface)
                .stroke(t.hairline())
                .corner_radius(CornerRadius::same(RADIUS_CARD))
                .shadow(t.shadow_modal())
                .inner_margin(Margin::same(SP_24 as i8))
                .show(ui, |ui| {
                    ui.set_width(width.min(screen.width() - SP_32));
                    add_contents(ui)
                })
                .inner
        })
        .inner
}

pub enum ConfirmOutcome {
    None,
    Confirmed,
    Cancelled,
}

pub fn confirm_dialog(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    message: &str,
    confirm_label: &str,
    danger: bool,
) -> ConfirmOutcome {
    let t = theme::tokens(ctx);
    let mut outcome = ConfirmOutcome::None;
    modal_card(ctx, id, 420.0, |ui| {
        ui.vertical(|ui| {
            ui.label(theme::type_section_title(title, t));
            ui.add_space(SP_8);
            ui.label(theme::type_body_secondary(message, t));
            ui.add_space(SP_24);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let confirm_resp = if danger {
                        danger_button(ui, confirm_label, true)
                    } else {
                        primary_button(ui, confirm_label, true, false)
                    };
                    if confirm_resp.clicked() {
                        outcome = ConfirmOutcome::Confirmed;
                    }
                    if secondary_button(ui, "Cancel", true).clicked() {
                        outcome = ConfirmOutcome::Cancelled;
                    }
                });
            });
        });
    });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        outcome = ConfirmOutcome::Cancelled;
    }
    outcome
}

// =============================================================================
// 11. DropZone & EmptyState
// =============================================================================

/// Hero drop zone with centered upload icon, title, description, and primary Add Files CTA.
pub fn drop_zone_hero(
    ui: &mut Ui,
    width: f32,
    min_height: f32,
    title: &str,
    subtitle: &str,
    button_label: &str,
) -> bool {
    let t = theme::tokens(ui.ctx());
    let h = min_height.max(220.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width.max(200.0), h), Sense::click());
    let file_hover = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
    let bg = if file_hover {
        t.accent_soft
    } else if resp.hovered() {
        t.card_hover_bg
    } else {
        t.surface_elevated
    };
    let border_col = if file_hover || resp.hovered() {
        t.accent
    } else {
        t.border
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(RADIUS_CARD), bg);
    draw_dashed_rect(
        painter,
        rect.shrink(1.0),
        6.0,
        5.0,
        Stroke::new(1.0_f32, border_col),
    );

    let cy = rect.center().y;
    let badge_rect =
        Rect::from_center_size(Pos2::new(rect.center().x, cy - 52.0), Vec2::splat(40.0));
    painter.rect(
        badge_rect,
        CornerRadius::same(RADIUS_CONTROL + 2),
        t.accent_soft,
        Stroke::new(1.0_f32, t.accent_border),
        StrokeKind::Middle,
    );
    icons::paint_ui_icon(painter, badge_rect.shrink(10.0), UiIcon::Upload, t.accent);

    painter.text(
        Pos2::new(rect.center().x, cy - 12.0),
        Align2::CENTER_CENTER,
        title,
        theme::font_section_lg(),
        t.text_primary,
    );
    painter.text(
        Pos2::new(rect.center().x, cy + 12.0),
        Align2::CENTER_CENTER,
        subtitle,
        theme::font_caption(),
        t.text_secondary,
    );

    let btn_rect = Rect::from_center_size(
        Pos2::new(rect.center().x, cy + 50.0),
        Vec2::new(136.0, CONTROL_H),
    );
    let btn_resp = ui.interact(btn_rect, resp.id.with("hero_add_btn"), Sense::click());
    let btn_bg = if btn_resp.is_pointer_button_down_on() {
        t.accent_pressed
    } else if btn_resp.hovered() {
        t.accent_hover
    } else {
        t.accent
    };
    painter.rect_filled(btn_rect, CornerRadius::same(RADIUS_CONTROL), btn_bg);
    let galley = painter.layout_no_wrap(button_label.to_owned(), theme::font_body(), t.accent_fg);
    let total_w = ICON_SM + 6.0 + galley.size().x;
    let start_x = btn_rect.center().x - total_w * 0.5;
    let icon_r = Rect::from_center_size(
        Pos2::new(start_x + ICON_SM * 0.5, btn_rect.center().y),
        Vec2::splat(ICON_SM),
    );
    icons::paint_ui_icon(painter, icon_r, UiIcon::Plus, t.accent_fg);
    painter.text(
        Pos2::new(start_x + ICON_SM + 6.0, btn_rect.center().y),
        Align2::LEFT_CENTER,
        button_label,
        theme::font_body(),
        t.accent_fg,
    );

    if resp.hovered() || btn_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked() || btn_resp.clicked()
}

pub fn drop_zone(ui: &mut Ui, width: f32, height: f32, title: &str, subtitle: &str) -> bool {
    let t = theme::tokens(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(width.max(180.0), height.max(140.0)),
        Sense::click(),
    );
    let file_hover = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
    let bg = if file_hover {
        t.accent_soft
    } else if resp.hovered() {
        t.card_hover_bg
    } else {
        t.surface_elevated
    };
    let border_col = if file_hover || resp.hovered() {
        t.accent
    } else {
        t.border
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(RADIUS_CARD), bg);
    draw_dashed_rect(
        painter,
        rect.shrink(1.0),
        6.0,
        5.0,
        Stroke::new(1.0_f32, border_col),
    );

    let badge_rect = Rect::from_center_size(
        Pos2::new(rect.center().x, rect.center().y - 26.0),
        Vec2::splat(36.0),
    );
    painter.rect(
        badge_rect,
        CornerRadius::same(RADIUS_CONTROL + 2),
        t.accent_soft,
        Stroke::new(1.0_f32, t.accent_border),
        StrokeKind::Middle,
    );
    icons::paint_ui_icon(painter, badge_rect.shrink(9.0), UiIcon::Upload, t.accent);

    painter.text(
        Pos2::new(rect.center().x, rect.center().y + 12.0),
        Align2::CENTER_CENTER,
        title,
        theme::font_card_title(),
        t.text_primary,
    );
    painter.text(
        Pos2::new(rect.center().x, rect.center().y + 34.0),
        Align2::CENTER_CENTER,
        subtitle,
        theme::font_caption(),
        t.text_secondary,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

pub fn empty_state(
    ui: &mut Ui,
    icon: UiIcon,
    title: &str,
    description: &str,
    primary_label: Option<&str>,
) -> bool {
    let t = theme::tokens(ui.ctx());
    let mut clicked = false;
    Frame::new()
        .fill(t.surface)
        .stroke(t.hairline())
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .shadow(t.shadow_soft())
        .inner_margin(Margin::same(SP_32 as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                let (br, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                ui.painter().rect_filled(
                    br,
                    CornerRadius::same(RADIUS_CONTROL + 2),
                    t.surface_subtle,
                );
                icons::paint_ui_icon(ui.painter(), br.shrink(10.0), icon, t.text_secondary);
                ui.add_space(SP_12);
                ui.label(theme::type_section_title(title, t));
                ui.add_space(SP_4);
                ui.label(theme::type_caption(description, t));
                if let Some(lbl) = primary_label {
                    ui.add_space(SP_16);
                    if primary_button(ui, lbl, true, false).clicked() {
                        clicked = true;
                    }
                }
            });
        });
    clicked
}

// =============================================================================
// 12. ToolHeader, FileHeader, FileRow
// =============================================================================

pub fn tool_header(ui: &mut Ui, icon: IconKind, title: &str, description: &str) {
    let t = theme::tokens(ui.ctx());
    ui.horizontal(|ui| {
        let (br, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
        ui.painter().rect_filled(
            br,
            CornerRadius::same(RADIUS_CONTROL + 2),
            icons::tool_color(icon).linear_multiply(0.16),
        );
        ui.painter().rect_stroke(
            br,
            CornerRadius::same(RADIUS_CONTROL + 2),
            Stroke::new(1.0_f32, t.accent_border),
            StrokeKind::Middle,
        );
        icons::paint_icon_mono(ui.painter(), br.shrink(8.0), icon, icons::tool_color(icon));
        ui.add_space(SP_12);
        ui.vertical(|ui| {
            ui.label(theme::type_page_title(title, t));
            if !description.is_empty() {
                ui.label(theme::type_body_secondary(description, t));
            }
        });
    });
}

pub fn file_header(ui: &mut Ui, name: &str, meta_line: &str) -> (bool, bool) {
    let t = theme::tokens(ui.ctx());
    let mut change = false;
    let mut clear = false;
    Frame::new()
        .fill(t.surface)
        .stroke(t.hairline())
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .shadow(t.shadow_soft())
        .inner_margin(Margin::same(SP_16 as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (irect, _) =
                    ui.allocate_exact_size(Vec2::splat(theme::CAT_ICON_BOX), Sense::hover());
                ui.painter().rect(
                    irect,
                    CornerRadius::same(RADIUS_CONTROL),
                    t.accent_soft,
                    Stroke::new(1.0_f32, t.accent_border),
                    StrokeKind::Middle,
                );
                icons::paint_ui_icon(ui.painter(), irect.shrink(7.0), UiIcon::File, t.accent);
                ui.add_space(SP_8);
                let avail = (ui.available_width() - 260.0).max(120.0);
                let shown = ellipsize_px(ui, name, &theme::font_body(), avail);
                let is_truncated = shown != name;
                let lbl = ui.label(
                    RichText::new(shown)
                        .font(theme::font_body())
                        .strong()
                        .color(t.text_primary),
                );
                if is_truncated {
                    lbl.on_hover_text(name);
                }
                if !meta_line.is_empty() {
                    badge_pill(ui, meta_line, t.text_secondary, t.surface_subtle, t.border);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ghost_button(ui, "Clear", false, true).clicked() {
                        clear = true;
                    }
                    if ghost_button(ui, "Change", false, true).clicked() {
                        change = true;
                    }
                });
            });
        });
    (change, clear)
}

pub struct FileRowOutput {
    pub clicked: bool,
    pub move_up: bool,
    pub move_down: bool,
    pub remove: bool,
}

pub fn file_row(
    ui: &mut Ui,
    index: usize,
    total: usize,
    name: &str,
    full_path: &str,
    meta: &str,
    badge: Option<(&str, ToastKind)>,
    reorderable: bool,
) -> FileRowOutput {
    let t = theme::tokens(ui.ctx());
    let mut out = FileRowOutput {
        clicked: false,
        move_up: false,
        move_down: false,
        remove: false,
    };
    let avail_w = ui.available_width().max(260.0);
    let row_h = 46.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, row_h), Sense::hover());
    let hovered = ui.rect_contains_pointer(rect);
    let hover_t = ui.ctx().animate_bool_with_time(
        ui.id().with(("frow_bg", index, name)),
        hovered,
        theme::ANIM_FAST_S,
    );
    let k = theme::ease_out_cubic(hover_t);
    let bg = lerp_color(t.surface_elevated, t.card_hover_bg, k);
    let border = Stroke::new(1.0_f32, lerp_color(t.border_soft, t.accent_border, k));
    ui.painter().rect(
        rect,
        CornerRadius::same(RADIUS_CONTROL + 2),
        bg,
        border,
        StrokeKind::Middle,
    );

    // Fixed aligned column grid: # | icon tile + filename | metadata | status pill | action buttons
    let x_idx = rect.left() + SP_12;
    let x_icon = rect.left() + 34.0;
    let x_name = x_icon + 32.0;
    let act_w = if reorderable { 98.0 } else { 36.0 };
    let badge_w = if badge.is_some() { 84.0 } else { 0.0 };
    let meta_w = if !meta.is_empty() && avail_w > 480.0 {
        130.0
    } else {
        0.0
    };

    let x_act = rect.right() - SP_8 - act_w;
    let x_badge = x_act
        - if badge.is_some() {
            SP_12 + badge_w
        } else {
            0.0
        };
    let x_meta = x_badge - if meta_w > 0.0 { SP_12 + meta_w } else { 0.0 };
    let max_name_w = (x_meta - x_name - SP_12).max(80.0);

    let painter = ui.painter();
    painter.text(
        Pos2::new(x_idx, rect.center().y),
        Align2::LEFT_CENTER,
        format!("{}", index + 1),
        theme::font_caption(),
        t.text_muted,
    );
    let icon_box =
        Rect::from_center_size(Pos2::new(x_icon + 10.0, rect.center().y), Vec2::splat(28.0));
    painter.rect(
        icon_box,
        CornerRadius::same(RADIUS_CONTROL),
        lerp_color(t.surface_subtle, t.accent_soft, k),
        Stroke::new(1.0_f32, lerp_color(t.border_soft, t.accent_border, k)),
        StrokeKind::Middle,
    );
    icons::paint_ui_icon(painter, icon_box.shrink(6.0), UiIcon::File, t.accent);

    let shown = ellipsize_px(ui, name, &theme::font_body(), max_name_w);
    let name_rect = Rect::from_min_max(
        Pos2::new(x_name, rect.top() + 4.0),
        Pos2::new(x_name + max_name_w, rect.bottom() - 4.0),
    );
    let name_resp = ui
        .interact(
            name_rect,
            ui.id().with(("frow_name", index, name)),
            Sense::click(),
        )
        .on_hover_text(full_path);
    painter.text(
        Pos2::new(x_name, rect.center().y),
        Align2::LEFT_CENTER,
        shown,
        theme::font_body(),
        t.text_primary,
    );
    if name_resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        out.clicked = true;
    }

    if meta_w > 0.0 && !meta.is_empty() {
        let shown_meta = ellipsize_px(ui, meta, &theme::font_caption(), meta_w);
        painter.text(
            Pos2::new(x_meta, rect.center().y),
            Align2::LEFT_CENTER,
            shown_meta,
            theme::font_caption(),
            t.text_secondary,
        );
    }

    if let Some((lbl, kind)) = badge {
        let (fg, bg_p, bd_p) = match kind {
            ToastKind::Success => (t.success, t.success_bg, t.success_border),
            ToastKind::Error => (t.error, t.error_bg, t.error_border),
            ToastKind::Warning => (t.warning, t.warning_bg, t.warning_border),
            ToastKind::Info => (t.info, t.info_bg, t.info_border),
        };
        let pill_r = Rect::from_min_size(
            Pos2::new(x_badge, rect.center().y - 11.0),
            Vec2::new(badge_w - 4.0, 22.0),
        );
        painter.rect(
            pill_r,
            CornerRadius::same(11),
            bg_p,
            Stroke::new(1.0_f32, bd_p),
            StrokeKind::Middle,
        );
        painter.text(
            pill_r.center(),
            Align2::CENTER_CENTER,
            lbl,
            theme::font_micro(),
            fg,
        );
    }

    // Actions pinned flush to the right edge
    let rem_r = Rect::from_center_size(
        Pos2::new(rect.right() - SP_20 - 4.0, rect.center().y),
        Vec2::splat(28.0),
    );
    let rem_resp = ui
        .interact(
            rem_r,
            ui.id().with(("frow_rem", index, name)),
            Sense::click(),
        )
        .on_hover_text("Remove");
    if rem_resp.hovered() {
        painter.rect_filled(rem_r, CornerRadius::same(RADIUS_CONTROL), t.error_bg);
    }
    icons::paint_ui_icon(
        painter,
        rem_r.shrink(6.0),
        UiIcon::Trash,
        if rem_resp.hovered() {
            t.error
        } else {
            t.text_secondary
        },
    );
    if rem_resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        out.remove = true;
    }

    if reorderable {
        let dn_r = Rect::from_center_size(
            Pos2::new(rem_r.left() - 34.0, rect.center().y),
            Vec2::splat(30.0),
        );
        let up_r = Rect::from_center_size(
            Pos2::new(dn_r.left() - 34.0, rect.center().y),
            Vec2::splat(30.0),
        );
        let can_dn = index + 1 < total;
        let can_up = index > 0;
        let dn_resp = ui
            .interact(dn_r, ui.id().with(("frow_dn", index, name)), Sense::click())
            .on_hover_text("Move down");
        let up_resp = ui
            .interact(up_r, ui.id().with(("frow_up", index, name)), Sense::click())
            .on_hover_text("Move up");
        let up_bg = if !can_up {
            t.surface_subtle
        } else if up_resp.hovered() {
            t.accent_soft
        } else {
            t.surface_subtle
        };
        let dn_bg = if !can_dn {
            t.surface_subtle
        } else if dn_resp.hovered() {
            t.accent_soft
        } else {
            t.surface_subtle
        };
        painter.rect(
            up_r,
            CornerRadius::same(8),
            up_bg,
            t.hairline_soft(),
            StrokeKind::Middle,
        );
        painter.rect(
            dn_r,
            CornerRadius::same(8),
            dn_bg,
            t.hairline_soft(),
            StrokeKind::Middle,
        );
        icons::paint_ui_icon(
            painter,
            dn_r.shrink(7.0),
            UiIcon::ArrowDown,
            if can_dn {
                t.text_secondary
            } else {
                t.text_muted
            },
        );
        icons::paint_ui_icon(
            painter,
            up_r.shrink(7.0),
            UiIcon::ArrowUp,
            if can_up {
                t.text_secondary
            } else {
                t.text_muted
            },
        );
        if can_dn
            && dn_resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
        {
            out.move_down = true;
        }
        if can_up
            && up_resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
        {
            out.move_up = true;
        }
    }
    out
}

// =============================================================================
// 13. ToolWorkspace (2-column layout: left workspace, right sticky OptionsCard)
// =============================================================================

pub fn tool_workspace(
    ui: &mut Ui,
    options_title: &str,
    left: impl FnOnce(&mut Ui),
    right_options: impl FnOnce(&mut Ui),
    right_footer: impl FnOnce(&mut Ui),
) {
    let t = theme::tokens(ui.ctx());
    let avail_w = ui.available_width();
    let screen_h = ui.ctx().screen_rect().height();
    let top = ui.cursor().top();
    let bottom = ui.clip_rect().bottom();
    let avail_h = ui
        .available_height()
        .max((bottom - top - SP_16).max(300.0))
        .min(screen_h);
    // Preserve a useful options rail without exceeding the width available to
    // the workspace. The previous independent minimum widths overflowed on
    // compact windows (and could hide the right hand controls entirely).
    let gap = SP_16.min((avail_w * 0.04).max(0.0));
    let compact = avail_w < 760.0;
    let right_w = if compact {
        (avail_w * 0.40).clamp(220.0, 280.0)
    } else {
        (avail_w * 0.30).clamp(280.0, 340.0)
    }
    .min((avail_w - gap - 220.0).max(0.0));
    let left_w = (avail_w - right_w - gap).max(0.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        // Left workspace
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, avail_h),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(left_w);
                ui.set_min_height(avail_h);
                left(ui);
            },
        );

        // Right fixed OptionsCard with scrollable options + sticky bottom action
        ui.allocate_ui_with_layout(
            Vec2::new(right_w, avail_h),
            Layout::top_down(Align::LEFT),
            |ui| {
                Frame::new()
                    .fill(t.surface)
                    .stroke(t.hairline())
                    .corner_radius(CornerRadius::same(RADIUS_CARD))
                    .shadow(t.shadow_soft())
                    .inner_margin(Margin::same(SP_16 as i8))
                    .show(ui, |ui| {
                        ui.set_width((right_w - SP_32).max(200.0));
                        let inner_max_h = (avail_h - SP_32).max(160.0);
                        ui.set_min_height(inner_max_h);
                        if !options_title.is_empty() {
                            ui.label(theme::type_section_title(options_title, t));
                            ui.add_space(SP_12);
                        }
                        let footer_reserve = 78.0;
                        let scroll_h = (inner_max_h - footer_reserve - 44.0).max(96.0);
                        egui::ScrollArea::vertical()
                            .id_salt(("tool_opts_scroll", options_title))
                            .max_height(scroll_h)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                right_options(ui);
                            });
                        ui.add_space(SP_12);
                        let (sep, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 1.0),
                            Sense::hover(),
                        );
                        ui.painter().rect_filled(sep, 0.0, t.border);
                        ui.add_space(SP_12);
                        right_footer(ui);
                    });
            },
        );
    });
}

// =============================================================================
// 14. PageStrip Header (zoom - / + / Fit controls for live scrollable preview)
// =============================================================================

pub fn page_strip_header(ui: &mut Ui, title: &str, page_count: usize, zoom: &mut f32) {
    let t = theme::tokens(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(theme::type_body_strong(title, t));
        if page_count > 0 {
            badge_pill(
                ui,
                &format!(
                    "{} page{}",
                    page_count,
                    if page_count == 1 { "" } else { "s" }
                ),
                t.text_secondary,
                t.surface_subtle,
                t.border,
            );
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ghost_button(ui, "Fit", (*zoom - 1.0).abs() < 0.02, true).clicked() {
                *zoom = 1.0;
            }
            ui.label(
                RichText::new(format!("{}%", (*zoom * 100.0).round() as i32))
                    .font(theme::font_caption())
                    .color(t.text_secondary),
            );
            if icon_button(ui, 28.0, false, *zoom < 2.0, false, "Zoom in", |p, r, c| {
                icons::paint_ui_icon(p, r, UiIcon::ZoomIn, c);
            })
            .clicked()
            {
                *zoom = (*zoom + 0.25).min(2.0);
            }
            if icon_button(
                ui,
                28.0,
                false,
                *zoom > 0.5,
                false,
                "Zoom out",
                |p, r, c| {
                    icons::paint_ui_icon(p, r, UiIcon::ZoomOut, c);
                },
            )
            .clicked()
            {
                *zoom = (*zoom - 0.25).max(0.5);
            }
        });
    });
}

// =============================================================================
// 15. ThumbnailTile (Organize grid: skeleton, 2px accent outline, checkmark,
//     hover quick actions, drag-and-drop friendly)
// =============================================================================

pub struct ThumbnailTileOutput {
    pub resp: Response,
    pub clicked: bool,
    pub rotate_left: bool,
    pub rotate_right: bool,
    pub delete: bool,
}

pub fn thumbnail_tile(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    width: f32,
    texture: Option<&egui::TextureHandle>,
    page_num: u32,
    rotation_deg: i32,
    selected: bool,
    is_dragging: bool,
) -> ThumbnailTileOutput {
    let t = theme::tokens(ui.ctx());
    let thumb_h = width * 1.32;
    let total_h = thumb_h + SP_24;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, total_h), Sense::click_and_drag());
    let card_rect = Rect::from_min_size(rect.min, Vec2::new(width, thumb_h));
    let _id = ui.id().with(&id_salt);
    let hover_t =
        ui.ctx()
            .animate_bool_with_time(resp.id.with("hov"), resp.hovered(), theme::ANIM_FAST_S);
    let painter = ui.painter();

    let fill = if is_dragging || selected {
        t.accent_soft
    } else {
        t.surface_elevated
    };
    let stroke = if selected {
        t.selection_ring()
    } else if resp.hovered() {
        t.hairline_strong()
    } else {
        t.hairline()
    };
    painter.rect(
        card_rect,
        CornerRadius::same(RADIUS_CARD),
        fill,
        stroke,
        StrokeKind::Middle,
    );

    let img_rect = card_rect.shrink(SP_4);
    if let Some(tex) = texture {
        let tex_size = tex.size_vec2();
        let rot = rotation_deg.rem_euclid(360);
        let swapped = rot == 90 || rot == 270;
        let aspect = if tex_size.x > 0.0 && tex_size.y > 0.0 {
            if swapped {
                tex_size.y / tex_size.x
            } else {
                tex_size.x / tex_size.y
            }
        } else {
            0.75
        };
        let draw_rect = fit_rect_centered(img_rect, aspect);
        let mut mesh = egui::Mesh::with_texture(tex.id());
        let uvs = match rot {
            90 => [
                Pos2::new(0.0, 1.0),
                Pos2::new(0.0, 0.0),
                Pos2::new(1.0, 0.0),
                Pos2::new(1.0, 1.0),
            ],
            180 => [
                Pos2::new(1.0, 1.0),
                Pos2::new(0.0, 1.0),
                Pos2::new(0.0, 0.0),
                Pos2::new(1.0, 0.0),
            ],
            270 => [
                Pos2::new(1.0, 0.0),
                Pos2::new(1.0, 1.0),
                Pos2::new(0.0, 1.0),
                Pos2::new(0.0, 0.0),
            ],
            _ => [
                Pos2::new(0.0, 0.0),
                Pos2::new(1.0, 0.0),
                Pos2::new(1.0, 1.0),
                Pos2::new(0.0, 1.0),
            ],
        };
        let corners = [
            draw_rect.left_top(),
            draw_rect.right_top(),
            draw_rect.right_bottom(),
            draw_rect.left_bottom(),
        ];
        for i in 0..4 {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: corners[i],
                uv: uvs[i],
                color: Color32::WHITE,
            });
        }
        mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        painter.add(mesh);
    } else {
        painter.rect_filled(
            img_rect,
            CornerRadius::same(RADIUS_CONTROL - 2),
            t.surface_subtle,
        );
        let lw = img_rect.width() * 0.55;
        let x0 = img_rect.left() + SP_12;
        for (i, frac) in [0.7, 0.9, 0.6].iter().enumerate() {
            let y = img_rect.top() + SP_24 + (i as f32) * SP_12;
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(x0, y), Vec2::new(lw * frac, 5.0)),
                CornerRadius::same(2),
                t.border,
            );
        }
    }

    if selected {
        let chk = Rect::from_min_size(
            card_rect.right_top() + Vec2::new(-28.0, SP_8),
            Vec2::splat(20.0),
        );
        painter.rect_filled(chk, CornerRadius::same(5), t.accent);
        icons::paint_ui_icon(painter, chk.shrink(4.0), UiIcon::Check, t.accent_fg);
    }

    if rotation_deg.rem_euclid(360) != 0 {
        let badge = Rect::from_min_size(
            card_rect.left_top() + Vec2::splat(SP_8),
            Vec2::new(28.0, 16.0),
        );
        painter.rect_filled(
            badge,
            CornerRadius::same(4),
            t.surface.linear_multiply(0.92),
        );
        painter.rect_stroke(
            badge,
            CornerRadius::same(4),
            t.hairline(),
            StrokeKind::Middle,
        );
        painter.text(
            badge.center(),
            Align2::CENTER_CENTER,
            format!("{}°", rotation_deg.rem_euclid(360)),
            FontId::new(10.0, FontFamily::Proportional),
            t.text_secondary,
        );
    }

    let mut rotate_left = false;
    let mut rotate_right = false;
    let mut delete = false;
    if ui.rect_contains_pointer(rect) || hover_t > 0.25 {
        let bar_rect = Rect::from_center_size(
            Pos2::new(card_rect.center().x, card_rect.bottom() - SP_16 - 4.0),
            Vec2::new(86.0, 28.0),
        );
        painter.rect(
            bar_rect,
            CornerRadius::same(RADIUS_CONTROL),
            t.surface_elevated,
            t.hairline(),
            StrokeKind::Middle,
        );
        let btn_rects = [
            Rect::from_min_size(bar_rect.min + Vec2::new(3.0, 3.0), Vec2::new(24.0, 22.0)),
            Rect::from_min_size(bar_rect.min + Vec2::new(31.0, 3.0), Vec2::new(24.0, 22.0)),
            Rect::from_min_size(bar_rect.min + Vec2::new(59.0, 3.0), Vec2::new(24.0, 22.0)),
        ];
        let r_l = ui
            .interact(btn_rects[0], resp.id.with("rl"), Sense::click())
            .on_hover_text("Rotate left");
        let r_r = ui
            .interact(btn_rects[1], resp.id.with("rr"), Sense::click())
            .on_hover_text("Rotate right");
        let r_d = ui
            .interact(btn_rects[2], resp.id.with("del"), Sense::click())
            .on_hover_text("Delete page");
        for (br, r, is_del) in [
            (btn_rects[0], &r_l, false),
            (btn_rects[1], &r_r, false),
            (btn_rects[2], &r_d, true),
        ] {
            if r.hovered() {
                painter.rect_filled(
                    br,
                    CornerRadius::same(4),
                    if is_del { t.error_bg } else { t.surface_hover },
                );
            }
        }
        icons::paint_ui_icon(
            painter,
            btn_rects[0].shrink(4.0),
            UiIcon::RotateLeft,
            if r_l.hovered() {
                t.text_primary
            } else {
                t.text_secondary
            },
        );
        icons::paint_ui_icon(
            painter,
            btn_rects[1].shrink(4.0),
            UiIcon::RotateRight,
            if r_r.hovered() {
                t.text_primary
            } else {
                t.text_secondary
            },
        );
        icons::paint_ui_icon(
            painter,
            btn_rects[2].shrink(4.0),
            UiIcon::Trash,
            if r_d.hovered() {
                t.error
            } else {
                t.text_secondary
            },
        );
        if r_l.clicked() {
            rotate_left = true;
        }
        if r_r.clicked() {
            rotate_right = true;
        }
        if r_d.clicked() {
            delete = true;
        }
    }

    // Selected page number pill matching reference
    let pill_rect = Rect::from_center_size(
        Pos2::new(card_rect.center().x, card_rect.bottom() + SP_12),
        Vec2::new(28.0, 18.0),
    );
    if selected {
        painter.rect_filled(pill_rect, CornerRadius::same(5), t.accent);
    } else {
        painter.rect_filled(pill_rect, CornerRadius::same(5), t.surface_subtle);
    }
    painter.text(
        pill_rect.center(),
        Align2::CENTER_CENTER,
        format!("{}", page_num),
        theme::font_micro(),
        if selected {
            t.accent_fg
        } else {
            t.text_secondary
        },
    );

    let clicked = resp.clicked() && !rotate_left && !rotate_right && !delete;
    ThumbnailTileOutput {
        resp,
        clicked,
        rotate_left,
        rotate_right,
        delete,
    }
}

// =============================================================================
// Legacy mini icon helpers retained for any remaining call sites
// =============================================================================

pub fn draw_mini_doc(painter: &Painter, r: Rect, color: Color32) {
    icons::paint_ui_icon(painter, r, UiIcon::File, color);
}

pub fn draw_mini_rotate(painter: &Painter, c: Pos2, clockwise: bool, color: Color32) {
    let r = Rect::from_center_size(c, Vec2::splat(ICON_SM));
    icons::paint_ui_icon(
        painter,
        r,
        if clockwise {
            UiIcon::RotateRight
        } else {
            UiIcon::RotateLeft
        },
        color,
    );
}

pub fn draw_mini_trash(painter: &Painter, c: Pos2, color: Color32) {
    let r = Rect::from_center_size(c, Vec2::splat(ICON_SM));
    icons::paint_ui_icon(painter, r, UiIcon::Trash, color);
}

pub fn draw_mini_gear(painter: &Painter, r: Rect, color: Color32) {
    icons::paint_ui_icon(painter, r, UiIcon::Settings, color);
}
