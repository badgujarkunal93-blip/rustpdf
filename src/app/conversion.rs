use super::*;

impl RustPdfApp {
    pub(super) fn ui_images_to_pdf(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::ImagesToPdf,
            "Images to PDF",
            "Drop PNG, JPG, WebP, or BMP files to bundle them into a PDF.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| {
                if this.img2pdf_files.is_empty() {
                    let h = ui.available_height().max(260.0);
                    if ui_kit::drop_zone(ui, w, h, "Drop images here", "PNG, JPG or WebP") {
                        this.pick_images_async();
                    }
                } else {
                    Self::framed_panel(ui, w, |ui| {
                        ui_kit::toolbar(ui, |ui| {
                            if ui_kit::ghost_button_with_icon(
                                ui,
                                Some(UiIcon::Plus),
                                "Add images",
                                false,
                                true,
                            )
                            .clicked()
                            {
                                this.pick_images_async();
                            }
                            if ui_kit::ghost_button_with_icon(
                                ui,
                                Some(UiIcon::Trash),
                                "Clear all",
                                false,
                                true,
                            )
                            .clicked()
                            {
                                this.pending_clear_queue = Some(ClearQueueKind::ImagesToPdf);
                            }
                        });
                        ui.add_space(SP_8);
                        let mut remove_idx = None;
                        let mut swap = None;
                        let len = this.img2pdf_files.len();
                        let imgs_snapshot = this.img2pdf_files.clone();
                        for path in &imgs_snapshot {
                            this.request_file_meta(path, false);
                            this.request_thumb_image(path);
                        }
                        egui::ScrollArea::vertical()
                            .id_salt("img2pdf_files_scroll")
                            .max_height(ui.available_height().max(180.0))
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for (i, path) in this.img2pdf_files.iter().enumerate() {
                                    let name = path
                                        .file_name()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or("image");
                                    let meta = this.file_meta_cache.get(path);
                                    let meta_line = meta
                                        .map(|m| {
                                            if m.exists {
                                                pdf_engine::format_bytes(m.size_bytes)
                                            } else {
                                                "Missing".into()
                                            }
                                        })
                                        .unwrap_or_default();
                                    let badge = if meta.is_some_and(|m| !m.exists) {
                                        Some(("Missing", ToastKind::Error))
                                    } else {
                                        None
                                    };
                                    let out = ui_kit::file_row(
                                        ui,
                                        i,
                                        len,
                                        ui_kit::FileRow {
                                            name,
                                            full_path: &path.display().to_string(),
                                            meta: &meta_line,
                                            badge,
                                            reorderable: true,
                                        },
                                    );
                                    if out.remove {
                                        remove_idx = Some(i);
                                    }
                                    if out.move_up {
                                        swap = Some((i, i - 1));
                                    }
                                    if out.move_down {
                                        swap = Some((i, i + 1));
                                    }
                                    ui.add_space(SP_4);
                                }
                            });
                        if let Some((a, b)) = swap {
                            this.img2pdf_files.swap(a, b);
                        }
                        if let Some(r) = remove_idx {
                            this.img2pdf_files.remove(r);
                        }
                    });
                }
            },
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    ui.label(theme::type_section_title("Layout Options", t));
                    ui.add_space(SP_8);
                    if Self::option_tile(
                        ui,
                        this.img2pdf_preset == PageSizePreset::A4,
                        "A4 Sheet",
                        "Standard 595 x 842 pt",
                    ) {
                        this.img2pdf_preset = PageSizePreset::A4;
                    }
                    ui.add_space(SP_4);
                    if Self::option_tile(
                        ui,
                        this.img2pdf_preset == PageSizePreset::Letter,
                        "US Letter",
                        "Standard 612 x 792 pt",
                    ) {
                        this.img2pdf_preset = PageSizePreset::Letter;
                    }
                    ui.add_space(SP_4);
                    if Self::option_tile(
                        ui,
                        this.img2pdf_preset == PageSizePreset::FitToImage,
                        "Fit to Image",
                        "Exact image dimensions",
                    ) {
                        this.img2pdf_preset = PageSizePreset::FitToImage;
                    }
                    ui.add_space(SP_8);
                    ui_kit::slider(
                        ui,
                        egui::Slider::new(&mut this.img2pdf_margin, 0.0..=72.0).text("Margin (pt)"),
                    );
                    ui.add_space(SP_16);
                    if ui_kit::primary_button(
                        ui,
                        "Create PDF",
                        !this.img2pdf_files.is_empty(),
                        true,
                    )
                    .clicked()
                    {
                        if let Err(err) = this.validate_for_save(Tool::ImagesToPdf) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SaveImagesToPdf, "images.pdf");
                        }
                    }
                });
            },
        );
    }

    pub(super) fn ui_extract_images(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::ExtractImages,
            "Extract PDF Images",
            "Export all embedded raster images from a PDF.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    ui.label(theme::type_body_secondary(
                        "Extracts all JPEG, RGB, and grayscale image streams into a destination folder.",
                        t,
                    ));
                    ui.add_space(SP_16);
                    if ui_kit::primary_button(
                        ui,
                        "Choose Folder & Extract",
                        this.single_pdf.is_some(),
                        true,
                    )
                    .clicked()
                    {
                        if let Err(err) = this.validate_for_save(Tool::ExtractImages) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.pick_folder_dialog(DialogTarget::ExtractImagesDir);
                        }
                    }
                });
            },
        );
    }

    pub(super) fn ui_pdf_to_images(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::PdfToImages,
            "PDF to Images",
            "Render every page to PNG or JPG at your chosen DPI.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    ui.label(theme::type_section_title("Export Format", t));
                    ui.add_space(SP_8);
                    let mut fmt_i = if this.pdf2img_format == pdf_engine::ImageExportFormat::Png {
                        0
                    } else {
                        1
                    };
                    if ui_kit::segmented_control(
                        ui,
                        "pdf2img_fmt",
                        &["PNG (Lossless)", "JPG (Compact)"],
                        &mut fmt_i,
                    ) {
                        this.pdf2img_format = if fmt_i == 0 {
                            pdf_engine::ImageExportFormat::Png
                        } else {
                            pdf_engine::ImageExportFormat::Jpg
                        };
                    }
                    ui.add_space(SP_12);
                    ui_kit::slider(
                        ui,
                        egui::Slider::new(&mut this.pdf2img_dpi, 72..=300).text("DPI"),
                    );
                    ui.add_space(SP_16);
                    if ui_kit::primary_button(
                        ui,
                        "Choose Folder & Export",
                        this.single_pdf.is_some(),
                        true,
                    )
                    .clicked()
                    {
                        if let Err(err) = this.validate_for_save(Tool::PdfToImages) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.pick_folder_dialog(DialogTarget::PdfToImagesDir);
                        }
                    }
                });
            },
        );
    }

    pub(crate) fn sync_viewer_with_active_pdf(&mut self) {
        let active_pdf = self.single_pdf.clone();
        let needs_reload = self.viewer_synced_request_id != self.active_doc_request_id
            || self.viewer.path() != active_pdf.as_deref();
        if needs_reload {
            self.viewer_synced_request_id = self.active_doc_request_id;
            match active_pdf {
                #[cfg(target_os = "linux")]
                Some(path) => {
                    let sizes = self
                        .single_info
                        .as_ref()
                        .filter(|i| !i.is_encrypted && !i.page_sizes_pt.is_empty())
                        .map(|i| i.page_sizes_pt.clone());
                    self.viewer.open_with_sizes(path, sizes);
                }
                #[cfg(not(target_os = "linux"))]
                Some(path) => self.viewer.open(path),
                None => self.viewer.clear(),
            }
        }
        if let Some(info) = &self.single_info {
            self.viewer.set_bookmarks(info.bookmarks.clone());
        }
    }

    pub(super) fn ui_pdf_to_text(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::PdfToText,
            "PDF to Text",
            "Extract readable text from all pages into a clean .txt file.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    ui.label(theme::type_body_secondary(
                        "Extracts text page-by-page using offline pure-Rust parsing.",
                        t,
                    ));
                    ui.add_space(SP_16);
                    if ui_kit::primary_button(
                        ui,
                        "Extract & Save .txt",
                        this.single_pdf.is_some(),
                        true,
                    )
                    .clicked()
                    {
                        if let Err(err) = this.validate_for_save(Tool::PdfToText) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            let default_name = this
                                .single_pdf
                                .as_ref()
                                .and_then(|p| p.file_stem())
                                .and_then(|s| s.to_str())
                                .map(|s| format!("{}_text.txt", s))
                                .unwrap_or_else(|| "extracted.txt".to_string());
                            let initial = this.last_used_dir.clone();
                            this.open_dialog(move || {
                                let mut d = rfd::FileDialog::new()
                                    .set_title("Save Extracted Text")
                                    .set_file_name(&default_name)
                                    .add_filter("Text File", &["txt"]);
                                if let Some(dir) = initial {
                                    d = d.set_directory(dir);
                                }
                                DialogResult::File(DialogTarget::SavePdfToText, d.save_file())
                            });
                        }
                    }
                });
            },
        );
    }
}
