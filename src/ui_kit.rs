#![allow(dead_code)]
use crate::icons::{self, IconKind, UiIcon};
use crate::theme::{
    self, CONTROL_H, ICON_MD, ICON_SM, INPUT_PAD_X, RADIUS_CARD, RADIUS_CONTROL, SP_12, SP_16,
    SP_20, SP_24, SP_32, SP_4, SP_8,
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
        let mid = (lo + hi).div_ceil(2);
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

fn button_info(response: &Response, label: &str, enabled: bool) {
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            enabled && response.enabled(),
            label,
        )
    });
}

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
    button_info(&resp, label, enabled);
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
    button_info(&resp, label, enabled);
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
    button_info(&resp, label, enabled);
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
        t.text_muted.linear_multiply(0.55)
    } else if danger && resp.hovered() {
        t.error
    } else if active {
        t.accent
    } else if resp.hovered() || resp.has_focus() {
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
    let icon_size = 18.0_f32.min((size - 8.0).max(12.0));
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(icon_size));
    paint(painter, icon_rect, fg);
    let resp = if !tooltip.is_empty() {
        button_info(&resp, tooltip, enabled);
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
    button_info(&resp, label, enabled);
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
        if enabled && resp.has_focus() {
            t.focus_ring()
        } else {
            Stroke::new(1.0_f32, if enabled { t.error_border } else { t.border })
        },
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

pub fn toggle_switch(ui: &mut Ui, label: &str, value: &mut bool, enabled: bool) -> Response {
    let t = theme::tokens(ui.ctx());
    let size = Vec2::new(38.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(
        size,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if enabled && resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    resp.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::Checkbox,
            enabled && resp.enabled(),
            *value,
            label,
        )
    });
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
                    resp.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::RadioButton,
                            resp.enabled(),
                            is_sel,
                            *label,
                        )
                    });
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

/// Scope rail colors to sliders so text selection and button fills are unaffected.
pub fn slider(ui: &mut Ui, slider: egui::Slider<'_>) -> Response {
    let t = theme::tokens(ui.ctx());
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = 24.0;
        ui.spacing_mut().button_padding.y = 3.0;
        ui.spacing_mut().slider_rail_height = 5.0;
        ui.spacing_mut().slider_width = (ui.available_width() - 174.0).clamp(96.0, 190.0);
        let v = ui.visuals_mut();
        v.slider_trailing_fill = true;
        v.selection.bg_fill = t.accent;
        v.widgets.inactive.bg_fill = lerp_color(t.surface, t.text_secondary, 0.38);
        v.widgets.inactive.fg_stroke = Stroke::new(2.0_f32, t.accent);
        ui.add(slider)
    })
    .inner
}

