use super::*;

impl RustPdfApp {
    pub(super) fn ui_compress(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::Compress,
            "Compress PDF",
            "Shrink PDFs offline with quality slider and target file size.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    ui.label(theme::type_section_title("Compression Level", t));
                    ui.add_space(SP_8);
                    if Self::option_tile(
                        ui,
                        !this.compress_use_custom && this.compress_level == CompressionLevel::Low,
                        "Low Compression",
                        "Lossless stream cleanup only",
                    ) {
                        this.compress_use_custom = false;
                        this.compress_level = CompressionLevel::Low;
                        this.compress_quality = 90;
                    }
                    ui.add_space(SP_4);
                    if Self::option_tile(
                        ui,
                        !this.compress_use_custom
                            && this.compress_level == CompressionLevel::Medium,
                        "Medium (Recommended)",
                        "Prunes unused objects & optimizes images",
                    ) {
                        this.compress_use_custom = false;
                        this.compress_level = CompressionLevel::Medium;
                        this.compress_quality = 78;
                    }
                    ui.add_space(SP_4);
                    if Self::option_tile(
                        ui,
                        !this.compress_use_custom && this.compress_level == CompressionLevel::High,
                        "High Compression",
                        "Maximum compression + strips metadata",
                    ) {
                        this.compress_use_custom = false;
                        this.compress_level = CompressionLevel::High;
                        this.compress_quality = 58;
                    }
                    ui.add_space(SP_12);
                    ui.horizontal(|ui| {
                        ui.label(theme::type_body("Custom quality & downsampling", t));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui_kit::toggle_switch(
                                ui,
                                "Custom quality & downsampling",
                                &mut this.compress_use_custom,
                                true,
                            );
                        });
                    });
                    if this.compress_use_custom {
                        ui.add_space(SP_4);
                        ui_kit::slider(
                            ui,
                            egui::Slider::new(&mut this.compress_quality, 20..=95)
                                .text("JPEG quality"),
                        );
                        ui_kit::slider(
                            ui,
                            egui::Slider::new(&mut this.compress_max_dim, 600..=2400)
                                .text("Max image px"),
                        );
                        ui.checkbox(&mut this.compress_strip_meta, "Strip metadata");
                    }
                    ui.add_space(SP_8);
                    ui.horizontal(|ui| {
                        ui.label(theme::type_body("Target max file size (KB)", t));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui_kit::toggle_switch(
                                ui,
                                "Target max file size (KB)",
                                &mut this.compress_target_kb_enabled,
                                true,
                            );
                        });
                    });
                    if this.compress_target_kb_enabled {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::DragValue::new(&mut this.compress_target_kb)
                                    .range(50..=50_000)
                                    .suffix(" KB"),
                            );
                        });
                    }
                    if let Some(ref path) = this.single_pdf {
                        let orig = this
                            .single_info
                            .as_ref()
                            .map(|i| i.file_size_bytes)
                            .unwrap_or(0);
                        let est = match &this.compress_est_cache {
                            Some((cp, cq, val)) if cp == path && *cq == this.compress_quality => {
                                *val
                            }
                            _ => {
                                let v = pdf_engine::estimate_compressed_size_bytes(
                                    path,
                                    this.compress_quality,
                                );
                                this.compress_est_cache =
                                    Some((path.clone(), this.compress_quality, v));
                                v
                            }
                        };
                        if orig > 0 {
                            ui.add_space(SP_8);
                            ui.label(theme::type_muted(
                                format!(
                                    "Estimated: {} → ~{} (rough preview)",
                                    pdf_engine::format_bytes(orig),
                                    pdf_engine::format_bytes(est)
                                ),
                                t,
                            ));
                        }
                    }
                    ui.add_space(SP_16);
                    if ui_kit::primary_button(
                        ui,
                        "Compress & Save",
                        this.single_pdf.is_some(),
                        true,
                    )
                    .clicked()
                    {
                        if let Err(err) = this.validate_for_save(Tool::Compress) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SaveCompress, "compressed.pdf");
                        }
                    }
                });
            },
        );
    }
}
