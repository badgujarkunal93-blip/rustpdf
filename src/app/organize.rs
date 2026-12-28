use super::*;

impl RustPdfApp {
    fn push_organize_undo(&mut self) {
        self.organize_undo.push(self.organize_pages.clone());
        if self.organize_undo.len() > 50 {
            self.organize_undo.remove(0);
        }
        self.organize_redo.clear();
    }

    fn organize_preview(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        let t = theme::tokens(ui.ctx());
        let count = self.organize_pages.len();
        self.preview_page_idx = self.preview_page_idx.min(count.saturating_sub(1));
        let Some(page) = self.organize_pages.get(self.preview_page_idx).cloned() else {
            ui.spinner();
            return;
        };
        let index = page.original_page as usize - 1;
        let zoom_id = ui.id().with("organize_zoom");
        let mut zoom = ui
            .data(|data| data.get_temp::<bool>(zoom_id))
            .unwrap_or(false);
        ui.horizontal(|ui| {
            ui.label(theme::type_card_title(
                format!("Page {} of {count}", self.preview_page_idx + 1),
                t,
            ));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui_kit::secondary_button(ui, if zoom { "Fit page" } else { "Zoom in" }, true)
                    .clicked()
                {
                    zoom = !zoom;
                    ui.data_mut(|data| data.insert_temp(zoom_id, zoom));
                }
            });
        });
        let viewport = Vec2::new(width, (height - 112.0).max(150.0));
        let resolution = self.current_preview_max_width() * if zoom { 2 } else { 1 };
        self.request_lazy_page(index, resolution);
        let (rect, _) = ui.allocate_exact_size(viewport, Sense::hover());
        ui.painter()
            .rect_filled(rect, CornerRadius::same(10), t.surface_subtle);
        let error = self
            .lazy_errors
            .get(&(self.active_doc_request_id, index, resolution));
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink(8.0)), |ui| {
            if let Some(err) = error {
                ui.label(err);
            } else if let Some(tex) = self.lazy_page_tex(index, resolution) {
                let bounds = ui.available_rect_before_wrap();
                let fitted = ui_kit::pdf_page_rect(bounds, tex.size_vec2(), page.rotation_delta);
                let size = if zoom {
                    (fitted.size() * 2.0).max(bounds.size())
                } else {
                    bounds.size()
                };
                egui::ScrollArea::both()
                    .id_salt((self.active_doc_request_id, index, zoom))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let (canvas, _) = ui.allocate_exact_size(size, Sense::hover());
                        ui_kit::paint_pdf_page(ui.painter(), canvas, tex, page.rotation_delta);
                    });
            } else {
                ui.centered_and_justified(|ui| {
                    ui.spinner();
                });
            }
        });
        ui.horizontal(|ui| {
            let ready = self.processing.is_none() && self.pending_overwrite.is_none();
            if ui_kit::primary_button(ui, "Save", ready, false).clicked() {
                self.trigger_active_tool_save();
            }
            if ui_kit::secondary_button(ui, "Save as copy", ready).clicked() {
                if let Err(err) = self.validate_for_save(Tool::Organize) {
                    self.status = StatusMessage::Error(err);
                } else {
                    self.save_pdf_dialog(
                        DialogTarget::SaveOrganize(self.active_doc_request_id),
                        "organized.pdf",
                    );
                }
            }
            if width > 430.0 {
                ui.label(theme::type_caption(
                    format!("Original page {}", page.original_page),
                    t,
                ));
            }
            if width > 720.0 {
                let removed = self.preview_total_pages.saturating_sub(count);
                let rotated = self
                    .organize_pages
                    .iter()
                    .filter(|p| p.rotation_delta.rem_euclid(360) != 0)
                    .count();
                ui.label(theme::type_caption(
                    format!("{rotated} rotated · {removed} removed"),
                    t,
                ));
            }
        });
    }

    pub(super) fn ui_organize(&mut self, ui: &mut egui::Ui) {
        let t = crate::theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::Organize,
            "Organize PDFs",
            "Drag thumbnails to reorder, click to select, or press Space to preview.",
        );
        ui.add_space(crate::theme::SP_16);

        // Keyboard Undo / Redo (Ctrl+Z / Ctrl+Y)
        if !ui.ctx().wants_keyboard_input() {
            let (undo_k, redo_k) = ui.ctx().input(|i| {
                (
                    i.modifiers.ctrl && !i.modifiers.shift && i.key_pressed(egui::Key::Z),
                    i.modifiers.ctrl
                        && (i.key_pressed(egui::Key::Y)
                            || (i.modifiers.shift && i.key_pressed(egui::Key::Z))),
                )
            });
            if undo_k {
                if let Some(prev) = self.organize_undo.pop() {
                    self.organize_redo.push(self.organize_pages.clone());
                    self.organize_pages = prev;
                    self.organize_selected.clear();
                }
            } else if redo_k {
                if let Some(next) = self.organize_redo.pop() {
                    self.organize_undo.push(self.organize_pages.clone());
                    self.organize_pages = next;
                    self.organize_selected.clear();
                }
            }
        }

        if self.single_pdf.is_none() {
            let dz_h = ui.available_height().clamp(260.0, 420.0);
            if crate::ui_kit::drop_zone(
                ui,
                ui.available_width(),
                dz_h,
                "Drop a PDF here",
                "Reorder, rotate or remove pages",
            ) {
                self.pick_single_pdf_async();
            }
            return;
        }

        // Boxed file summary header with icon tile and quick replace action
        let (fname, fmeta) = match (&self.single_pdf, &self.single_info) {
            (Some(p), Some(info)) => (
                p.file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("document.pdf")
                    .to_string(),
                format!(
                    "{} pages  ·  {}  ·  v{}",
                    info.page_count,
                    pdf_engine::format_bytes(info.file_size_bytes),
                    info.version
                ),
            ),
            (Some(p), None) => (
                p.file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("document.pdf")
                    .to_string(),
                "Inspecting document...".to_string(),
            ),
            _ => (String::new(), String::new()),
        };
        let (change_clicked, clear_clicked) = crate::ui_kit::file_header(ui, &fname, &fmeta);
        if change_clicked {
            self.pick_single_pdf_async();
        } else if clear_clicked {
            self.clear_single_pdf();
            return;
        }
        ui.add_space(crate::theme::SP_12);

        if !matches!(self.status, StatusMessage::Idle) {
            self.ui_status_banner(ui, ui.available_width());
            ui.add_space(crate::theme::SP_12);
        }

        // Spacebar large preview modal for selected page
        let space_pressed =
            !ui.ctx().wants_keyboard_input() && ui.ctx().input(|i| i.key_pressed(egui::Key::Space));
        if space_pressed && !self.organize_selected.is_empty() {
            let modal_id = egui::Id::new("org_space_preview_open");
            let cur = ui
                .ctx()
                .data(|d| d.get_temp::<bool>(modal_id))
                .unwrap_or(false);
            ui.ctx().data_mut(|d| d.insert_temp(modal_id, !cur));
        }

        // Two-column page editor: let the canvas keep most of the workspace and
        // prevent minimum column sizes from forcing content off-screen.
        let avail_w = ui.available_width();
        let column_gap = crate::theme::SP_16;
        let left_w = (avail_w * 0.4).clamp(368.0, 620.0).min(avail_w * 0.54);
        let right_w = avail_w - left_w - column_gap;
        let body_h = ui.available_height().max(340.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = column_gap;
            // Prioritize the active page before filling the worker queue with thumbnails.
            if let Some(page) = self.organize_pages.get(self.preview_page_idx) {
                self.request_lazy_page(page.original_page as usize - 1, self.current_preview_max_width());
            }
            // LEFT COLUMN: Toolbar + Responsive Thumbnail Grid
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, body_h),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.spacing_mut().item_spacing.x = SP_8;
                    let sel_count = self.organize_selected.len();
                    let can_undo = !self.organize_undo.is_empty();
                    let can_redo = !self.organize_redo.is_empty();
                    let mut bulk_rot: Option<i32> = None;
                    let mut bulk_del = false;
                    let mut do_undo = false;
                    let mut do_redo = false;
                    let mut export_action: Option<SelectedExportAction> = None;

                    crate::ui_kit::toolbar(ui, |ui| {
                        let all = sel_count > 0 && sel_count == self.organize_pages.len();
                        let compact = left_w < 690.0;
                        ui.spacing_mut().item_spacing.x = SP_4;
                        if ui_kit::ghost_button_with_icon(
                            ui,
                            Some(UiIcon::Check),
                            if all { "Deselect all" } else { "Select all" },
                            all,
                            !self.organize_pages.is_empty(),
                        )
                        .clicked()
                        {
                            if all {
                                self.organize_selected.clear();
                            } else {
                                self.organize_selected = (0..self.organize_pages.len()).collect();
                            }
                        }
                        let action = |ui: &mut egui::Ui, icon, label, hint, enabled, danger| {
                            if compact {
                                ui_kit::icon_button(
                                    ui,
                                    32.0,
                                    false,
                                    enabled,
                                    danger,
                                    hint,
                                    |p, r, c| icons::paint_ui_icon(p, r, icon, c),
                                )
                                .clicked()
                            } else if danger {
                                ui_kit::danger_button(ui, label, enabled)
                                    .on_hover_text(hint)
                                    .clicked()
                            } else {
                                ui_kit::ghost_button_with_icon(
                                    ui,
                                    Some(icon),
                                    label,
                                    false,
                                    enabled,
                                )
                                .on_hover_text(hint)
                                .clicked()
                            }
                        };
                        if sel_count > 0 {
                            if !all
                                && action(ui, UiIcon::X, "Clear", "Clear selection", true, false)
                            {
                                self.organize_selected.clear();
                            }
                            if action(
                                ui,
                                UiIcon::RotateLeft,
                                "Rotate",
                                "Rotate selected pages left",
                                true,
                                false,
                            ) {
                                bulk_rot = Some(270);
                            }
                            bulk_del = action(
                                ui,
                                UiIcon::Trash,
                                "Delete",
                                "Delete selected pages",
                                true,
                                true,
                            );
                            ui.menu_button("Export", |ui| {
                                if ui
                                    .button("Export Selected Pages as PDF")
                                    .on_hover_text("Save the selected pages in their current order as a new PDF")
                                    .clicked()
                                {
                                    export_action = Some(SelectedExportAction::Pdf);
                                    ui.close_kind(egui::UiKind::Menu);
                                }
                                ui.separator();
                                ui.menu_button("Other formats", |ui| {
                                    if ui.button("Images (PNG)").clicked() {
                                        export_action = Some(SelectedExportAction::PngImages);
                                        ui.close_kind(egui::UiKind::Menu);
                                    }
                                    if ui.button("Images (JPG)").clicked() {
                                        export_action = Some(SelectedExportAction::JpgImages);
                                        ui.close_kind(egui::UiKind::Menu);
                                    }
                                    if ui.button("Text (.txt)").clicked() {
                                        export_action = Some(SelectedExportAction::Text);
                                        ui.close_kind(egui::UiKind::Menu);
                                    }
                                });
                            })
                            .response
                            .on_hover_text("Export selected pages");
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            do_redo =
                                action(ui, UiIcon::Redo, "Redo", "Redo (Ctrl+Y)", can_redo, false);
                            do_undo =
                                action(ui, UiIcon::Undo, "Undo", "Undo (Ctrl+Z)", can_undo, false);
                        });
                    });

                    if let Some(act) = export_action {
                        self.start_selected_export(act);
                    } else if do_undo {
                        if let Some(prev) = self.organize_undo.pop() {
                            self.organize_redo.push(self.organize_pages.clone());
                            self.organize_pages = prev;
                            self.organize_selected.clear();
                        }
                    } else if do_redo {
                        if let Some(next) = self.organize_redo.pop() {
                            self.organize_undo.push(self.organize_pages.clone());
                            self.organize_pages = next;
                            self.organize_selected.clear();
                        }
                    } else if let Some(deg) = bulk_rot {
                        self.push_organize_undo();
                        for &idx in &self.organize_selected {
                            if let Some(pt) = self.organize_pages.get_mut(idx) {
                                pt.rotation_delta = (pt.rotation_delta + deg) % 360;
                            }
                        }
                    } else if bulk_del {
                        let mut idxs: Vec<usize> = self.organize_selected.iter().copied().collect();
                        idxs.sort_unstable_by(|a, b| b.cmp(a));
                        if idxs.len() < self.organize_pages.len() {
                            self.push_organize_undo();
                            for idx in idxs {
                                if idx < self.organize_pages.len() {
                                    self.organize_pages.remove(idx);
                                }
                            }
                            self.organize_selected.clear();
                            self.organize_last_anchor = None;
                        } else {
                            self.status = StatusMessage::Error(
                                "Cannot delete every page — keep at least one page.".into(),
                            );
                        }
                    }

                    ui.add_space(crate::theme::SP_12);

                    // Responsive Thumbnail Grid inside shared card container
                    let tile_gap = crate::theme::SP_12;
                    let grid_inner_w = (left_w - crate::theme::SP_32 - 2.0).max(200.0);
                    let cols = ((grid_inner_w + tile_gap) / (140.0 + tile_gap))
                        .floor()
                        .max(1.0) as usize;
                    let tile_w = ((grid_inner_w - tile_gap * (cols as f32 - 1.0) - SP_8)
                        / cols as f32)
                        .clamp(112.0, 168.0);
                    let pointer_pos = ui.input(|i| i.pointer.interact_pos());
                    let pointer_released = ui.input(|i| i.pointer.any_released());
                    let mods = ui.input(|i| i.modifiers);

                    let mut drag_move: Option<(usize, usize)> = None;
                    let mut rot_delta: Option<(usize, i32)> = None;
                    let mut del_idx: Option<usize> = None;
                    let mut clicked_idx: Option<usize> = None;
                    let thumb_px = self.current_thumb_width();
                    let mut visible_to_request: Vec<usize> = Vec::new();
                    let org_total = self.organize_pages.len();
                    let org_snapshot = self.organize_pages.clone();
                    let grid_inner_h = (ui.available_height() - SP_32 - 2.0).max(180.0);

                    ui_kit::card(ui, crate::theme::SP_16 as i8, |ui| {
                        ui.set_width(grid_inner_w);
                        ui.set_min_height(grid_inner_h);
                        egui::ScrollArea::vertical()
                            .id_salt(("organize_grid_scroll_v2", &self.single_pdf))
                            .scroll_source(egui::scroll_area::ScrollSource { drag: false, ..Default::default() })
                            .max_height(grid_inner_h)
                            .auto_shrink([false, true])
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                            )
                            .show(ui, |ui| {
                                let mut i = 0usize;
                                while i < org_total {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = tile_gap;
                                        for _col in 0..cols {
                                            if i >= org_total {
                                                break;
                                            }
                                            let pt = &org_snapshot[i];
                                            let tex_idx =
                                                pt.original_page.saturating_sub(1) as usize;
                                            let tex = self.lazy_page_tex(tex_idx, thumb_px);
                                            let selected = self.organize_selected.contains(&i)
                                                || (self.organize_selected.is_empty() && self.preview_page_idx == i);
                                            let is_dragging = self.organize_drag_idx == Some(i)
                                                || (self.organize_selected.contains(&i)
                                                    && self
                                                        .organize_drag_idx
                                                        .is_some_and(|d| self.organize_selected.contains(&d)));

                                            let out = ui_kit::thumbnail_tile(
                                                ui,
                                                ("org_tile", i, pt.original_page),
                                                tile_w,
                                                tex,
ui_kit::ThumbnailTile{page_num: pt.original_page,rotation_deg: pt.rotation_delta,selected,is_dragging},
                                            );
                                            if ui.is_rect_visible(out.resp.rect) && tex.is_none() {
                                                visible_to_request.push(tex_idx);
                                            }

                                            if out.resp.drag_started() {
                                                self.organize_drag_idx = Some(i);
                                            }
                                            if let Some(from) = self.organize_drag_idx {
                                                if let Some(pp) = pointer_pos {
                                                    if out.resp.rect.contains(pp) && from != i {
                                                        ui.painter().line_segment(
                                                            [
                                                                out.resp.rect.left_top(),
                                                                out.resp.rect.left_bottom(),
                                                            ],
                                                            Stroke::new(2.5_f32, t.accent),
                                                        );
                                                        if pointer_released {
                                                            drag_move = Some((from, i));
                                                        }
                                                    }
                                                }
                                            }
                                            if out.clicked {
                                                clicked_idx = Some(i);
                                            }
                                            if out.rotate_left {
                                                rot_delta = Some((i, 270));
                                            }
                                            if out.rotate_right {
                                                rot_delta = Some((i, 90));
                                            }
                                            if out.delete {
                                                del_idx = Some(i);
                                            }
                                            i += 1;
                                        }
                                    });
                                    ui.add_space(SP_12);
                                }
                            });
                    });

                    for pidx in visible_to_request {
                        self.request_lazy_page(pidx, thumb_px);
                    }

                    if pointer_released {
                        self.organize_drag_idx = None;
                    }
                    if let Some(ci) = clicked_idx {
                        if mods.shift {
                            if let Some(anchor) = self.organize_last_anchor {
                                let lo = anchor.min(ci);
                                let hi = anchor.max(ci);
                                for k in lo..=hi {
                                    self.organize_selected.insert(k);
                                }
                            } else {
                                self.organize_selected.insert(ci);
                                self.organize_last_anchor = Some(ci);
                            }
                        } else if mods.ctrl || mods.command {
                            if !self.organize_selected.remove(&ci) {
                                self.organize_selected.insert(ci);
                            }
                            self.organize_last_anchor = Some(ci);
                        } else {
                            self.organize_selected.clear();
                            self.organize_selected.insert(ci);
                            self.organize_last_anchor = Some(ci);
                        }
                        self.preview_page_idx = ci;
                    }
                    if let Some((from, to)) = drag_move {
                        let before = self.organize_pages.clone();
                        if let Some(insert_at) = reorder_organize_pages(
                            &mut self.organize_pages,
                            &mut self.organize_selected,
                            from,
                            to,
                        ) {
                            self.organize_undo.push(before);
                            if self.organize_undo.len() > 50 {
                                self.organize_undo.remove(0);
                            }
                            self.organize_redo.clear();
                            self.preview_page_idx = insert_at;
                            self.organize_last_anchor = Some(insert_at);
                        }
                    } else if let Some((i, d)) = rot_delta {
                        self.push_organize_undo();
                        self.preview_page_idx = i;
                        self.organize_pages[i].rotation_delta =
                            (self.organize_pages[i].rotation_delta + d) % 360;
                    } else if let Some(d) = del_idx {
                        if self.organize_pages.len() > 1 {
                            self.push_organize_undo();
                            self.organize_pages.remove(d);
                            self.organize_selected.clear();
                            self.organize_last_anchor = None;
                            if d < self.preview_page_idx {
                                self.preview_page_idx -= 1;
                            }
                        } else {
                            self.status = StatusMessage::Error(
                                "Cannot delete the last remaining page.".into(),
                            );
                        }
                    }
                },
            );

            ui.allocate_ui_with_layout(
                Vec2::new(right_w, body_h),
                Layout::top_down(Align::LEFT),
                |ui| self.organize_preview(ui, right_w, body_h),
            );
        });

        // Spacebar large preview modal (lazy hi-res render for ANY page, including 41+)
        let modal_id = egui::Id::new("org_space_preview_open");
        let show_modal = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(modal_id))
            .unwrap_or(false);
        if show_modal {
            if let Some(&sel_idx) = self.organize_selected.iter().min() {
                if let Some(pt) = self.organize_pages.get(sel_idx).cloned() {
                    let hi_w = self.current_preview_max_width();
                    let tex_idx = pt.original_page.saturating_sub(1) as usize;
                    let mut close_modal = false;
                    let texture = self.lazy_page_tex(tex_idx, hi_w);
                    ui_kit::modal_card(ui.ctx(), "org_space_preview_modal", 520.0, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(theme::type_section_title(
                                format!("Page {}", pt.original_page),
                                t,
                            ));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui_kit::icon_button(
                                    ui,
                                    28.0,
                                    false,
                                    true,
                                    false,
                                    "Close (Esc / Space)",
                                    |p, r, c| {
                                        icons::paint_ui_icon(p, r, UiIcon::X, c);
                                    },
                                )
                                .clicked()
                                {
                                    close_modal = true;
                                }
                            });
                        });
                        ui.add_space(SP_12);
                        if let Some(tex) = texture {
                            let size = Vec2::new(
                                ui.available_width(),
                                (ui.ctx().screen_rect().height() * 0.7).min(720.0),
                            );
                            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                            ui_kit::paint_pdf_page(ui.painter(), rect, tex, pt.rotation_delta);
                        } else if let Some(err) =
                            self.lazy_errors
                                .get(&(self.active_doc_request_id, tex_idx, hi_w))
                        {
                            ui.label(err);
                        } else {
                            ui.label(theme::type_caption("Rendering high-resolution preview…", t));
                        }
                    });
                    if texture.is_none() {
                        self.request_lazy_page(tex_idx, hi_w);
                    }
                    if close_modal {
                        ui.ctx().data_mut(|d| d.insert_temp(modal_id, false));
                    }
                }
            }
        }
    }
}
