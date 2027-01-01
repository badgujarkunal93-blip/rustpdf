#![allow(dead_code)]
use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, RichText, Shadow,
    Stroke, Style, Visuals,
};
use std::sync::Arc;

// =============================================================================
// Global Spacing System (4 / 8 / 12 / 16 / 20 / 24 / 32 / 40)
// =============================================================================

pub const SP_4: f32 = 4.0;
pub const SP_8: f32 = 8.0;
pub const SP_12: f32 = 12.0;
pub const SP_16: f32 = 16.0;
pub const SP_20: f32 = 20.0;
pub const SP_24: f32 = 24.0;
pub const SP_28: f32 = 28.0;
pub const SP_32: f32 = 32.0;
pub const SP_40: f32 = 40.0;

/// Strict radii: 8 (controls), 12 (cards)
pub const RADIUS_CONTROL: u8 = 8;
pub const RADIUS_CARD: u8 = 12;

/// Unified control & icon dimensions
pub const CONTROL_H: f32 = 36.0;
pub const ICON_BTN_SIZE: f32 = 32.0;
pub const TOOL_ROW_MIN_H: f32 = 40.0;
pub const CAT_ICON_BOX: f32 = 32.0;
pub const TOPBAR_H: f32 = 60.0;
pub const INPUT_PAD_X: f32 = 10.0;
pub const ICON_SM: f32 = 16.0;
pub const ICON_TOOL: f32 = 18.0;
pub const ICON_NAV: f32 = 18.0;
pub const ICON_MD: f32 = 20.0;
pub const ICON_CAT: f32 = 20.0;
pub const ICON_STROKE: f32 = 1.5;

/// Motion durations (120–150ms ease-out)
pub const ANIM_FAST_S: f32 = 0.12;
pub const ANIM_BASE_S: f32 = 0.15;

/// Layout constraints
pub const MIN_WINDOW_W: f32 = 960.0;
pub const MIN_WINDOW_H: f32 = 640.0;
pub const SIDEBAR_W: f32 = 228.0;
pub const SIDEBAR_RAIL_W: f32 = 64.0;
pub const HOME_MAX_CONTENT_W: f32 = 1280.0;