/// Align both the hint and the editable galley to the field's vertical midpoint.
pub fn single_line(value: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(value).vertical_align(Align::Center)
}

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
            ui.add_sized(
                [ui.available_width(), CONTROL_H],
                single_line(value)
                    .margin(Margin::ZERO)
                    .frame(false)
                    .hint_text(hint)
                    .text_color(t.text_primary)
                    .font(theme::font_body()),
            )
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
                let edit_w = (ui.available_width() - 28.0 - ui.spacing().item_spacing.x).max(60.0);
                let resp = ui.add_sized(
                    [edit_w, CONTROL_H],
                    single_line(value)
                        .password(!*reveal)
                        .margin(Margin::ZERO)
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
                    && *selected != idx
                {
                    *selected = idx;
                    changed = true;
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

pub struct ToolRow<'a> {
    pub icon: IconKind,
    pub title: &'a str,
    pub description: &'a str,
    pub is_fav: bool,
    pub color: Color32,
}

pub fn tool_row(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    width: f32,
    options: ToolRow<'_>,
) -> (bool, bool) {
    tool_entry(ui, id_salt, width, false, options)
}

pub fn tool_entry(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    width: f32,
    tile: bool,
    options: ToolRow<'_>,
) -> (bool, bool) {
    let ToolRow {
        icon,
        title,
        description,
        is_fav,
        color,
    } = options;
    let t = theme::tokens(ui.ctx());
    let detailed = width >= 340.0;
    let (r, _) = ui.allocate_exact_size(
        Vec2::new(
            width,
            if tile {
                156.0
            } else if detailed {
                56.0
            } else {
                42.0
            },
        ),
        Sense::hover(),
    );
    let id = ui.id().with(id_salt);
    let star_center = if tile {
        r.right_top() + Vec2::new(-29.0, 30.0)
    } else {
        r.right_center() - Vec2::new(17.0, 0.0)
    };
    let star = Rect::from_center_size(star_center, Vec2::splat(32.0));
    let open = ui.interact(
        if tile {
            r
        } else {
            Rect::from_min_max(r.min, r.max - Vec2::new(34.0, 0.0))
        },
        id,
        Sense::click(),
    );
    let pin = ui.interact(star, id.with("favorite"), Sense::click());
    open.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, open.enabled(), title));
    pin.widget_info(|| {
        let label = if is_fav {
            format!("Remove {title} from Favorites")
        } else {
            format!("Add {title} to Favorites")
        };
        egui::WidgetInfo::labeled(egui::WidgetType::Button, pin.enabled(), label)
    });
    let hot = open.hovered() || pin.hovered() || open.has_focus() || pin.has_focus();
    let k = ui
        .ctx()
        .animate_bool_with_time(id.with("hover"), hot, theme::ANIM_FAST_S);
    let p = ui.painter();
    p.rect_filled(
        r,
        8,
        lerp_color(t.surface, color, k * if t.dark { 0.14 } else { 0.075 }),
    );
    if open.has_focus() || pin.has_focus() {
        p.rect_stroke(
            if pin.has_focus() { star } else { r },
            8,
            t.focus_ring(),
            StrokeKind::Inside,
        );
    }
    let truncated = if tile {
        p.rect_stroke(
            r,
            8,
            Stroke::new(1.0_f32, lerp_color(t.border_soft, color, k * 0.65)),
            StrokeKind::Inside,
        );
        let center = r.min + Vec2::splat(40.0);
        p.rect_filled(
            Rect::from_center_size(center, Vec2::splat(42.0)),
            11,
            lerp_color(t.surface, color, if t.dark { 0.2 } else { 0.1 }),
        );
        icons::paint_library(p, center, icons::LibraryIcon::Tool(icon), 24.0, color);
        let max = width - 40.0;
        let shown = ellipsize_px(ui, title, &theme::font_section_lg(), max);
        p.text(
            r.min + Vec2::new(20.0, 72.0),
            Align2::LEFT_TOP,
            &shown,
            theme::font_section_lg(),
            t.text_primary,
        );
        let desc = p.layout(
            description.to_owned(),
            FontId::proportional(14.0),
            lerp_color(t.text_secondary, t.text_primary, 0.22),
            max,
        );
        p.galley(r.min + Vec2::new(20.0, 100.0), desc, t.text_secondary);
        shown != title
    } else {
        icons::paint_library(
            p,
            r.left_center() + Vec2::new(22.0, 0.0),
            icons::LibraryIcon::Tool(icon),
            18.0,
            color,
        );
        let text = r.left_center() + Vec2::new(43.0, 0.0);
        let max = star.left() - text.x - 4.0;
        let shown = ellipsize_px(ui, title, &theme::font_body(), max);
        let truncated = shown != title;
        p.text(
            text - Vec2::new(0.0, if detailed { 10.0 } else { 0.0 }),
            Align2::LEFT_CENTER,
            shown,
            theme::font_body(),
            t.text_primary,
        );
        if detailed {
            p.text(
                text + Vec2::new(0.0, 10.0),
                Align2::LEFT_CENTER,
                ellipsize_px(ui, description, &theme::font_caption(), max),
                theme::font_caption(),
                t.text_secondary,
            );
        }
        truncated
    };
    if is_fav {
        icons::paint_star(p, star.shrink(7.0), true, t.accent);
    } else if tile || hot {
        icons::paint_library(
            p,
            star.center(),
            icons::LibraryIcon::Star,
            16.0,
            t.text_secondary,
        );
    }
    let open = if truncated {
        open.on_hover_text(title)
    } else {
        open
    };
    let pin = pin.on_hover_text(if is_fav {
        "Remove from Favorites"
    } else {
        "Add to Favorites"
    });
    (
        open.on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked(),
        pin.on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked(),
    )
}

