use super::*;

// The embedded QR encodes this same version-independent download link.
const DOWNLOAD: &str =
    "https://badgujarkunal93-blip.github.io/rustpdf/#:~:text=Download%20for%20Android";

#[derive(Default)]
pub(super) struct AndroidDownload {
    pub(super) open: bool,
    qr: Option<egui::TextureHandle>,
}

impl RustPdfApp {
    pub(crate) fn offer_android_download(&mut self) {
        self.android_download.open = !self.config.android_prompt_seen;
    }
}

impl AndroidDownload {
    pub(super) fn sidebar(&self, ui: &mut egui::Ui, compact: bool) -> bool {
        let t = theme::tokens(ui.ctx());
        let label = "Get it on Android";
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.), Sense::click());
        let p = ui.painter();
        p.rect(
            rect,
            9.,
            if response.hovered() {
                t.success_border
            } else {
                t.success_bg
            },
            Stroke::new(1.0_f32, t.success_border),
            StrokeKind::Inside,
        );
        let center = if compact {
            rect.center()
        } else {
            let width = p
                .layout_no_wrap(label.into(), egui::FontId::proportional(14.), t.success)
                .size()
                .x;
            rect.center() - Vec2::new((width + 11.) * 0.5, 0.)
        };
        let stroke = Stroke::new(1.7_f32, t.success);
        let pt = |x, y| center + Vec2::new(x, y);
        p.line_segment([pt(0., -8.), pt(0., 2.)], stroke);
        p.line(vec![pt(-4., -2.), pt(0., 2.), pt(4., -2.)], stroke);
        p.line(
            vec![pt(-7., 3.), pt(-7., 7.), pt(7., 7.), pt(7., 3.)],
            stroke,
        );
        if !compact {
            p.text(
                pt(19., -1.),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(14.),
                t.success,
            );
        }
        ui.add_space(SP_8);
        response
            .on_hover_text("Scan a QR code to get RustPDF for Android")
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    }

    pub(super) fn show(&mut self, ctx: &egui::Context) {
        let t = theme::tokens(ctx);
        let qr = self.qr.get_or_insert_with(|| {
            let img = image::load_from_memory(include_bytes!("../../assets/android-download.png"))
                .expect("embedded Android QR")
                .into_rgba8();
            let size = [img.width() as usize, img.height() as usize];
            ctx.load_texture(
                "android-download",
                egui::ColorImage::from_rgba_unmultiplied(size, &img),
                egui::TextureOptions::NEAREST,
            )
        });
        let modal = egui::Modal::new("android_download".into())
            .backdrop_color(t.backdrop)
            .frame(
                Frame::new()
                    .fill(t.surface)
                    .stroke(t.hairline())
                    .corner_radius(18.)
                    .inner_margin(24.),
            )
            .show(ctx, |ui| {
                ui.set_width(336.);
                ui.horizontal(|ui| {
                    ui.label(theme::type_section_title("RustPDF for Android", t));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui_kit::icon_button(
                            ui,
                            28.,
                            false,
                            true,
                            false,
                            "Close (Esc)",
                            |p, r, c| icons::paint_ui_icon(p, r, UiIcon::X, c),
                        )
                        .clicked()
                        {
                            ui.close();
                        }
                    });
                });
                ui.add_space(SP_8);
                ui.vertical_centered(|ui| {
                    ui.label(theme::type_body_secondary(
                        "Scan with your phone camera, then tap Download for Android.",
                        t,
                    ));
                    ui.add_space(SP_16);
                    let (box_rect, _) = ui.allocate_exact_size(Vec2::splat(216.), Sense::hover());
                    ui.painter().rect(
                        box_rect,
                        14.,
                        Color32::WHITE,
                        Stroke::new(1.0_f32, t.success_border),
                        StrokeKind::Outside,
                    );
                    ui.painter().image(
                        qr.id(),
                        Rect::from_center_size(box_rect.center(), Vec2::splat(180.)),
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
                        Color32::WHITE,
                    );
                    ui.add_space(SP_8);
                    ui.label(theme::type_caption(
                        "Free  ·  Android 8.0+  ·  Universal APK",
                        t,
                    ));
                    ui.add_space(SP_16);
                    if ui_kit::primary_button(ui, "Open download page", true, true).clicked() {
                        ctx.open_url(egui::OpenUrl::new_tab(DOWNLOAD));
                    }
                    ui.add_space(SP_4);
                    if ui.link("Close").clicked() {
                        ui.close();
                    }
                });
            });
        if modal.should_close() {
            self.open = false;
        }
    }
}

#[test]
fn android_offer_can_be_dismissed_and_reopened() {
    use egui::{Event, Key, Modifiers, PointerButton, RawInput};
    let mut app = RustPdfApp::default();
    app.offer_android_download();
    assert!(app.android_download.open);
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    let frame = |app: &mut RustPdfApp, events| {
        let _ = ctx.run(
            RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_width(200.);
                    if app.android_download.sidebar(ui, false) {
                        app.android_download.open = true;
                    }
                });
                if app.android_download.open {
                    app.android_download.show(ctx);
                }
            },
        );
    };
    frame(&mut app, vec![]);
    frame(
        &mut app,
        vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    assert!(!app.android_download.open);
    app.config.android_prompt_seen = true;
    app.offer_android_download();
    assert!(!app.android_download.open);
    frame(&mut app, vec![]);
    let pos = Pos2::new(60., 24.);
    for pressed in [true, false] {
        frame(
            &mut app,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
    assert!(app.android_download.open);
}
