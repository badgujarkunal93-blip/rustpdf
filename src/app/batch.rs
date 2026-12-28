use super::*;

impl RustPdfApp {
    fn pick_batch_pdfs_async(&mut self) {
        let initial = self.last_used_dir.clone();
        self.open_dialog(move || {
            let mut d = rfd::FileDialog::new()
                .set_title("Add PDFs to Batch Queue")
                .add_filter("PDF", &["pdf"]);
            if let Some(dir) = initial {
                d = d.set_directory(dir);
            }
            DialogResult::Files(DialogTarget::BatchAdd, d.pick_files())
        });
    }

    pub(super) fn ui_batch_workspace(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::section_header(
            ui,
            LibraryIcon::Batch,
            "Batch processing",
            "Run the same PDF task on multiple files at once.",
        );
        ui.add_space(SP_16);
        if !matches!(self.status, StatusMessage::Idle) {
            self.ui_status_banner(ui, ui.available_width());
            ui.add_space(SP_12);
        }

        // Tool selector bar matching reference
        let batch_tools = [
            (
                Tool::Compress,
                "Compress PDF",
                "Shrink file size offline while keeping good quality.",
            ),
            (
                Tool::Rotate,
                "Rotate PDF Pages",
                "Rotate every page of each queued PDF.",
            ),
            (
                Tool::Unlock,
                "Unlock PDF",
                "Remove password protection using a shared password.",
            ),
            (
                Tool::RemoveMetadata,
                "Remove Metadata",
                "Wipe Author, Info, and XMP tags from each PDF.",
            ),
            (
                Tool::Watermark,
                "Add Watermark",
                "Stamp the same text or image watermark onto each PDF.",
            ),
        ];
        let mut tool_idx = batch_tools
            .iter()
            .position(|(tl, _, _)| *tl == self.batch_tool)
            .unwrap_or(0);
        let labels: Vec<&str> = batch_tools.iter().map(|(_, l, _)| *l).collect();

        ui.horizontal(|ui| {
            ui.label(theme::type_body_strong("Tool", t));
            if ui_kit::select_input(ui, "batch_tool_select", "", &labels, &mut tool_idx, 200.0) {
                self.batch_tool = batch_tools[tool_idx].0;
            }
            ui.add_space(SP_8);
            ui.label(theme::type_caption(batch_tools[tool_idx].2, t));
        });

        // Inline tool-specific batch options
        match self.batch_tool {
            Tool::Rotate => {
                ui.add_space(SP_8);
                let degs = ["90° CW", "180°", "270° CCW"];
                let mut di = match self.bulk_rotate_deg {
                    180 => 1,
                    270 => 2,
                    _ => 0,
                };
                ui.horizontal(|ui| {
                    ui.label(theme::type_caption("Rotation:", t));
                    if ui_kit::segmented_control(ui, "batch_rot_seg", &degs, &mut di) {
                        self.bulk_rotate_deg = match di {
                            1 => 180,
                            2 => 270,
                            _ => 90,
                        };
                    }
                });
            }
            Tool::Unlock => {
                ui.add_space(SP_8);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width().min(360.0));
                    ui_kit::password_input(
                        ui,
                        "Shared password",
                        &mut self.sec_unlock_pw,
                        &mut self.sec_show_pw,
                        "Password for encrypted PDFs",
                        None,
                    );
                });
            }
            Tool::Compress => {
                ui.add_space(SP_8);
                ui.horizontal(|ui| {
                    ui.label(theme::type_caption("JPEG quality:", t));
                    ui_kit::slider(ui, egui::Slider::new(&mut self.compress_quality, 20..=95));
                    ui.checkbox(&mut self.compress_strip_meta, "Strip metadata");
                });
            }
            Tool::Watermark => {
                ui.add_space(SP_8);
                ui.horizontal(|ui| {
                    ui.label(theme::type_caption("Text:", t));
                    ui.add(
                        ui_kit::single_line(&mut self.wm_text)
                            .hint_text("CONFIDENTIAL")
                            .margin(egui::Margin::symmetric(10, 6))
                            .desired_width(220.0),
                    );
                });
            }
            _ => {}
        }

        ui.add_space(SP_16);
        let avail_w = ui.available_width();
        if ui_kit::drop_zone(
            ui,
            avail_w,
            150.0,
            "Drop files here",
            "Click to browse for PDF files",
        ) {
            self.pick_batch_pdfs_async();
        }

        ui.add_space(SP_16);
        let queue_snapshot = self.batch_files.clone();
        for p in &queue_snapshot {
            self.request_file_meta(p, true);
        }

        let mut remove_idx: Option<usize> = None;
        ui_kit::card(ui, SP_16 as i8, |ui| {
            ui.set_width((avail_w - SP_32 - 2.0).max(240.0));
            ui.horizontal(|ui| {
                ui.label(theme::type_section_title(
                    format!(
                        "{} file{} queued",
                        self.batch_files.len(),
                        if self.batch_files.len() == 1 { "" } else { "s" }
                    ),
                    t,
                ));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !self.batch_files.is_empty()
                        && !self.batch_running
                        && ui_kit::ghost_button_with_icon(
                            ui,
                            Some(UiIcon::Trash),
                            "Clear queue",
                            false,
                            true,
                        )
                        .clicked()
                    {
                        self.pending_clear_queue = Some(ClearQueueKind::Batch);
                    }
                    if ui_kit::secondary_button_with_icon(
                        ui,
                        Some(UiIcon::AddFile),
                        "Add PDFs",
                        !self.batch_running,
                        false,
                    )
                    .clicked()
                    {
                        self.pick_batch_pdfs_async();
                    }
                });
            });
            ui.add_space(SP_12);

            if self.batch_files.is_empty() {
                ui.label(theme::type_muted(
                    "No files queued yet. Drop PDFs above or click Add PDFs.",
                    t,
                ));
            } else {
                // Table header row
                let tbl_w = ui.available_width();
                let header_rect = ui
                    .allocate_exact_size(Vec2::new(tbl_w, 28.0), Sense::hover())
                    .0;
                ui.painter().rect_filled(
                    header_rect,
                    CornerRadius::same(theme::RADIUS_CONTROL),
                    t.surface_subtle,
                );
                let col_idx = header_rect.left() + 10.0;
                let col_name = header_rect.left() + 36.0;
                let col_pages = header_rect.left() + (tbl_w * 0.44).max(180.0);
                let col_size = col_pages + 66.0;
                let col_status = col_size + 78.0;
                let col_prog = col_status + 114.0;
                for (x, lbl) in [
                    (col_idx, "#"),
                    (col_name, "File name"),
                    (col_pages, "Pages"),
                    (col_size, "Size"),
                    (col_status, "Status"),
                    (col_prog, "Progress"),
                ] {
                    ui.painter().text(
                        Pos2::new(x, header_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        lbl,
                        theme::font_caption(),
                        t.text_secondary,
                    );
                }
                ui.add_space(SP_4);

                egui::ScrollArea::vertical()
                    .id_salt("batch_queue_scroll")
                    .max_height(280.0)
                    .show(ui, |ui| {
                        for (i, path) in self.batch_files.iter().enumerate() {
                            let fname = path
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("file.pdf");
                            let meta = self.file_meta_cache.get(path);
                            let pages_txt = meta
                                .and_then(|m| m.page_count)
                                .map(|n| n.to_string())
                                .unwrap_or_else(|| "—".to_string());
                            let size_txt = meta
                                .map(|m| {
                                    if m.exists {
                                        pdf_engine::format_bytes(m.size_bytes)
                                    } else {
                                        "Missing".into()
                                    }
                                })
                                .unwrap_or_else(|| "—".to_string());
                            let (status_lbl, status_kind, status_tip, pct, bar_col) =
                                match self.batch_statuses.get(i) {
                                    Some(pdf_engine::BatchStatus::Running) => (
                                        "Processing",
                                        ToastKind::Info,
                                        String::new(),
                                        0.55_f32,
                                        t.accent,
                                    ),
                                    Some(pdf_engine::BatchStatus::Done(msg)) => (
                                        "Complete",
                                        ToastKind::Success,
                                        msg.clone(),
                                        1.0_f32,
                                        t.success,
                                    ),
                                    Some(pdf_engine::BatchStatus::Failed(e)) => {
                                        let l = if e == "Cancelled" {
                                            "Cancelled"
                                        } else {
                                            "Failed"
                                        };
                                        (l, ToastKind::Error, e.clone(), 0.0_f32, t.error)
                                    }
                                    _ => (
                                        "Pending",
                                        ToastKind::Warning,
                                        String::new(),
                                        0.0_f32,
                                        t.border_strong,
                                    ),
                                };
                            let row_h = 38.0;
                            let (rr, _) =
                                ui.allocate_exact_size(Vec2::new(tbl_w, row_h), Sense::hover());
                            ui.painter().text(
                                Pos2::new(rr.left() + 10.0, rr.center().y),
                                egui::Align2::LEFT_CENTER,
                                format!("{}", i + 1),
                                theme::font_caption(),
                                t.text_muted,
                            );
                            let max_nw = (col_pages - col_name - 12.0).max(80.0);
                            let shown =
                                ui_kit::ellipsize_px(ui, fname, &theme::font_body(), max_nw);
                            ui.painter().text(
                                Pos2::new(rr.left() + 36.0, rr.center().y),
                                egui::Align2::LEFT_CENTER,
                                shown,
                                theme::font_body(),
                                t.text_primary,
                            );
                            ui.painter().text(
                                Pos2::new(col_pages, rr.center().y),
                                egui::Align2::LEFT_CENTER,
                                pages_txt,
                                theme::font_caption(),
                                t.text_secondary,
                            );
                            ui.painter().text(
                                Pos2::new(col_size, rr.center().y),
                                egui::Align2::LEFT_CENTER,
                                size_txt,
                                theme::font_caption(),
                                t.text_secondary,
                            );

                            let (sfg, sbg, sbd) = match status_kind {
                                ToastKind::Success => (t.success, t.success_bg, t.success_border),
                                ToastKind::Error => (t.error, t.error_bg, t.error_border),
                                ToastKind::Info => (t.info, t.info_bg, t.info_border),
                                ToastKind::Warning => {
                                    (t.text_secondary, t.surface_subtle, t.border)
                                }
                            };
                            let pill_r = Rect::from_min_size(
                                Pos2::new(col_status, rr.center().y - 10.0),
                                Vec2::new(82.0, 20.0),
                            );
                            ui.painter().rect(
                                pill_r,
                                CornerRadius::same(10),
                                sbg,
                                Stroke::new(1.0_f32, sbd),
                                StrokeKind::Middle,
                            );
                            ui.painter().text(
                                pill_r.center(),
                                egui::Align2::CENTER_CENTER,
                                status_lbl,
                                theme::font_micro(),
                                sfg,
                            );
                            if !status_tip.is_empty() {
                                ui.interact(
                                    pill_r,
                                    ui.id().with(("batch_st_tip", i)),
                                    Sense::hover(),
                                )
                                .on_hover_text(status_tip);
                            }

                            let bar_w = (rr.right() - col_prog - 78.0).clamp(40.0, 140.0);
                            let pct_txt = format!("{}%", (pct * 100.0).round() as u32);
                            ui.painter().text(
                                Pos2::new(col_prog, rr.center().y),
                                egui::Align2::LEFT_CENTER,
                                pct_txt,
                                theme::font_micro(),
                                t.text_secondary,
                            );
                            let track_r = Rect::from_min_size(
                                Pos2::new(col_prog + 36.0, rr.center().y - 3.0),
                                Vec2::new(bar_w, 6.0),
                            );
                            ui.painter().rect_filled(
                                track_r,
                                CornerRadius::same(3),
                                t.surface_subtle,
                            );
                            if pct > 0.01 {
                                ui.painter().rect_filled(
                                    Rect::from_min_size(
                                        track_r.min,
                                        Vec2::new(track_r.width() * pct, 6.0),
                                    ),
                                    CornerRadius::same(3),
                                    bar_col,
                                );
                            }

                            let rem_r = Rect::from_center_size(
                                Pos2::new(rr.right() - 16.0, rr.center().y),
                                Vec2::splat(26.0),
                            );
                            let rem_resp = ui
                                .interact(
                                    rem_r,
                                    ui.id().with(("batch_rem", i)),
                                    if self.batch_running {
                                        Sense::hover()
                                    } else {
                                        Sense::click()
                                    },
                                )
                                .on_hover_text("Remove from queue");
                            if rem_resp.hovered() && !self.batch_running {
                                ui.painter().rect_filled(
                                    rem_r,
                                    CornerRadius::same(theme::RADIUS_CONTROL),
                                    t.error_bg,
                                );
                            }
                            icons::paint_ui_icon(
                                ui.painter(),
                                rem_r.shrink(6.0),
                                UiIcon::X,
                                if self.batch_running {
                                    t.text_muted
                                } else if rem_resp.hovered() {
                                    t.error
                                } else {
                                    t.text_secondary
                                },
                            );
                            if rem_resp.clicked() && !self.batch_running {
                                remove_idx = Some(i);
                            }

                            let line_r = Rect::from_min_size(
                                Pos2::new(rr.left(), rr.bottom() - 1.0),
                                Vec2::new(tbl_w, 1.0),
                            );
                            ui.painter().rect_filled(line_r, 0.0, t.border);
                        }
                    });
            }
        });
        if let Some(ri) = remove_idx {
            self.batch_files.remove(ri);
            if ri < self.batch_statuses.len() {
                self.batch_statuses.remove(ri);
            }
        }

        // Bottom output folder & Start / Cancel controls
        ui.add_space(SP_16);
        ui.horizontal(|ui| {
            ui.label(theme::type_body_strong("Output folder", t));
            let dir_txt = self
                .batch_out_dir
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "Select output folder…".to_string());
            Frame::new()
                .fill(t.surface)
                .stroke(t.hairline())
                .corner_radius(CornerRadius::same(theme::RADIUS_CONTROL))
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    let mw = (ui.available_width() - 280.0).clamp(160.0, 460.0);
                    let shown = ui_kit::ellipsize_px(ui, &dir_txt, &theme::font_caption(), mw);
                    ui.label(theme::type_caption(shown, t))
                        .on_hover_text(&dir_txt);
                });
            if ui_kit::icon_button(
                ui,
                theme::CONTROL_H,
                false,
                !self.batch_running,
                false,
                "Browse output folder",
                |p, r, c| {
                    icons::paint_ui_icon(p, r, UiIcon::Folder, c);
                },
            )
            .clicked()
            {
                self.pick_folder_dialog(DialogTarget::BatchOutDir);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let can_start = !self.batch_files.is_empty() && !self.batch_running;
                if ui_kit::primary_button_with_icon(
                    ui,
                    Some(UiIcon::Play),
                    "Start batch",
                    can_start,
                    false,
                )
                .clicked()
                {
                    if let Some(dir) = self.batch_out_dir.clone() {
                        self.start_batch_job(dir);
                    } else {
                        self.pick_folder_dialog(DialogTarget::BatchOutDir);
                    }
                }
                if ui_kit::secondary_button(
                    ui,
                    "Cancel",
                    self.batch_running && !self.batch_cancelling,
                )
                .clicked()
                {
                    if let Some(flag) = &self.batch_cancel {
                        flag.store(true, Ordering::Relaxed);
                        self.batch_cancelling = true;
                    }
                }
            });
        });
    }

    pub(super) fn start_batch_job(&mut self, out_dir: PathBuf) {
        if self.batch_files.is_empty() || self.batch_running {
            return;
        }
        let files = self.batch_files.clone();
        self.batch_statuses = vec![pdf_engine::BatchStatus::Pending; files.len()];
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.batch_rx = Some(rx);
        self.batch_cancel = Some(Arc::clone(&cancel));
        self.batch_cancelling = false;
        self.batch_running = true;
        self.status = StatusMessage::Idle;

        let tool = self.batch_tool;
        let quality = self.compress_quality;
        let max_dim = if self.compress_max_dim > 0 {
            Some(self.compress_max_dim)
        } else {
            None
        };
        let strip_meta = self.compress_strip_meta;
        let deg = self.bulk_rotate_deg;
        let unlock_pw = self.sec_unlock_pw.clone();
        let wm_cfg = pdf_engine::WatermarkConfig {
            text: self.wm_text.clone(),
            image_path: self.wm_image.clone(),
            font_size: self.wm_font_size,
            angle_deg: self.wm_angle,
            opacity: self.wm_opacity,
            color_rgb: self.wm_color,
            position: self.wm_position,
            page_range: self.wm_range.clone(),
            image_scale: self.wm_image_scale,
        };

        if let Err(err) = std::thread::Builder::new().spawn(move || {
            let job_cancel = Arc::clone(&cancel);
            pdf_engine::run_batch_parallel_cancellable(
                &files,
                cancel,
                move |path| {
                    let stem = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("output");
                    let out = out_dir.join(format!("{}_batch.pdf", stem));
                    match tool {
                        Tool::Compress => {
                            let (b, a) = pdf_engine::compress_pdf_advanced_cancellable(
                                path,
                                &out,
                                quality,
                                max_dim,
                                None,
                                strip_meta,
                                Some(&job_cancel),
                            )?;
                            Ok(format!(
                                "{} -> {}",
                                pdf_engine::format_bytes(b),
                                pdf_engine::format_bytes(a)
                            ))
                        }
                        Tool::Rotate => {
                            let n = pdf_engine::rotate_pages_bulk_cancellable(
                                path,
                                &out,
                                "",
                                deg,
                                Some(&job_cancel),
                            )?;
                            Ok(format!("Rotated {} pages", n))
                        }
                        Tool::Unlock => {
                            pdf_engine::unlock_pdf_cancellable(
                                path,
                                &out,
                                &unlock_pw,
                                Some(&job_cancel),
                            )?;
                            Ok("Unlocked".to_string())
                        }
                        Tool::RemoveMetadata => {
                            pdf_engine::remove_metadata_cancellable(path, &out, Some(&job_cancel))?;
                            Ok("Metadata removed".to_string())
                        }
                        Tool::Watermark => {
                            let n = pdf_engine::add_watermark_advanced_cancellable(
                                path,
                                &out,
                                &wm_cfg,
                                Some(&job_cancel),
                            )?;
                            Ok(format!("Watermarked {} pages", n))
                        }
                        _ => Err(anyhow::anyhow!("Batch mode not supported for this tool.")),
                    }
                },
                move |idx, status| {
                    let _ = tx.send((idx, status));
                },
            );
        }) {
            self.batch_rx = None;
            self.batch_cancel = None;
            self.batch_running = false;
            self.batch_statuses.fill(pdf_engine::BatchStatus::Failed(
                "Batch could not start.".into(),
            ));
            self.status = StatusMessage::Error(format!("Could not start batch. {err}"));
        }
    }
}