pub fn quick_action_tile(
    ui: &mut Ui,
    width: f32,
    icon: IconKind,
    title: &str,
    subtitle: &str,
) -> bool {
    let t = theme::tokens(ui.ctx());
    let (r, resp) = ui.allocate_exact_size(Vec2::new(width, 118.0), Sense::click());
    button_info(&resp, title, true);
    let p = ui.painter();
    let base = match icon {
        IconKind::Organize => Color32::from_rgb(100, 77, 220),
        IconKind::Merge => Color32::from_rgb(14, 137, 115),
        IconKind::Compress => Color32::from_rgb(212, 97, 37),
        _ => Color32::from_rgb(43, 110, 213),
    };
    let ink = if t.dark {
        lerp_color(base, Color32::WHITE, 0.4)
    } else {
        base
    };
    let hot = resp.hovered() || resp.has_focus();
    let k = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("lift"), hot, theme::ANIM_FAST_S);
    p.rect(
        r,
        RADIUS_CARD,
        lerp_color(t.surface, ink, k * 0.05),
        Stroke::new(1.0_f32, lerp_color(t.border, ink, k)),
        StrokeKind::Inside,
    );
    let origin = r.min + Vec2::splat(16.0);
    let tile = Rect::from_min_size(origin, Vec2::splat(36.0));
    p.rect_filled(tile, 10, lerp_color(t.surface, ink, 0.10));
    icons::paint_library(p, tile.center(), icons::LibraryIcon::Tool(icon), 22.0, ink);
    let arrow = r.right_top() + Vec2::new(-23.0 + k * 2.0, 23.0 - k * 2.0);
    let stroke = Stroke::new(
        1.4_f32,
        if t.dark {
            ink.linear_multiply(k)
        } else {
            lerp_color(t.border_strong, ink, k)
        },
    );
    p.line_segment(
        [arrow + Vec2::new(-5.0, 5.0), arrow + Vec2::new(5.0, -5.0)],
        stroke,
    );
    p.line(
        vec![
            arrow + Vec2::splat(-5.0),
            arrow + Vec2::new(5.0, -5.0),
            arrow + Vec2::splat(5.0),
        ],
        stroke,
    );
    for (dy, label, size, color) in [
        (55.0, title, 15.0, t.text_primary),
        (77.0, subtitle, 12.5, t.text_secondary),
    ] {
        let font = FontId::proportional(size);
        p.text(
            origin + Vec2::new(0.0, dy),
            Align2::LEFT_CENTER,
            ellipsize_px(ui, label, &font, width - 32.0),
            font,
            color,
        );
    }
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

/// The whole banner is a file picker and reflects native drag feedback.
pub fn drop_zone_hero(ui: &mut Ui, width: f32) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(width, 184.0), Sense::click());
    button_info(&resp, "Open PDF", true);
    let dragging = ui.input(|i| !i.raw.hovered_files.is_empty());
    let hot = dragging || resp.hovered() || resp.has_focus();
    let p = ui.painter();
    let t = theme::tokens(ui.ctx());
    let (ink, hover, white) = if t.dark {
        (
            Color32::from_rgb(70, 58, 193),
            Color32::from_rgb(75, 64, 204),
            Color32::WHITE,
        )
    } else {
        (
            Color32::from_rgb(66, 65, 160),
            Color32::from_rgb(72, 70, 173),
            t.surface_elevated,
        )
    };
    p.rect_filled(r, 16, if hot { hover } else { ink });
    let x = r.left() + 32.0;
    let at = |y| Pos2::new(x, r.top() + y);
    p.text(
        at(43.0),
        Align2::LEFT_CENTER,
        if dragging {
            "Drop to open"
        } else {
            "Your PDF workspace"
        },
        FontId::proportional(28.0),
        white,
    );
    p.text(
        at(78.0),
        Align2::LEFT_CENTER,
        "Drag a PDF here or open one from your device.",
        FontId::proportional(14.0),
        Color32::from_rgb(225, 224, 255),
    );
    let btn = Rect::from_min_size(at(111.0), Vec2::new(134.0, 41.0));
    p.rect_filled(btn, 9, white);
    icons::paint_ui_icon(
        p,
        Rect::from_center_size(btn.left_center() + Vec2::new(24.0, 0.0), Vec2::splat(19.0)),
        UiIcon::Upload,
        ink,
    );
    p.text(
        btn.center() + Vec2::new(10.0, 0.0),
        Align2::CENTER_CENTER,
        "Open PDF",
        FontId::proportional(14.0),
        ink,
    );
    if width > 550.0 && ui.is_rect_visible(r) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(25));
        let phase = (ui.input(|i| i.time).rem_euclid(8.0) as f32) * std::f32::consts::TAU / 8.0;
        paint_workspace_stack(p, r, white, phase);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// All motion shares one periodic clock, so the stack never jumps at the seam.
