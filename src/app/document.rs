use super::*;

impl RustPdfApp {
    pub(super) fn ui_flatten(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::Flatten,
            "Flatten PDF",
            "Strip interactive AcroForm fields & annotations cleanly.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    ui.label(theme::type_body_secondary(
                        "Bakes form/annotation appearances into page content and removes interactive widgets.",
                        t,
                    ));
                    ui.add_space(SP_16);
                    if ui_kit::primary_button(
                        ui,
                        "Flatten & Save",
                        this.single_pdf.is_some(),
                        true,
                    )
                    .clicked()
                    {
                        if let Err(err) = this.validate_for_save(Tool::Flatten) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SaveFlatten, "flattened.pdf");
                        }
                    }
                });
            },
        );
    }

    pub(super) fn ui_remove_metadata(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::RemoveMeta,
            "Remove PDF Metadata",
            "Wipe /Info and XMP metadata tags for privacy.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    ui.label(theme::type_body_secondary(
                        "Strips Title, Author, Subject, Creator, Producer, PieceInfo, and XMP streams.",
                        t,
                    ));
                    ui.add_space(SP_16);
                    if ui_kit::primary_button(ui, "Strip Metadata & Save", this.single_pdf.is_some(), true).clicked() {
                        if let Err(err) = this.validate_for_save(Tool::RemoveMetadata) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SaveRemoveMeta, "clean.pdf");
                        }
                    }
                });
            },
        );
    }

    pub(super) fn ui_edit_metadata(&mut self, ui: &mut egui::Ui) {
        ui_kit::tool_header(
            ui,
            IconKind::EditMeta,
            "Edit PDF Metadata",
            "Inspect document stats and update Title, Author, Keywords.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    ui_kit::text_input(
                        ui,
                        "Title",
                        &mut this.meta_edit.title,
                        "Document title",
                        None,
                        None,
                    );
                    ui.add_space(SP_8);
                    ui_kit::text_input(
                        ui,
                        "Author",
                        &mut this.meta_edit.author,
                        "Author name",
                        None,
                        None,
                    );
                    ui.add_space(SP_8);
                    ui_kit::text_input(
                        ui,
                        "Subject",
                        &mut this.meta_edit.subject,
                        "Subject",
                        None,
                        None,
                    );
                    ui.add_space(SP_8);
                    ui_kit::text_input(
                        ui,
                        "Keywords",
                        &mut this.meta_edit.keywords,
                        "Comma-separated keywords",
                        None,
                        None,
                    );
                    ui.add_space(SP_8);
                    ui_kit::text_input(
                        ui,
                        "Creator",
                        &mut this.meta_edit.creator,
                        "Creator application",
                        None,
                        None,
                    );
                    ui.add_space(SP_8);
                    ui_kit::text_input(
                        ui,
                        "Producer",
                        &mut this.meta_edit.producer,
                        "PDF producer",
                        None,
                        None,
                    );
                    ui.add_space(SP_16);
                    if ui_kit::primary_button(ui, "Save Metadata", this.single_pdf.is_some(), true)
                        .clicked()
                    {
                        if let Err(err) = this.validate_for_save(Tool::EditMetadata) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SaveEditMeta, "updated.pdf");
                        }
                    }
                });
            },
        );
    }

    pub(super) fn ui_bookmarks(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::Bookmarks,
            "Edit PDF Bookmarks",
            "Define outline bookmarks pointing to target pages.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    let max_bm_page = this
                        .single_info
                        .as_ref()
                        .map(|i| i.page_count.max(1) as u32)
                        .unwrap_or(9999);
                    this.new_bm_page = this.new_bm_page.clamp(1, max_bm_page);
                    ui_kit::text_input(
                        ui,
                        "Bookmark title",
                        &mut this.new_bm_title,
                        "e.g. Chapter 1",
                        None,
                        None,
                    );
                    ui.add_space(SP_8);
                    ui.horizontal(|ui| {
                        ui.label(theme::type_caption("Target page:", t));
                        ui.add(egui::DragValue::new(&mut this.new_bm_page).range(1..=max_bm_page));
                        let can_add = !this.new_bm_title.trim().is_empty()
                            && this.new_bm_page >= 1
                            && this.new_bm_page <= max_bm_page;
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui_kit::secondary_button(ui, "+ Add", can_add).clicked() {
                                this.bookmarks
                                    .push((this.new_bm_title.trim().to_string(), this.new_bm_page));
                                this.new_bm_title.clear();
                            }
                        });
                    });
                    ui.add_space(SP_8);
                    let mut rem = None;
                    if this.bookmarks.is_empty() {
                        ui.label(theme::type_muted(
                            "No bookmarks defined. Add entries above or save to clear existing outlines.",
                            t,
                        ));
                    } else {
                        egui::ScrollArea::vertical()
                            .id_salt("bookmarks_list_scroll")
                            .max_height(260.0)
                            .show(ui, |ui| {
                                for (i, (title, p)) in this.bookmarks.iter().enumerate() {
                                    Frame::new()
                                        .fill(t.surface_subtle)
                                        .stroke(t.hairline())
                                        .corner_radius(CornerRadius::same(theme::RADIUS_CONTROL))
                                        .inner_margin(Margin::symmetric(10, 6))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui_kit::badge_pill(ui, &format!("p.{}", p), t.accent, t.accent_soft, t.accent_border);
                                                ui.add_space(SP_4);
                                                let label = ui_kit::ellipsize_px(ui, title, &theme::font_body(), (ui.available_width() - 48.0).max(1.0));
                                                ui.label(theme::type_body_strong(label, t)).on_hover_text(title);
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    if Self::action_icon_button(ui, UiIcon::Trash, true, true, "Remove bookmark") {
                                                        rem = Some(i);
                                                    }
                                                });
                                            });
                                        });
                                    ui.add_space(SP_4);
                                }
                            });
                    }
                    if let Some(r) = rem { this.bookmarks.remove(r); }
                    ui.add_space(SP_16);
                    if ui_kit::primary_button(ui, "Save Bookmarks", this.single_pdf.is_some(), true).clicked() {
                        if let Err(err) = this.validate_for_save(Tool::Bookmarks) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SaveBookmarks, "bookmarked.pdf");
                        }
                    }
                });
            },
        );
    }

    pub(super) fn ui_repair(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::Repair,
            "Repair PDF",
            "Rebuild xref tables, prune broken objects & re-serialize.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    ui.label(theme::type_body_secondary(
                        "Rebuilds object cross-references and removes orphaned/broken streams.",
                        t,
                    ));
                    ui.add_space(SP_16);
                    if ui_kit::primary_button(ui, "Repair & Save", this.single_pdf.is_some(), true)
                        .clicked()
                    {
                        if let Err(err) = this.validate_for_save(Tool::Repair) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SaveRepair, "repaired.pdf");
                        }
                    }
                });
            },
        );
    }

    pub(super) fn ui_compare(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::Compare,
            "Compare PDFs",
            "Inspect structural, metadata & per-page content differences.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    ui.label(theme::type_section_title("Second PDF", t));
                    ui.add_space(SP_8);
                    if let Some(p) = &this.second_pdf {
                        ui.label(theme::type_body_strong(
                            p.file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("second.pdf"),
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
                                this.compare_report = None;
                            }
                        });
                    } else if ui_kit::drop_zone(
                        ui,
                        ui.available_width(),
                        136.0,
                        "Select Second PDF",
                        "Click to choose the PDF to compare against",
                    ) {
                        this.pick_second_pdf_async();
                    }
                    ui.add_space(SP_16);
                    let can_go = this.single_pdf.is_some() && this.second_pdf.is_some();
                    if ui_kit::primary_button(ui, "Compare Now", can_go, true).clicked() {
                        if let Err(err) = this.validate_for_save(Tool::Compare) {
                            this.status = StatusMessage::Error(err);
                        } else if let (Some(a), Some(b)) =
                            (this.single_pdf.clone(), this.second_pdf.clone())
                        {
                            this.run_compare_async(a, b);
                        }
                    }
                });
                if let Some(rep) = &this.compare_report {
                    ui.add_space(SP_12);
                    Self::framed_panel(ui, w, |ui| {
                        ui.label(theme::type_body_strong(
                            format!(
                                "A: {} pages, {} (v{})  ·  B: {} pages, {} (v{})",
                                rep.pages_a,
                                pdf_engine::format_bytes(rep.size_a),
                                rep.version_a,
                                rep.pages_b,
                                pdf_engine::format_bytes(rep.size_b),
                                rep.version_b,
                            ),
                            t,
                        ));
                        ui.add_space(SP_8);
                        for diff in &rep.differences {
                            ui.label(theme::type_caption(format!("• {}", diff), t));
                        }
                    });
                }
            },
        );
    }

    pub(super) fn ui_web_optimize(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::WebOptimize,
            "Web Optimize PDF",
            "Compress streams and object tables for fast web loading.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    ui.label(theme::type_body_secondary(
                        "Compresses PDF content streams and object tables for smaller downloads.",
                        t,
                    ));
                    ui.add_space(SP_16);
                    if ui_kit::primary_button(
                        ui,
                        "Optimize & Save",
                        this.single_pdf.is_some(),
                        true,
                    )
                    .clicked()
                    {
                        if let Err(err) = this.validate_for_save(Tool::WebOptimize) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SaveWebOpt, "web_optimized.pdf");
                        }
                    }
                });
            },
        );
    }

    // -----------------------------------------------------------------------
    // Phase 2: PDF to Images, PDF to Text, Redact PDF, Batch Mode
    // -----------------------------------------------------------------------
}