#[inline]
pub fn ease_out_cubic(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

// =============================================================================
// Soft Neutral Semantic Tokens (Light & Dark)
// =============================================================================

#[derive(Debug, Clone, Copy)]
pub struct Tokens {
    pub dark: bool,

    // Surfaces
    pub bg_app: Color32,
    pub bg_sidebar: Color32,
    pub bg_topbar: Color32,
    pub surface: Color32,
    pub surface_elevated: Color32,
    pub surface_subtle: Color32,
    pub surface_hover: Color32,
    pub surface_pressed: Color32,
    pub card_hover_bg: Color32,
    pub backdrop: Color32,

    // 1px hairline borders
    pub border: Color32,
    pub border_soft: Color32,
    pub border_strong: Color32,

    // Text hierarchy
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,

    // Primary accent — indigo
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_pressed: Color32,
    pub accent_soft: Color32,
    pub accent_border: Color32,
    pub accent_fg: Color32,

    // Semantic status colors ONLY
    pub success: Color32,
    pub success_bg: Color32,
    pub success_border: Color32,

    pub error: Color32,
    pub error_bg: Color32,
    pub error_border: Color32,

    pub warning: Color32,
    pub warning_bg: Color32,
    pub warning_border: Color32,

    pub info: Color32,
    pub info_bg: Color32,
    pub info_border: Color32,

    // Very subtle shadow color
    pub shadow_color: Color32,
}

impl Tokens {
    pub const LIGHT: Self = Self {
        dark: false,
        bg_app: Color32::from_rgb(228, 231, 236),
        bg_sidebar: Color32::from_rgb(237, 239, 242),
        bg_topbar: Color32::from_rgb(237, 239, 242),
        surface: Color32::from_rgb(243, 244, 246),
        surface_elevated: Color32::from_rgb(246, 247, 248),
        surface_subtle: Color32::from_rgb(223, 227, 235),
        surface_hover: Color32::from_rgb(227, 230, 246),
        surface_pressed: Color32::from_rgb(215, 220, 241),
        card_hover_bg: Color32::from_rgb(235, 237, 247),
        backdrop: Color32::from_rgba_premultiplied(12, 14, 18, 86),
        border: Color32::from_rgb(206, 212, 223),
        border_soft: Color32::from_rgb(218, 223, 231),
        border_strong: Color32::from_rgb(170, 179, 197),
        text_primary: Color32::from_rgb(32, 37, 57),
        text_secondary: Color32::from_rgb(73, 84, 107),
        text_muted: Color32::from_rgb(89, 100, 123),
        accent: Color32::from_rgb(81, 70, 219),
        accent_hover: Color32::from_rgb(68, 56, 197),
        accent_pressed: Color32::from_rgb(54, 44, 165),
        accent_soft: Color32::from_rgb(225, 227, 250),
        accent_border: Color32::from_rgb(190, 196, 234),
        accent_fg: Color32::WHITE,
        success: Color32::from_rgb(0x19, 0x7A, 0x4A), // #197A4A success
        success_bg: Color32::from_rgb(0xEA, 0xF5, 0xEE),
        success_border: Color32::from_rgb(0xBE, 0xDC, 0xCA),
        error: Color32::from_rgb(0xC7, 0x35, 0x35), // #C73535 error
        error_bg: Color32::from_rgb(0xFB, 0xEF, 0xEF),
        error_border: Color32::from_rgb(0xEC, 0xC8, 0xC8),
        warning: Color32::from_rgb(0xA8, 0x66, 0x12), // #A86612 warning
        warning_bg: Color32::from_rgb(0xFA, 0xF2, 0xE4),
        warning_border: Color32::from_rgb(0xE8, 0xD2, 0xAA),
        info: Color32::from_rgb(0x3B, 0x55, 0x6E), // calm blue-gray info
        info_bg: Color32::from_rgb(0xEC, 0xF0, 0xF4),
        info_border: Color32::from_rgb(0xD3, 0xDB, 0xE4),
        shadow_color: Color32::from_rgba_premultiplied(32, 38, 49, 10),
    };

    pub const DARK: Self = Self {
        dark: true,
        bg_app: Color32::from_rgb(0x14, 0x16, 0x21),
        bg_sidebar: Color32::from_rgb(0x19, 0x1C, 0x29),
        bg_topbar: Color32::from_rgb(0x19, 0x1C, 0x29),
        surface: Color32::from_rgb(0x20, 0x23, 0x31),
        surface_elevated: Color32::from_rgb(0x23, 0x26, 0x35),
        surface_subtle: Color32::from_rgb(0x2B, 0x2E, 0x40),
        surface_hover: Color32::from_rgb(0x32, 0x35, 0x4A),
        surface_pressed: Color32::from_rgb(0x39, 0x3D, 0x57),
        card_hover_bg: Color32::from_rgb(0x2B, 0x2E, 0x43),
        backdrop: Color32::from_rgba_premultiplied(6, 5, 5, 165),
        border: Color32::from_rgb(0x34, 0x38, 0x49),
        border_soft: Color32::from_rgb(0x2E, 0x31, 0x42),
        border_strong: Color32::from_rgb(0x61, 0x67, 0x81),
        text_primary: Color32::from_rgb(0xF4, 0xF5, 0xFB),
        text_secondary: Color32::from_rgb(0xBD, 0xC2, 0xD4),
        text_muted: Color32::from_rgb(0x99, 0x9F, 0xB7),
        accent: Color32::from_rgb(0xA5, 0xAB, 0xFF),
        accent_hover: Color32::from_rgb(0xB9, 0xBE, 0xFF),
        accent_pressed: Color32::from_rgb(0x94, 0x9A, 0xF4),
        accent_soft: Color32::from_rgb(0x30, 0x34, 0x54),
        accent_border: Color32::from_rgb(0x54, 0x5B, 0x97),
        accent_fg: Color32::from_rgb(0x15, 0x18, 0x33),
        success: Color32::from_rgb(0x60, 0xCE, 0x8E),
        success_bg: Color32::from_rgb(0x16, 0x26, 0x1D),
        success_border: Color32::from_rgb(0x27, 0x4C, 0x36),
        error: Color32::from_rgb(0xF2, 0x82, 0x7C),
        error_bg: Color32::from_rgb(0x2D, 0x19, 0x19),
        error_border: Color32::from_rgb(0x5C, 0x2E, 0x2E),
        warning: Color32::from_rgb(0xF0, 0xB6, 0x58),
        warning_bg: Color32::from_rgb(0x2C, 0x22, 0x14),
        warning_border: Color32::from_rgb(0x5C, 0x43, 0x21),
        info: Color32::from_rgb(0x94, 0xB4, 0xD2),
        info_bg: Color32::from_rgb(0x1B, 0x23, 0x2B),
        info_border: Color32::from_rgb(0x2E, 0x3D, 0x4C),
        shadow_color: Color32::from_rgba_premultiplied(0, 0, 0, 56),
    };

    pub fn from_dark(dark: bool) -> Self {
        if dark {
            Self::DARK
        } else {
            Self::LIGHT
        }
    }

    pub fn hairline(self) -> Stroke {
        Stroke::new(1.0_f32, self.border)
    }

    pub fn hairline_soft(self) -> Stroke {
        Stroke::new(1.0_f32, self.border_soft)
    }

    pub fn hairline_strong(self) -> Stroke {
        Stroke::new(1.0_f32, self.border_strong)
    }

    pub fn focus_ring(self) -> Stroke {
        Stroke::new(1.5_f32, self.accent)
    }

    pub fn selection_ring(self) -> Stroke {
        Stroke::new(2.0_f32, self.accent)
    }

    pub fn shadow_soft(self) -> Shadow {
        Shadow {
            offset: [0, 1],
            blur: 3,
            spread: 0,
            color: self.shadow_color,
        }
    }

    pub fn shadow_modal(self) -> Shadow {
        Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: self.shadow_color,
        }
    }
}