fn paint_workspace_stack(p: &Painter, r: Rect, paper: Color32, phase: f32) {
    let width = r.width();
    let center = r.right_center() - Vec2::new((width * 0.19).clamp(112.0, 235.0), 0.0);
    let art = p.with_clip_rect(r.shrink2(Vec2::new(16.0, 0.0)));
    let reach = center.x - r.left() - 366.0;
    for (i, radius) in [84.0, 119.0, 160.0, 208.0, 265.0, 332.0]
        .into_iter()
        .enumerate()
    {
        if radius + 6.0 < reach {
            let wave = (phase * 2.0 - i as f32 * 0.9).sin();
            art.circle_stroke(
                center,
                radius + 5.0 * wave,
                Stroke::new(
                    1.0_f32,
                    Color32::from_white_alpha((32.0 + wave * 12.0) as u8),
                ),
            );
        }
    }
    let c = center + Vec2::new(3.0 * phase.sin(), -5.0 * (2.0 * phase).sin());
    // A tilted orbit passes behind the paper and in front of its lower edge.
    let span = (r.right() - center.x - 24.0).min(165.0);
    let orbit = |a: f32| {
        c + egui::emath::Rot2::from_angle(-0.14) * Vec2::new(span * a.cos(), 49.0 * a.sin())
    };
    let draw_orbit = |front: bool| {
        let start = if front { 0.0 } else { std::f32::consts::PI };
        art.line(
            (0..=72)
                .map(|i| orbit(start + i as f32 * std::f32::consts::PI / 72.0))
                .collect(),
            Stroke::new(
                1.0_f32,
                Color32::from_white_alpha(if front { 85 } else { 45 }),
            ),
        );
        for offset in [0.0, std::f32::consts::PI] {
            let head = phase + offset;
            for i in (0..28).rev() {
                let a = head - i as f32 * 0.018;
                if (a.sin() >= 0.0) != front {
                    continue;
                }
                let k = 1.0 - i as f32 / 28.0;
                let pos = orbit(a);
                let tint = if offset == 0.0 {
                    Color32::from_rgb(143, 237, 255)
                } else {
                    Color32::from_rgb(255, 206, 165)
                };
                art.line_segment(
                    [pos, orbit(a - 0.019)],
                    Stroke::new(2.6 * k, tint.linear_multiply(k * k)),
                );
                if i == 0 {
                    for (size, opacity) in [(10.0, 0.10), (6.0, 0.22), (3.6, 1.0)] {
                        art.circle_filled(pos, size, tint.linear_multiply(opacity));
                    }
                    art.circle_filled(pos, 2.0, Color32::WHITE);
                }
            }
        }
    };
    draw_orbit(false);
    let fan = 0.5 + 0.5 * (phase - 0.6).cos();
    for (side, color) in [
        (-1.0_f32, Color32::from_rgb(137, 129, 244)),
        (1.0, Color32::from_rgb(181, 183, 255)),
        (0.0, paper),
    ] {
        let angle = if side == 0.0 {
            0.055 + 0.06 * phase.sin()
        } else {
            side * (0.18 + 0.23 * fan)
        };
        let rot = egui::emath::Rot2::from_angle(angle);
        let lift = if side == 0.0 {
            -4.0
        } else {
            5.0 + 3.0 * (2.0 * phase + side).sin()
        };
        let point = |x, y| c + Vec2::new(side * (23.0 + 15.0 * fan), lift) + rot * Vec2::new(x, y);
        let fold = 21.0 + 3.0 * (2.0 * phase).cos();
        let sheet = [
            point(-42.0, -55.0),
            point(42.0 - fold, -55.0),
            point(42.0, -55.0 + fold),
            point(42.0, 55.0),
            point(-42.0, 55.0),
        ];
        for depth in [6.0, 3.0] {
            art.add(egui::Shape::convex_polygon(
                sheet.iter().map(|pt| *pt + Vec2::new(0.0, depth)).collect(),
                Color32::from_black_alpha(15),
                Stroke::NONE,
            ));
        }
        art.add(egui::Shape::convex_polygon(
            sheet.to_vec(),
            color,
            Stroke::NONE,
        ));
        if side == 0.0 {
            art.add(egui::Shape::convex_polygon(
                vec![sheet[1], sheet[2], point(42.0 - fold, -55.0 + fold)],
                Color32::from_rgb(210, 211, 255),
                Stroke::NONE,
            ));
            for (y, end) in [(6.0, 25.0), (18.0, 25.0), (30.0, 9.0)] {
                let pulse = (phase * 2.0 - y * 0.09).cos();
                art.line_segment(
                    [point(-25.0, y), point(end + 4.0 * pulse, y)],
                    Stroke::new(4.0_f32, Color32::from_rgb(192, 197, 244)),
                );
            }
            let tag = Rect::from_center_size(point(-21.0, -17.0), Vec2::new(60.0, 28.0));
            art.rect_filled(
                tag.translate(Vec2::new(0.0, 3.0)),
                6,
                Color32::from_black_alpha(20),
            );
            art.rect_filled(tag, 6, Color32::from_rgb(230, 68, 91));
            art.text(
                tag.center(),
                Align2::CENTER_CENTER,
                "PDF",
                FontId::proportional(16.0),
                paper,
            );
        }
    }
    draw_orbit(true);
    if span > 120.0 {
        for (x, y, offset) in [
            (-0.78, -46.0, 0.0),
            (0.68, -60.0, 2.0),
            (0.74, 48.0, 4.0),
            (-0.90, 32.0, 1.0),
        ] {
            let k = (0.5 + 0.5 * (phase * 2.0 + offset).sin()).powi(3);
            let pos = center + Vec2::new(span * x, y + 4.0 * (phase + offset).cos());
            let size = 2.0 + 5.0 * k;
            for axis in [Vec2::X, Vec2::Y] {
                art.line_segment(
                    [pos - axis * size, pos + axis * size],
                    Stroke::new(1.5_f32, Color32::from_white_alpha((65.0 + 185.0 * k) as u8)),
                );
            }
        }
    }
}

