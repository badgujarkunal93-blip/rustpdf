use super::*;

impl RustPdfApp {
    pub(super) fn ui_rotate(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::Rotate,
            "Rotate PDF Pages",
            "Rotate all or selected pages by 90, 180, or 270 degrees.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    let err = this.single_info.as_ref().and_then(|info| {
                        if this.page_ranges.trim().is_empty() {
                            None
                        } else {
                            pdf_engine::parse_page_ranges(&this.page_ranges, info.page_count as u32)
                                .err()
                                .map(|e| e.to_string())
                        }
                    });
                    ui_kit::text_input(
                        ui,
                        "Pages (blank = all)",
                        &mut this.page_ranges,
                        "All pages",
                        None,
                        err.as_deref(),
                    );
                    ui.add_space(SP_12);
                    ui.label(theme::type_section_title("Rotation Angle", t));
                    ui.add_space(SP_8);
                    if Self::option_tile(
                        ui,
                        this.bulk_rotate_deg == 90,
                        "90° Clockwise",
                        "Quarter turn right",
                    ) {
                        this.bulk_rotate_deg = 90;
                    }
                    ui.add_space(SP_4);
                    if Self::option_tile(
                        ui,
                        this.bulk_rotate_deg == 180,
                        "180° Flip",
                        "Upside down",
                    ) {
                        this.bulk_rotate_deg = 180;
                    }
                    ui.add_space(SP_4);
                    if Self::option_tile(
                        ui,
                        this.bulk_rotate_deg == 270,
                        "270° (90° Counter-Clockwise)",
                        "Quarter turn left",
                    ) {
                        this.bulk_rotate_deg = 270;
                    }
                    ui.add_space(SP_16);
                    if ui_kit::primary_button(
                        ui,
                        "Rotate & Save",
                        this.single_pdf.is_some() && err.is_none(),
                        true,
                    )
                    .clicked()
                    {
                        if let Err(err) = this.validate_for_save(Tool::Rotate) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SaveRotate, "rotated.pdf");
                        }
                    }
                });
            },
        );
    }

    pub(super) fn ui_remove_pages(&mut self, ui: &mut egui::Ui) {
        ui_kit::tool_header(
            ui,
            IconKind::Remove,
            "Remove PDF Pages",
            "Delete specific page ranges from a PDF.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    let err = this.single_info.as_ref().and_then(|info| {
                        pdf_engine::validate_remove_ranges(
                            &this.page_ranges,
                            info.page_count as u32,
                        )
                        .err()
                        .map(|e| e.to_string())
                    });
                    ui_kit::text_input(
                        ui,
                        "Pages to remove",
                        &mut this.page_ranges,
                        "e.g. 2, 4-6",
                        Some("At least one page must remain."),
                        err.as_deref(),
                    );
                    ui.add_space(SP_16);
                    let can_go = this.single_pdf.is_some()
                        && err.is_none()
                        && !this.page_ranges.trim().is_empty();
                    if ui_kit::primary_button(ui, "Remove & Save", can_go, true).clicked() {
                        if let Err(err) = this.validate_for_save(Tool::RemovePages) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SaveRemove, "trimmed.pdf");
                        }
                    }
                });
            },
        );
    }

    pub(super) fn ui_extract_pages(&mut self, ui: &mut egui::Ui) {
        ui_kit::tool_header(
            ui,
            IconKind::Extract,
            "Extract PDF Pages",
            "Save only the selected page ranges into a new PDF.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    let err = this.single_info.as_ref().and_then(|info| {
                        pdf_engine::validate_extract_ranges(
                            &this.page_ranges,
                            info.page_count as u32,
                        )
                        .err()
                        .map(|e| e.to_string())
                    });
                    ui_kit::text_input(
                        ui,
                        "Pages to extract",
                        &mut this.page_ranges,
                        "e.g. 1-3, 7",
                        None,
                        err.as_deref(),
                    );
                    ui.add_space(SP_16);
                    let can_go = this.single_pdf.is_some()
                        && err.is_none()
                        && !this.page_ranges.trim().is_empty();
                    if ui_kit::primary_button(ui, "Extract & Save", can_go, true).clicked() {
                        if let Err(err) = this.validate_for_save(Tool::ExtractPages) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SaveExtract, "extracted.pdf");
                        }
                    }
                });
            },
        );
    }

    pub(super) fn ui_sort_pages(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::Sort,
            "Sort PDF Pages",
            "Reverse page order or group odd/even pages.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    ui.label(theme::type_section_title("Sort Order", t));
                    ui.add_space(SP_8);
                    if Self::option_tile(
                        ui,
                        this.sort_mode == SortMode::Reverse,
                        "Reverse Order",
                        "Flip last page to first",
                    ) {
                        this.sort_mode = SortMode::Reverse;
                    }
                    ui.add_space(SP_4);
                    if Self::option_tile(
                        ui,
                        this.sort_mode == SortMode::OddFirst,
                        "Odd Pages First",
                        "Pages 1, 3, 5... followed by 2, 4, 6...",
                    ) {
                        this.sort_mode = SortMode::OddFirst;
                    }
                    ui.add_space(SP_4);
                    if Self::option_tile(
                        ui,
                        this.sort_mode == SortMode::EvenFirst,
                        "Even Pages First",
                        "Pages 2, 4, 6... followed by 1, 3, 5...",
                    ) {
                        this.sort_mode = SortMode::EvenFirst;
                    }
                    ui.add_space(SP_16);
                    if ui_kit::primary_button(ui, "Sort & Save", this.single_pdf.is_some(), true)
                        .clicked()
                    {
                        if let Err(err) = this.validate_for_save(Tool::SortPages) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SaveSort, "sorted.pdf");
                        }
                    }
                });
            },
        );
    }

    pub(super) fn ui_crop(&mut self, ui: &mut egui::Ui) {
        ui_kit::tool_header(
            ui,
            IconKind::Crop,
            "Crop PDF",
            "Trim margins (in points) from every page.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    ui_kit::slider(
                        ui,
                        egui::Slider::new(&mut this.crop_top, 0.0..=200.0).text("Top (pt)"),
                    );
                    ui_kit::slider(
                        ui,
                        egui::Slider::new(&mut this.crop_right, 0.0..=200.0).text("Right (pt)"),
                    );
                    ui_kit::slider(
                        ui,
                        egui::Slider::new(&mut this.crop_bottom, 0.0..=200.0).text("Bottom (pt)"),
                    );
                    ui_kit::slider(
                        ui,
                        egui::Slider::new(&mut this.crop_left, 0.0..=200.0).text("Left (pt)"),
                    );
                    ui.add_space(SP_16);
                    if ui_kit::primary_button(ui, "Crop & Save", this.single_pdf.is_some(), true)
                        .clicked()
                    {
                        if let Err(err) = this.validate_for_save(Tool::Crop) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SaveCrop, "cropped.pdf");
                        }
                    }
                });
            },
        );
    }

    pub(super) fn ui_pages_per_sheet(&mut self, ui: &mut egui::Ui) {
        ui_kit::tool_header(
            ui,
            IconKind::PagesPerSheet,
            "Pages per Sheet (N-up)",
            "Combine 2 or 4 pages onto each sheet.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    let t = theme::tokens(ui.ctx());
                    ui.label(theme::type_section_title("Sheet Grid", t));
                    ui.add_space(SP_8);
                    if Self::option_tile(
                        ui,
                        this.n_up == 2,
                        "2 Pages per Sheet",
                        "Side-by-side landscape sheet",
                    ) {
                        this.n_up = 2;
                    }
                    ui.add_space(SP_4);
                    if Self::option_tile(
                        ui,
                        this.n_up == 4,
                        "4 Pages per Sheet",
                        "2x2 grid portrait sheet",
                    ) {
                        this.n_up = 4;
                    }
                    ui.add_space(SP_16);
                    if ui_kit::primary_button(
                        ui,
                        "Generate N-up PDF",
                        this.single_pdf.is_some(),
                        true,
                    )
                    .clicked()
                    {
                        if let Err(err) = this.validate_for_save(Tool::PagesPerSheet) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SaveNup, "nup.pdf");
                        }
                    }
                });
            },
        );
    }

    pub(super) fn ui_page_size(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::PageSize,
            "Change PDF Page Size",
            "Scale and center every page to A4 or US Letter.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    ui.label(theme::type_section_title("Target Page Size", t));
                    ui.add_space(SP_8);
                    if Self::option_tile(
                        ui,
                        this.target_page_size == PageSizePreset::A4,
                        "A4",
                        "595 x 842 pt",
                    ) {
                        this.target_page_size = PageSizePreset::A4;
                    }
                    ui.add_space(SP_4);
                    if Self::option_tile(
                        ui,
                        this.target_page_size == PageSizePreset::Letter,
                        "US Letter",
                        "612 x 792 pt",
                    ) {
                        this.target_page_size = PageSizePreset::Letter;
                    }
                    ui.add_space(SP_16);
                    if ui_kit::primary_button(ui, "Resize & Save", this.single_pdf.is_some(), true)
                        .clicked()
                    {
                        if let Err(err) = this.validate_for_save(Tool::PageSize) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SavePageSize, "resized.pdf");
                        }
                    }
                });
            },
        );
    }
}
