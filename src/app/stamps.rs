use super::*;

impl RustPdfApp {
    pub(super) fn ui_watermark(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::Watermark,
            "Add Watermark",
            "Stamp text or image watermarks with color, position, tiling, and page range.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    ui_kit::text_input(
                        ui,
                        "Watermark text",
                        &mut this.wm_text,
                        "e.g. CONFIDENTIAL",
                        None,
                        None,
                    );
                    ui.add_space(SP_8);
                    ui.horizontal(|ui| {
                        if ui_kit::secondary_button(ui, "Choose Image…", true).clicked() {
                            this.pick_watermark_image_async();
                        }
                        if this.wm_image.is_some()
                            && ui_kit::ghost_button(ui, "Clear Image", false, true).clicked()
                        {
                            this.wm_image = None;
                        }
                    });
                    if let Some(ref img) = this.wm_image {
                        let name = img.file_name().and_then(|s| s.to_str()).unwrap_or("image");
                        ui.label(theme::type_caption(format!("Image: {}", name), t));
                        ui_kit::slider(
                            ui,
                            egui::Slider::new(&mut this.wm_image_scale, 0.08..=0.8)
                                .text("Image scale"),
                        );
                    }
                    ui.add_space(SP_8);
                    ui.horizontal(|ui| {
                        ui.label(theme::type_caption("Color:", t));
                        ui.color_edit_button_rgb(&mut this.wm_color);
                    });
                    ui.add_space(SP_4);
                    let pos_labels = [
                        "Center",
                        "Top Left",
                        "Top Right",
                        "Bottom Left",
                        "Bottom Right",
                        "Tile",
                    ];
                    let pos_vals = [
                        pdf_engine::WatermarkPosition::Center,
                        pdf_engine::WatermarkPosition::TopLeft,
                        pdf_engine::WatermarkPosition::TopRight,
                        pdf_engine::WatermarkPosition::BottomLeft,
                        pdf_engine::WatermarkPosition::BottomRight,
                        pdf_engine::WatermarkPosition::Tile,
                    ];
                    let mut pos_idx = pos_vals
                        .iter()
                        .position(|&p| p == this.wm_position)
                        .unwrap_or(0);
                    if ui_kit::select_input(
                        ui,
                        "wm_pos_combo",
                        "Position",
                        &pos_labels,
                        &mut pos_idx,
                        180.0,
                    ) {
                        this.wm_position = pos_vals[pos_idx];
                    }
                    ui.add_space(SP_8);
                    ui_kit::slider(
                        ui,
                        egui::Slider::new(&mut this.wm_font_size, 14.0..=96.0).text("Font size"),
                    );
                    ui_kit::slider(
                        ui,
                        egui::Slider::new(&mut this.wm_angle, 0.0..=90.0).text("Angle (deg)"),
                    );
                    ui_kit::slider(
                        ui,
                        egui::Slider::new(&mut this.wm_opacity, 0.05..=1.0).text("Opacity"),
                    );
                    ui.add_space(SP_4);
                    ui_kit::text_input(
                        ui,
                        "Page range (blank = all)",
                        &mut this.wm_range,
                        "All pages",
                        None,
                        None,
                    );
                    ui.add_space(SP_16);
                    let can_go = this.single_pdf.is_some()
                        && (!this.wm_text.trim().is_empty() || this.wm_image.is_some());
                    if ui_kit::primary_button(ui, "Apply Watermark", can_go, true).clicked() {
                        if let Err(err) = this.validate_for_save(Tool::Watermark) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SaveWatermark, "watermarked.pdf");
                        }
                    }
                });
            },
        );
    }

    pub(super) fn ui_page_numbers(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::PageNumbers,
            "Add Page Numbers",
            "Customize position, format, starting number, font size, margin, and page range.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    let pos_vals = [
                        pdf_engine::PageNumberPosition::BottomCenter,
                        pdf_engine::PageNumberPosition::BottomLeft,
                        pdf_engine::PageNumberPosition::BottomRight,
                        pdf_engine::PageNumberPosition::TopCenter,
                        pdf_engine::PageNumberPosition::TopLeft,
                        pdf_engine::PageNumberPosition::TopRight,
                    ];
                    let pos_labels: Vec<&str> = pos_vals.iter().map(|p| p.label()).collect();
                    let mut pos_idx = pos_vals
                        .iter()
                        .position(|&p| p == this.pn_position)
                        .unwrap_or(0);
                    if ui_kit::select_input(
                        ui,
                        "pn_pos_combo",
                        "Position",
                        &pos_labels,
                        &mut pos_idx,
                        200.0,
                    ) {
                        this.pn_position = pos_vals[pos_idx];
                    }
                    ui.add_space(SP_8);
                    ui.label(theme::type_caption("Format", t));
                    ui.add_space(SP_4);
                    let fmt_vals = [
                        pdf_engine::PageNumberFormat::NumberOnly,
                        pdf_engine::PageNumberFormat::PageN,
                        pdf_engine::PageNumberFormat::OfTotal,
                    ];
                    let fmt_labels: Vec<&str> = fmt_vals.iter().map(|f| f.label()).collect();
                    let mut fmt_idx = fmt_vals
                        .iter()
                        .position(|&f| f == this.pn_format)
                        .unwrap_or(0);
                    if ui_kit::segmented_control(ui, "pn_format_seg", &fmt_labels, &mut fmt_idx) {
                        this.pn_format = fmt_vals[fmt_idx];
                    }
                    ui.add_space(SP_8);
                    ui.horizontal(|ui| {
                        ui.label(theme::type_caption("Start at:", t));
                        ui.add(egui::DragValue::new(&mut this.pn_start).range(1..=9999));
                    });
                    ui.add_space(SP_4);
                    ui_kit::slider(
                        ui,
                        egui::Slider::new(&mut this.pn_font_size, 7.0..=32.0).text("Font size"),
                    );
                    ui_kit::slider(
                        ui,
                        egui::Slider::new(&mut this.pn_margin, 8.0..=96.0).text("Margin (pt)"),
                    );
                    ui.add_space(SP_8);
                    ui_kit::text_input(
                        ui,
                        "Page range (blank = all)",
                        &mut this.pn_range,
                        "All pages",
                        None,
                        None,
                    );
                    ui.add_space(SP_16);
                    if ui_kit::primary_button(
                        ui,
                        "Add Numbers & Save",
                        this.single_pdf.is_some(),
                        true,
                    )
                    .clicked()
                    {
                        if let Err(err) = this.validate_for_save(Tool::PageNumbers) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SavePageNumbers, "numbered.pdf");
                        }
                    }
                });
            },
        );
    }

    pub(super) fn ui_overlay(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::Overlay,
            "PDF Overlay",
            "Stamp page 1 of an overlay PDF (letterhead/template) onto every page.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    ui.label(theme::type_section_title("Overlay PDF", t));
                    ui.add_space(SP_8);
                    if let Some(p) = &this.second_pdf {
                        ui.label(theme::type_body_strong(
                            p.file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("overlay.pdf"),
                            t,
                        ));
                        ui.label(theme::type_caption(p.display().to_string(), t));
                        ui.add_space(SP_8);
                        ui.horizontal(|ui| {
                            if ui_kit::secondary_button(ui, "Change", true).clicked() {
                                this.pick_second_pdf_async();
                            }
                            if ui_kit::ghost_button(ui, "Clear", false, true).clicked() {
                                this.second_pdf = None;
                            }
                        });
                    } else if ui_kit::drop_zone(
                        ui,
                        ui.available_width(),
                        136.0,
                        "Select Overlay PDF",
                        "Click to choose letterhead or stamp PDF",
                    ) {
                        this.pick_second_pdf_async();
                    }
                    ui.add_space(SP_16);
                    let can_go = this.single_pdf.is_some() && this.second_pdf.is_some();
                    if ui_kit::primary_button(ui, "Overlay & Save", can_go, true).clicked() {
                        if let Err(err) = this.validate_for_save(Tool::Overlay) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SaveOverlay, "overlaid.pdf");
                        }
                    }
                });
            },
        );
    }

    pub(super) fn ui_sign(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::Sign,
            "Sign PDF",
            "Drag the signature to move it. Drag a corner to resize it.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                if this.sig_image.is_none() {
                    if Self::clickable_drop_box(
                        ui,
                        w,
                        130.0,
                        IconKind::Sign,
                        "Select Signature Image",
                        "Click here to browse PNG / JPG signature",
                    ) {
                        this.pick_sign_image_async();
                    }
                    ui.add_space(SP_12);
                }
                Self::framed_panel(ui, w, |ui| {
                    if let Some(p) = this.sig_image.clone() {
                        ui.horizontal(|ui| {
                            ui.label(theme::type_body_strong(
                                p.file_name()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("signature"),
                                t,
                            ));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui_kit::ghost_button(ui, "Clear", false, true).clicked() {
                                    this.sig_image = None;
                                    this.sig_preview = None;
                                }
                                if ui_kit::secondary_button(ui, "Change", true).clicked() {
                                    this.pick_sign_image_async();
                                }
                            });
                        });
                        ui.add_space(SP_8);
                    }
                    let max_sig_page = this
                        .single_info
                        .as_ref()
                        .map(|i| i.page_count.max(1) as u32)
                        .unwrap_or(1);
                    this.sig_page = this.sig_page.clamp(1, max_sig_page);
                    ui_kit::slider(
                        ui,
                        egui::Slider::new(&mut this.sig_page, 1..=max_sig_page).text("Target Page"),
                    );
                    ui_kit::slider(
                        ui,
                        egui::Slider::new(&mut this.sig_x_pct, 0.0..=1.0).text("Horizontal Pos"),
                    );
                    ui_kit::slider(
                        ui,
                        egui::Slider::new(&mut this.sig_y_pct, 0.0..=1.0).text("Vertical Pos"),
                    );
                    ui_kit::slider(
                        ui,
                        egui::Slider::new(&mut this.sig_width_pt, 40.0..=320.0).text("Width (pt)"),
                    );
                    ui.add_space(SP_16);
                    let can_go = this.single_pdf.is_some() && this.sig_image.is_some();
                    if ui_kit::primary_button(ui, "Sign & Save PDF", can_go, true).clicked() {
                        if let Err(err) = this.validate_for_save(Tool::Sign) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SaveSign, "signed.pdf");
                        }
                    }
                });
            },
        );
    }

    fn pick_watermark_image_async(&mut self) {
        let initial = self.last_used_dir.clone();
        self.open_dialog(move || {
            let mut d = rfd::FileDialog::new()
                .set_title("Select Watermark Image")
                .add_filter("Images", &["png", "jpg", "jpeg", "webp"]);
            if let Some(dir) = initial {
                d = d.set_directory(dir);
            }
            DialogResult::File(DialogTarget::WatermarkImage, d.pick_file())
        });
    }
}