pub fn drop_zone(ui: &mut Ui, width: f32, height: f32, title: &str, subtitle: &str) -> bool {
    let t = theme::tokens(ui.ctx());
    let compact = height < 220.0;
    let width = width.min(ui.available_width());
    let p = ui.painter().clone();
    let wrap =
        |text: &str, font, color| p.layout(text.to_owned(), font, color, (width - 40.0).max(1.0));
    let heading = wrap(
        title,
        FontId::proportional(if compact { 15.0 } else { 19.0 }),
        t.text_primary,
    );
    let detail = wrap(subtitle, theme::font_caption(), t.text_secondary);
    let side = if compact { 36.0 } else { 52.0 };
    let content =
        side + 18.0 + heading.size().y + detail.size().y + if compact { 0.0 } else { 56.0 };
    let (r, resp) =
        ui.allocate_exact_size(Vec2::new(width, height.max(content + 32.0)), Sense::click());
    button_info(&resp, title, true);
    let hot = resp.hovered() || resp.has_focus() || ui.input(|i| !i.raw.hovered_files.is_empty());
    p.rect(
        r,
        RADIUS_CARD,
        if hot { t.card_hover_bg } else { t.surface },
        Stroke::new(1.0_f32, if hot { t.accent } else { t.border }),
        StrokeKind::Inside,
    );
    let center = |dy| r.center() + Vec2::new(0.0, dy - content * 0.5);
    let tile = Rect::from_center_size(center(side * 0.5), Vec2::splat(side));
    p.rect_filled(tile, 12, t.accent_soft);
    icons::paint_ui_icon(&p, tile.shrink(side * 0.22), UiIcon::FileUp, t.accent);
    let mut y = side + 12.0;
    for galley in [heading, detail] {
        let size = galley.size();
        p.galley(
            center(y) - Vec2::new(size.x * 0.5, 0.0),
            galley,
            t.text_primary,
        );
        y += size.y + 6.0;
    }
    if !compact {
        let btn = Rect::from_center_size(center(content - 18.0), Vec2::new(132.0, 36.0));
        p.rect_filled(
            btn,
            RADIUS_CONTROL,
            if hot { t.accent_hover } else { t.accent },
        );
        icons::paint_ui_icon(
            &p,
            Rect::from_center_size(btn.left_center() + Vec2::new(23.0, 0.0), Vec2::splat(17.0)),
            UiIcon::Folder,
            t.accent_fg,
        );
        p.text(
            btn.center() + Vec2::new(10.0, 0.0),
            Align2::CENTER_CENTER,
            "Browse files",
            theme::font_body(),
            t.accent_fg,
        );
    }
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
    section_header(ui, icons::LibraryIcon::Tool(icon), title, description);
}

pub fn section_header(ui: &mut Ui, icon: icons::LibraryIcon, title: &str, description: &str) {
    let t = theme::tokens(ui.ctx());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SP_12;
        let (br, _) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::hover());
        ui.painter().rect_filled(br, RADIUS_CARD, t.accent_soft);
        icons::paint_library(ui.painter(), br.center(), icon, 26.0, t.accent);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = SP_4;
            ui.label(theme::type_page_title(title, t));
            if !description.is_empty() {
                ui.label(theme::type_body_secondary(description, t));
            }
        });
    });
}

pub fn pdf_badge(painter: &Painter, center: Pos2) {
    let pt = |x, y| center + Vec2::new(x, y);
    let paper = Color32::from_rgb(246, 247, 255);
    painter.add(egui::Shape::convex_polygon(
        vec![
            pt(-9.0, -13.0),
            pt(3.0, -13.0),
            pt(10.0, -6.0),
            pt(10.0, 13.0),
            pt(-9.0, 13.0),
        ],
        paper,
        Stroke::new(0.8_f32, Color32::from_rgb(178, 185, 207)),
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![pt(3.0, -13.0), pt(3.0, -6.0), pt(10.0, -6.0)],
        Color32::from_rgb(165, 175, 203),
        Stroke::NONE,
    ));
    let tab = Rect::from_center_size(pt(-1.5, 4.0), Vec2::new(25.0, 13.0));
    painter.rect_filled(tab, 3, Color32::from_rgb(206, 44, 65));
    painter.text(
        tab.center(),
        Align2::CENTER_CENTER,
        "PDF",
        FontId::proportional(9.5),
        Color32::WHITE,
    );
}