pub fn tokens(ctx: &egui::Context) -> Tokens {
    Tokens::from_dark(ctx.style().visuals.dark_mode)
}

// =============================================================================
// Typography Scale (24 / 17 / 15 / 13 / 12 / 11)
// =============================================================================

pub fn font_title() -> FontId {
    FontId::new(24.0, FontFamily::Proportional)
}
pub fn font_section_lg() -> FontId {
    FontId::new(17.0, FontFamily::Proportional)
}
pub fn font_section() -> FontId {
    FontId::new(15.0, FontFamily::Proportional)
}
pub fn font_card_title() -> FontId {
    FontId::new(15.0, FontFamily::Proportional)
}
pub fn font_body() -> FontId {
    FontId::new(13.0, FontFamily::Proportional)
}
pub fn font_caption() -> FontId {
    FontId::new(12.0, FontFamily::Proportional)
}
pub fn font_micro() -> FontId {
    FontId::new(11.5, FontFamily::Proportional)
}

pub fn type_page_title(text: impl Into<String>, t: Tokens) -> RichText {
    RichText::new(text)
        .font(font_title())
        .strong()
        .color(t.text_primary)
}

pub fn type_section_title(text: impl Into<String>, t: Tokens) -> RichText {
    RichText::new(text)
        .font(font_section_lg())
        .strong()
        .color(t.text_primary)
}

pub fn type_card_title(text: impl Into<String>, t: Tokens) -> RichText {
    RichText::new(text)
        .font(font_card_title())
        .strong()
        .color(t.text_primary)
}

pub fn type_body(text: impl Into<String>, t: Tokens) -> RichText {
    RichText::new(text).font(font_body()).color(t.text_primary)
}

pub fn type_body_strong(text: impl Into<String>, t: Tokens) -> RichText {
    RichText::new(text)
        .font(font_body())
        .strong()
        .color(t.text_primary)
}

pub fn type_body_secondary(text: impl Into<String>, t: Tokens) -> RichText {
    RichText::new(text)
        .font(font_body())
        .color(t.text_secondary)
}

pub fn type_caption(text: impl Into<String>, t: Tokens) -> RichText {
    RichText::new(text)
        .font(font_caption())
        .color(t.text_secondary)
}

pub fn type_muted(text: impl Into<String>, t: Tokens) -> RichText {
    RichText::new(text).font(font_caption()).color(t.text_muted)
}

pub fn type_error(text: impl Into<String>, t: Tokens) -> RichText {
    RichText::new(text).font(font_caption()).color(t.error)
}

pub fn type_label_upper(text: impl Into<String>, t: Tokens) -> RichText {
    RichText::new(text.into())
        .font(font_micro())
        .strong()
        .color(t.text_muted)
}

