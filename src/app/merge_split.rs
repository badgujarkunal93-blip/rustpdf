use super::*;

impl RustPdfApp {
    pub(super) fn ui_merge(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::Merge,
            "Merge PDF",
            "Combine multiple PDFs into one document.",
        );
        ui.add_space(SP_16);
        if !matches!(self.status, StatusMessage::Idle) {
            self.ui_status_banner(ui, ui.available_width());
            ui.add_space(SP_12);
        }

        let files_snapshot = self.merge_files.clone();
        for p in &files_snapshot {
            self.request_file_meta(p, true);
        }
        while self.merge_ranges.len() < self.merge_files.len() {
            self.merge_ranges.push(String::new());
        }

        // Validate per-file page ranges inline
        let mut invalid_reason: Option<String> = None;
        let mut total_pages = 0usize;
        for (i, p) in self.merge_files.iter().enumerate() {
            let max_p = self.merge_page_counts.get(p).copied().unwrap_or(0);
            let rng = self.merge_ranges.get(i).map(|s| s.trim()).unwrap_or("");
            if rng.is_empty() {
                total_pages += max_p;
            } else if max_p > 0 {
                match pdf_engine::parse_page_ranges(rng, max_p as u32) {
                    Ok(v) => total_pages += v.len(),
                    Err(e) => {
                        if invalid_reason.is_none() {
                            invalid_reason = Some(format!("File {}: {}", i + 1, e));
                        }
                    }
                }
            }
        }
        let can_merge = !self.merge_files.is_empty() && invalid_reason.is_none();

        let file_count = self.merge_files.len();
        let mut merge_err_copy = invalid_reason.clone();
        let mut trigger_save = false;