pub fn file_header(ui: &mut Ui, name: &str, meta_line: &str) -> (bool, bool) {
    let t = theme::tokens(ui.ctx());
    let mut result = (false, false);
    card(ui, 12, |ui| {
        ui.horizontal(|ui| {
            let (tile, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
            pdf_badge(ui.painter(), tile.center());
            let w = (ui.available_width() - 88.0).max(20.0);
            ui.vertical(|ui| {
                ui.set_width(w);
                ui.spacing_mut().item_spacing.y = 2.0;
                for (text, font, color) in [
                    (name, theme::font_body(), t.text_primary),
                    (meta_line, theme::font_caption(), t.text_secondary),
                ] {
                    if !text.is_empty() {
                        let shown = ellipsize_px(ui, text, &font, w);
                        ui.label(RichText::new(shown).font(font).color(color))
                            .on_hover_text(text);
                    }
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                result.1 = icon_button(ui, 32.0, false, true, true, "Clear document", |p, r, c| {
                    icons::paint_ui_icon(p, r, UiIcon::X, c)
                })
                .clicked();
                result.0 = icon_button(
                    ui,
                    32.0,
                    false,
                    true,
                    false,
                    "Choose another PDF",
                    |p, r, c| icons::paint_ui_icon(p, r, UiIcon::Folder, c),
                )
                .clicked();
            });
        });
    });
    result
}

pub struct FileRowOutput {
    pub rect: Rect,
    pub clicked: bool,
    pub move_up: bool,
    pub move_down: bool,
    pub remove: bool,
}

pub struct FileRow<'a> {
    pub name: &'a str,
    pub full_path: &'a str,
    pub meta: &'a str,
    pub badge: Option<(&'a str, ToastKind)>,
    pub reorderable: bool,
}

pub fn page_count_label(count: usize) -> String {
    format!("{count} {}", if count == 1 { "page" } else { "pages" })
}

pub fn file_row(ui: &mut Ui, index: usize, total: usize, options: FileRow<'_>) -> FileRowOutput {
    file_row_inner(ui, index, total, options, None, false).0
}

pub fn recent_file_row(
    ui: &mut Ui,
    index: usize,
    total: usize,
    options: FileRow<'_>,
) -> FileRowOutput {
    file_row_inner(ui, index, total, options, None, true).0
}

pub fn merge_file_row(
    ui: &mut Ui,
    index: usize,
    total: usize,
    options: FileRow<'_>,
    range: &mut String,
) -> (FileRowOutput, Response) {
    file_row_inner(ui, index, total, options, Some(range), false)
}

fn file_row_inner(
    ui: &mut Ui,
    index: usize,
    total: usize,
    options: FileRow<'_>,
    range: Option<&mut String>,
    recent: bool,
) -> (FileRowOutput, Response) {
    let FileRow {
        name,
        full_path,
        meta,
        badge,
        reorderable,
    } = options;
    let t = theme::tokens(ui.ctx());
    let avail_w = ui.available_width().max(260.0);
    let merge = range.is_some();
    let inline = merge && avail_w >= 580.0;
    let row_h = if inline {
        64.0
    } else if merge {
        104.0
    } else {
        46.0
    };
    let (rect, row_response) = ui.allocate_exact_size(Vec2::new(avail_w, row_h), Sense::hover());
    let mut out = FileRowOutput {
        rect,
        clicked: false,
        move_up: false,
        move_down: false,
        remove: false,
    };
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
    let mid_y = if merge {
        rect.top() + 32.0
    } else {
        rect.center().y
    };
    let x_idx = rect.left() + SP_12;
    let x_icon = rect.left() + 34.0;
    let x_name = x_icon + 32.0;
    let act_w = if reorderable { 108.0 } else { 36.0 };
    let badge_w = if badge.is_some() { 84.0 } else { 0.0 };
    let meta_w = if !merge && !meta.is_empty() && avail_w > 480.0 + badge_w {
        150.0
    } else {
        0.0
    };

    let x_act = rect.right() - SP_8 - act_w;
    let x_badge = x_act
        - if inline { 216.0 } else { 0.0 }
        - if badge.is_some() {
            SP_12 + badge_w
        } else {
            0.0
        };
    let x_meta = x_badge - if meta_w > 0.0 { SP_12 + meta_w } else { 0.0 };
    let max_name_w = (x_meta - x_name - SP_12).max(0.0);

    let painter = ui.painter();
    painter.text(
        Pos2::new(x_idx, mid_y),
        Align2::LEFT_CENTER,
        format!("{}", index + 1),
        theme::font_caption(),
        t.text_muted,
    );
    let icon_box = Rect::from_center_size(Pos2::new(x_icon + 10.0, mid_y), Vec2::splat(28.0));
    if recent || merge {
        pdf_badge(painter, icon_box.center());
    } else {
        painter.rect(
            icon_box,
            CornerRadius::same(RADIUS_CONTROL),
            lerp_color(t.surface_subtle, t.accent_soft, k),
            Stroke::new(1.0_f32, lerp_color(t.border_soft, t.accent_border, k)),
            StrokeKind::Middle,
        );
        icons::paint_ui_icon(painter, icon_box.shrink(5.0), UiIcon::Image, t.accent);
    }
    let shown = ellipsize_px(ui, name, &theme::font_body(), max_name_w);
    let name_rect = Rect::from_min_max(
        Pos2::new(x_name, rect.top() + 4.0),
        Pos2::new(x_name + max_name_w, mid_y + 19.0),
    );
    let name_resp = ui
        .interact(
            name_rect,
            ui.id().with(("frow_name", index, name)),
            Sense::click(),
        )
        .on_hover_text(full_path);
    button_info(&name_resp, name, true);
    if name_resp.has_focus() {
        painter.rect_stroke(
            name_rect,
            RADIUS_CONTROL,
            t.focus_ring(),
            StrokeKind::Inside,
        );
    }
    painter.text(
        Pos2::new(x_name, mid_y - if merge { 10.0 } else { 0.0 }),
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

    if merge {
        painter.text(
            Pos2::new(x_name, mid_y + 11.0),
            Align2::LEFT_CENTER,
            ellipsize_px(ui, meta, &theme::font_caption(), max_name_w),
            theme::font_caption(),
            t.text_secondary,
        );
    } else if meta_w > 0.0 && !meta.is_empty() {
        let shown_meta = ellipsize_px(ui, meta, &theme::font_caption(), meta_w);
        painter.text(
            Pos2::new(x_meta, mid_y),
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
            Pos2::new(x_badge, mid_y - 11.0),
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
        Pos2::new(rect.right() - SP_20 - 4.0, mid_y),
        Vec2::splat(28.0),
    );
    let rem_resp = ui
        .interact(
            rem_r,
            ui.id().with(("frow_rem", index, name)),
            Sense::click(),
        )
        .on_hover_text(if recent {
            "Remove from recent files"
        } else {
            "Remove"
        });
    rem_resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            rem_resp.enabled(),
            format!("Remove {name}"),
        )
    });
    if rem_resp.hovered() {
        painter.rect_filled(rem_r, CornerRadius::same(RADIUS_CONTROL), t.error_bg);
    }
    if rem_resp.has_focus() {
        painter.rect_stroke(rem_r, RADIUS_CONTROL, t.focus_ring(), StrokeKind::Inside);
    }
    if recent {
        let pt = |x, y| rem_r.center() + Vec2::new(x, y);
        let stroke = Stroke::new(1.65_f32, t.error);
        painter.line_segment([pt(-8.0, -5.0), pt(8.0, -5.0)], stroke);
        painter.line(
            vec![pt(-3.0, -5.0), pt(-2.0, -8.0), pt(2.0, -8.0), pt(3.0, -5.0)],
            stroke,
        );
        painter.line(
            vec![
                pt(-6.0, -5.0),
                pt(-5.0, 7.0),
                pt(-4.0, 8.0),
                pt(4.0, 8.0),
                pt(5.0, 7.0),
                pt(6.0, -5.0),
            ],
            stroke,
        );
        for x in [-2.0, 2.0] {
            painter.line_segment([pt(x, -1.5), pt(x, 4.5)], stroke);
        }
    } else {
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
    }
    if rem_resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        out.remove = true;
    }

    if reorderable {
        let dn_r = Rect::from_center_size(Pos2::new(rem_r.left() - 22.0, mid_y), Vec2::splat(30.0));
        let up_r = Rect::from_center_size(Pos2::new(dn_r.left() - 19.0, mid_y), Vec2::splat(30.0));
        let can_dn = index + 1 < total;
        let can_up = index > 0;
        let move_control = |rect, direction: &str, id, enabled| {
            let sense = if enabled {
                Sense::click()
            } else {
                Sense::hover()
            };
            let response = ui.interact(rect, id, sense);
            response.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    enabled && response.enabled(),
                    format!("Move {name} {direction}"),
                )
            });
            response.on_hover_text(format!("Move {direction}"))
        };
        let up_resp = move_control(up_r, "up", ui.id().with(("frow_up", index, name)), can_up);
        let dn_resp = move_control(dn_r, "down", ui.id().with(("frow_dn", index, name)), can_dn);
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
            if up_resp.has_focus() {
                t.focus_ring()
            } else {
                t.hairline_soft()
            },
            StrokeKind::Middle,
        );
        painter.rect(
            dn_r,
            CornerRadius::same(8),
            dn_bg,
            if dn_resp.has_focus() {
                t.focus_ring()
            } else {
                t.hairline_soft()
            },
            StrokeKind::Middle,
        );
        icons::paint_ui_icon(
            painter,
            dn_r.shrink(7.0),
            UiIcon::ArrowDown,
            if can_dn {
                t.text_secondary
            } else {
                t.text_muted.linear_multiply(0.42)
            },
        );
        icons::paint_ui_icon(
            painter,
            up_r.shrink(7.0),
            UiIcon::ArrowUp,
            if can_up {
                t.text_secondary
            } else {
                t.text_muted.linear_multiply(0.42)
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
    if let Some(range) = range {
        let x = if inline { x_act - 216.0 } else { x_name };
        let y = if inline { mid_y } else { rect.bottom() - 24.0 };
        let end = if inline {
            x_act - SP_12
        } else {
            rect.right() - SP_16
        };
        painter.text(
            Pos2::new(x, y),
            Align2::LEFT_CENTER,
            "Pages",
            theme::font_body(),
            t.text_secondary,
        );
        let field = Rect::from_min_max(Pos2::new(x + 48.0, y - 16.0), Pos2::new(end, y + 16.0));
        let mut editor = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(field)
                .layout(Layout::left_to_right(Align::Center)),
        );
        let edit = editor.add(
            single_line(range)
                .id_salt(("merge_range", index, full_path))
                .hint_text("All pages")
                .font(theme::font_body())
                .margin(egui::Margin::symmetric(10, 6))
                .desired_width((field.width() - 20.0).max(24.0)),
        );
        edit.on_hover_text("Leave blank for all pages, or enter a range such as 1-3, 5");
    }
    // The editor and action controls must never overlap the drag target.
    let file_area = Rect::from_min_max(rect.min, Pos2::new(x_badge, mid_y + 32.0));
    let drag = if merge {
        ui.interact(
            file_area.intersect(rect),
            ui.id().with(("merge_drag", index)),
            Sense::drag(),
        )
        .on_hover_cursor(egui::CursorIcon::Grab)
    } else {
        row_response
    };
    (out, drag)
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
    let avail_h = ui.available_height().max(300.0);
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
                ui.spacing_mut().item_spacing.x = SP_8;
                ui.set_width(left_w);
                ui.set_min_height(avail_h);
                left(ui);
            },
        );

        // Keep the action next to the summary, scrolling only long option lists.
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
                        ui.set_width(right_w - SP_32 - 2.0);
                        let inner_max_h = (avail_h - SP_32 - 2.0).max(160.0);

                        if !options_title.is_empty() {
                            ui.label(theme::type_section_title(options_title, t));
                            ui.add_space(SP_12);
                        }
                        let footer_reserve =
                            CONTROL_H + 2.0 * SP_12 + 1.0 + 2.0 * ui.spacing().item_spacing.y;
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
        if page_count > 0 && ui.available_width() > 285.0 {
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

pub struct ThumbnailTile {
    pub page_num: u32,
    pub rotation_deg: i32,
    pub selected: bool,
    pub previewed: bool,
    pub is_dragging: bool,
}

pub fn thumbnail_tile(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    width: f32,
    texture: Option<&egui::TextureHandle>,
    options: ThumbnailTile,
) -> ThumbnailTileOutput {
    let ThumbnailTile {
        page_num,
        rotation_deg,
        selected,
        previewed,
        is_dragging,
    } = options;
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
        t.bg_app
    };
    let stroke = if selected || previewed {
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

    let img_rect = card_rect.shrink(SP_8);
    if let Some(tex) = texture {
        paint_pdf_page(painter, img_rect, tex, rotation_deg);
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

pub fn pdf_page_rect(img_rect: Rect, tex_size: Vec2, rotation_deg: i32) -> Rect {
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
    fit_rect_centered(img_rect, aspect)
}

pub fn paint_pdf_page(
    painter: &egui::Painter,
    img_rect: Rect,
    tex: &egui::TextureHandle,
    rotation_deg: i32,
) {
    let rot = rotation_deg.rem_euclid(360);
    let draw_rect = pdf_page_rect(img_rect, tex.size_vec2(), rot);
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
}