// =============================================================================
// Offline Native Font Loading (Segoe UI on Windows)
// =============================================================================

pub fn font_emphasis(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("studio_semibold".into()))
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidates: &[(&str, &str)] = &[
        ("segoe_ui", r"C:\Windows\Fonts\segoeui.ttf"),
        ("segoe_ui_bold", r"C:\Windows\Fonts\segoeuib.ttf"),
    ];
    let mut loaded_regular = false;
    for &(name, path) in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.to_owned(), Arc::new(FontData::from_owned(bytes)));
            if name == "segoe_ui" {
                loaded_regular = true;
            }
        }
    }
    if loaded_regular {
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
            fam.insert(0, "segoe_ui".to_owned());
        }
    }
    fonts.font_data.insert(
        "lucide".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/lucide.ttf"
        ))),
    );
    fonts
        .families
        .insert(FontFamily::Name("lucide".into()), vec!["lucide".into()]);
    let mut emphasis = fonts.families[&FontFamily::Proportional].clone();
    for path in [
        r"C:\Windows\Fonts\seguisb.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    ] {
        if let Ok(data) = std::fs::read(path) {
            fonts
                .font_data
                .insert("semibold".into(), Arc::new(FontData::from_owned(data)));
            emphasis.insert(0, "semibold".into());
            break;
        }
    }
    fonts
        .families
        .insert(FontFamily::Name("studio_semibold".into()), emphasis);
    ctx.set_fonts(fonts);
}

// =============================================================================
// Apply Theme Style to egui Context
// =============================================================================

pub fn apply_studio_theme(ctx: &egui::Context, dark: bool) {
    let t = Tokens::from_dark(dark);
    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.dark_mode = dark;
    visuals.window_fill = t.surface_elevated;
    visuals.panel_fill = t.bg_app;
    visuals.faint_bg_color = t.surface_subtle;
    visuals.extreme_bg_color = t.surface_elevated;
    visuals.hyperlink_color = t.accent;
    visuals.error_fg_color = t.error;
    visuals.warn_fg_color = t.warning;

    visuals.widgets.noninteractive.bg_fill = t.surface;
    visuals.widgets.noninteractive.bg_stroke = t.hairline();
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, t.text_secondary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.inactive.bg_fill = t.surface_elevated;
    visuals.widgets.inactive.bg_stroke = t.hairline();
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, t.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.hovered.bg_fill = t.surface_hover;
    visuals.widgets.hovered.bg_stroke = t.hairline_strong();
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, t.text_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.active.bg_fill = t.surface_pressed;
    visuals.widgets.active.bg_stroke = t.focus_ring();
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, t.text_primary);
    visuals.widgets.active.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.open.bg_fill = t.surface_subtle;
    visuals.widgets.open.bg_stroke = t.focus_ring();
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, t.text_primary);
    visuals.widgets.open.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.selection.bg_fill = t.accent_soft;
    visuals.selection.stroke = t.focus_ring();

    visuals.window_corner_radius = CornerRadius::same(RADIUS_CARD);
    visuals.window_stroke = t.hairline();
    visuals.window_shadow = t.shadow_modal();
    visuals.popup_shadow = t.shadow_modal();

    let mut style = Style {
        visuals,
        ..Default::default()
    };
    style.animation_time = ANIM_BASE_S;
    style.spacing.item_spacing = egui::vec2(SP_8, SP_8);
    style.spacing.button_padding = egui::vec2(SP_12, SP_8);
    style.spacing.window_margin = Margin::same(SP_16 as i8);
    style.spacing.interact_size = egui::vec2(CONTROL_H, CONTROL_H);
    style.spacing.scroll.bar_width = 5.0;
    style.spacing.scroll.bar_inner_margin = 3.0;
    style.spacing.scroll.floating = true;

    ctx.set_style(style);
}

// =============================================================================
// Legacy Palette constants retained solely for src/tests.rs invariant checks.
// Do NOT use `Palette::*` in UI code — always use `theme::tokens(ctx)`.
// =============================================================================

pub struct Palette;

impl Palette {
    pub const BG_BASE: Color32 = Color32::from_rgb(247, 249, 251);
    pub const GRID_LINE: Color32 = Color32::from_rgb(230, 236, 242);
    pub const SURFACE_WHITE: Color32 = Color32::from_rgb(255, 255, 255);
}