        ui_kit::tool_workspace(
            ui,
            "Merge Summary",
            |ui| {
                if self.merge_files.is_empty() {
                    let h = ui.available_height().clamp(260.0, 380.0);
                    if ui_kit::drop_zone(
                        ui,
                        ui.available_width(),
                        h,
                        "Drop PDFs here",
                        "Choose two or more PDFs to combine",
                    ) {
                        self.pick_merge_pdfs_async();
                    }
                } else {
                    ui_kit::toolbar(ui, |ui| {
                        if ui_kit::ghost_button_with_icon(
                            ui,
                            Some(UiIcon::Plus),
                            "Add PDFs",
                            false,
                            true,
                        )
                        .clicked()
                        {
                            self.pick_merge_pdfs_async();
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
                            self.pending_clear_queue = Some(ClearQueueKind::Merge);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(theme::type_muted("Drag rows or use arrows to reorder", t));
                        });
                    });
                    ui.add_space(SP_8);

                    let mut swap: Option<(usize, usize)> = None;
                    let mut move_pair: Option<(usize, usize)> = None;
                    let mut remove_idx: Option<usize> = None;
                    let len = self.merge_files.len();

                    let list_height =
                        (ui.ctx().screen_rect().height() - theme::TOPBAR_H - 190.0).max(320.0);
                    egui::ScrollArea::vertical()
                        .id_salt("merge_files_scroll")
                        .max_height(list_height)
                        .min_scrolled_height(list_height)
                        .auto_shrink([false, false])
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                        )
                        .show(ui, |ui| {
                            for i in 0..len {
                                let path = self.merge_files[i].clone();
                                let fname = path
                                    .file_name()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("file.pdf");
                                let meta = self.file_meta_cache.get(&path);
                                let page_cnt =
                                    self.merge_page_counts.get(&path).copied().unwrap_or(0);
                                let size_txt = meta
                                    .map(|m| pdf_engine::format_bytes(m.size_bytes))
                                    .unwrap_or_default();
                                let meta_line = match (page_cnt, size_txt.is_empty()) {
                                    (0, true) => "Inspecting…".to_string(),
                                    (0, false) => size_txt,
                                    (n, true) => format!("{} pp", n),
                                    (n, false) => format!("{} pp · {}", n, size_txt),
                                };
                                let rng_err = {
                                    let r = self.merge_ranges[i].trim();
                                    if !r.is_empty() && page_cnt > 0 {
                                        pdf_engine::parse_page_ranges(r, page_cnt as u32)
                                            .err()
                                            .map(|e| e.to_string())
                                    } else {
                                        None
                                    }
                                };
                                let badge = if meta.is_some_and(|m| !m.exists) {
                                    Some(("Missing", ToastKind::Error))
                                } else {
                                    None
                                };
                                let row_out = ui_kit::file_row(
                                    ui,
                                    i,
                                    len,
                                    ui_kit::FileRow {
                                        name: fname,
                                        full_path: &path.display().to_string(),
                                        meta: &meta_line,
                                        badge,
                                        reorderable: true,
                                    },
                                );
                                if row_out.remove {
                                    remove_idx = Some(i);
                                }
                                if row_out.move_up {
                                    swap = Some((i, i - 1));
                                }
                                if row_out.move_down {
                                    swap = Some((i, i + 1));
                                }

                                let row_rect = row_out.rect;
                                let item_rect = row_rect;
                                // Restrict reordering to the file row; the range editor must retain text focus.
                                let drag_resp = ui.interact(
                                    row_rect,
                                    ui.id().with(("merge_drag", i)),
                                    Sense::drag(),
                                );
                                // Keep the range override available through a subtle inline editor.
                                ui.horizontal(|ui| {
                                    ui.add_space(SP_24);
                                    ui.label(theme::type_muted("Pages", t));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.merge_ranges[i])
                                            .hint_text("All pages, e.g. 1-3, 5")
                                            .desired_width(220.0),
                                    );
                                    if let Some(err) = rng_err {
                                        ui.label(theme::type_error(err, t));
                                    }
                                });
                                if drag_resp.drag_started() {
                                    self.merge_drag_idx = Some(i);
                                }
                                if let Some(src) = self.merge_drag_idx {
                                    if src != i && ui.rect_contains_pointer(item_rect) {
                                        ui.painter().line_segment(
                                            [
                                                Pos2::new(item_rect.left(), item_rect.top()),
                                                Pos2::new(item_rect.right(), item_rect.top()),
                                            ],
                                            Stroke::new(2.0_f32, t.accent),
                                        );
                                        if ui.input(|inp| inp.pointer.any_released()) {
                                            move_pair = Some((src, i));
                                        }
                                    }
                                }
                                ui.add_space(SP_8);
                            }
                        });
                    if ui.input(|inp| inp.pointer.any_released()) && move_pair.is_none() {
                        self.merge_drag_idx = None;
                    }
                    if let Some((src, dst)) = move_pair {
                        if src < self.merge_files.len() && dst < self.merge_files.len() {
                            let item = self.merge_files.remove(src);
                            let rng = self.merge_ranges.remove(src);
                            self.merge_files.insert(dst, item);
                            self.merge_ranges.insert(dst, rng);
                        }
                        self.merge_drag_idx = None;
                    }
                    if let Some((a, b)) = swap {
                        self.merge_files.swap(a, b);
                        self.merge_ranges.swap(a, b);
                    }
                    if let Some(r) = remove_idx {
                        self.merge_files.remove(r);
                        self.merge_ranges.remove(r);
                    }
                }
            },
            |ui| {
                ui.label(theme::type_body(
                    format!(
                        "{} file{} queued",
                        file_count,
                        if file_count == 1 { "" } else { "s" }
                    ),
                    t,
                ));
                ui.label(theme::type_body_strong(
                    format!("Total pages: {}", total_pages),
                    t,
                ));
                ui.add_space(SP_12);
                ui.label(theme::type_muted(
                    "Files stay on your device. Drag rows to change order, or enter optional per-file page ranges.",
                    t,
                ));
                if let Some(err) = merge_err_copy.take() {
                    ui.add_space(SP_8);
                    ui.label(theme::type_error(err, t));
                }
            },
            |ui| {
                if ui_kit::primary_button(ui, "Merge & Save PDF", can_merge, true).clicked() {
                    trigger_save = true;
                }
            },
        );

        if trigger_save {
            if let Err(err) = self.validate_for_save(Tool::Merge) {
                self.status = StatusMessage::Error(err);
            } else {
                self.save_pdf_dialog(DialogTarget::SaveMerge, "merged.pdf");
            }
        }
    }

    pub(super) fn ui_split(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::Split,
            "Split PDF",
            "Split by page range, burst every page, every N pages, file size, or bookmarks.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| this.single_pdf_panel(ui, w),
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    ui.label(theme::type_section_title("Split Mode", t));
                    ui.add_space(SP_8);
                    let modes = [
                        (0, "Page Ranges", "Extract specific pages (e.g. 1-3, 5)"),
                        (
                            1,
                            "Burst All Pages",
                            "Export every page as an individual PDF",
                        ),
                        (2, "Every N Pages", "Split into fixed-size page chunks"),
                        (
                            3,
                            "By File Size",
                            "Approximate target max size per file (KB)",
                        ),
                        (4, "By Bookmarks", "Split at top-level PDF outline chapters"),
                    ];
                    for (idx, title, desc) in modes {
                        if Self::option_tile(ui, this.split_mode_idx == idx, title, desc) {
                            this.split_mode_idx = idx;
                            this.split_burst_all = idx == 1;
                        }
                        ui.add_space(SP_4);
                    }
                    ui.add_space(SP_12);
                    match this.split_mode_idx {
                        0 => {
                            let err = this.single_info.as_ref().and_then(|info| {
                                if this.page_ranges.trim().is_empty() {
                                    None
                                } else {
                                    pdf_engine::parse_page_ranges(
                                        &this.page_ranges,
                                        info.page_count as u32,
                                    )
                                    .err()
                                    .map(|e| e.to_string())
                                }
                            });
                            ui_kit::text_input(
                                ui,
                                "Page ranges",
                                &mut this.page_ranges,
                                "e.g. 1-3, 5, 7-9",
                                Some("Only selected pages will be saved."),
                                err.as_deref(),
                            );
                        }
                        2 => {
                            ui.add(
                                egui::DragValue::new(&mut this.split_every_n)
                                    .range(1..=500)
                                    .prefix("Pages per file: "),
                            );
                        }
                        3 => {
                            ui.add(
                                egui::DragValue::new(&mut this.split_size_kb)
                                    .range(64..=100_000)
                                    .prefix("Max KB per file: "),
                            );
                        }
                        4 => {
                            let bm_cnt = this
                                .single_info
                                .as_ref()
                                .map(|i| i.bookmarks.len())
                                .unwrap_or(0);
                            if bm_cnt > 0 {
                                ui.label(theme::type_caption(
                                    format!("{} bookmark(s) detected.", bm_cnt),
                                    t,
                                ));
                            } else {
                                ui.label(theme::type_error("No bookmarks found in this PDF.", t));
                            }
                        }
                        _ => {}
                    }
                    ui.add_space(SP_16);
                    let lbl = if this.split_mode_idx == 0 {
                        "Split & Save PDF"
                    } else {
                        "Choose Folder & Split"
                    };
                    let can_go = this.single_pdf.is_some()
                        && (this.split_mode_idx != 0
                            || this.validate_for_save(Tool::Split).is_ok());
                    if ui_kit::primary_button(ui, lbl, can_go, true).clicked() {
                        if this.split_mode_idx == 0 {
                            if let Err(err) = this.validate_for_save(Tool::Split) {
                                this.status = StatusMessage::Error(err);
                            } else {
                                this.save_pdf_dialog(DialogTarget::SaveSplit, "split.pdf");
                            }
                        } else if let Err(err) = this.require_single_pdf() {
                            this.status = StatusMessage::Error(err);
                        } else if this.split_mode_idx == 1 {
                            this.pick_folder_dialog(DialogTarget::BurstDir);
                        } else {
                            this.pick_folder_dialog(DialogTarget::SplitOutDir);
                        }
                    }
                });
            },
        );
    }
}
