use super::*;

impl RustPdfApp {
    fn paint_category_panel(
        &mut self,
        ui: &mut egui::Ui,
        cat: Category,
        items: &[&ToolCardMeta],
        panel_w: f32,
    ) {
        let t = theme::tokens(ui.ctx());
        let (icon, color) = cat.style(t.dark);
        ui_kit::card(ui, 10, |ui| {
            let inner_w = panel_w - 22.0;
            ui.set_width(inner_w);
            ui.spacing_mut().item_spacing.y = 2.0;
            let (header, _) = ui.allocate_exact_size(Vec2::new(inner_w, 50.0), Sense::hover());
            let p = ui.painter();
            let center = header.left_center() + Vec2::new(22.0, 0.0);
            let soft = ui_kit::lerp_color(t.surface, color, if t.dark { 0.18 } else { 0.10 });
            p.rect_filled(Rect::from_center_size(center, Vec2::splat(36.0)), 10, soft);
            icons::paint_library(p, center, icon, 21.0, color);
            p.text(
                header.left_center() + Vec2::new(51.0, 0.0),
                egui::Align2::LEFT_CENTER,
                cat.title(),
                theme::font_card_title(),
                t.text_primary,
            );
            p.text(
                header.right_center() - Vec2::new(16.0, 0.0),
                egui::Align2::CENTER_CENTER,
                items.len().to_string(),
                theme::font_caption(),
                color,
            );
            ui.add_space(SP_4);
            let (line, _) = ui.allocate_exact_size(Vec2::new(inner_w, 1.0), Sense::hover());
            ui.painter().rect_filled(line, 0.0, t.border_soft);
            ui.add_space(SP_4);

            for meta in items {
                self.library_entry(ui, meta, inner_w, color, false);
            }
        });
    }

    fn library_entry(
        &mut self,
        ui: &mut egui::Ui,
        meta: &ToolCardMeta,
        width: f32,
        color: egui::Color32,
        tile: bool,
    ) {
        let is_fav = self.favorites.contains(&meta.tool);
        let (row_clicked, star_clicked) = ui_kit::tool_entry(
            ui,
            ("home_fav", meta.title),
            width,
            tile,
            ui_kit::ToolRow {
                icon: meta.icon,
                title: meta.title,
                description: meta.desc,
                is_fav,
                color,
            },
        );
        if star_clicked {
            if is_fav {
                self.favorites.remove(&meta.tool);
            } else {
                self.favorites.insert(meta.tool);
            }
            self.sync_config_collections();
            self.save_settings();
        } else if row_clicked {
            self.navigate_to(meta.tool);
        }
    }

    fn category_grid(
        &mut self,
        ui: &mut egui::Ui,
        cat: Category,
        items: &[&ToolCardMeta],
        width: f32,
    ) {
        let (_, color) = cat.style(theme::tokens(ui.ctx()).dark);
        let limit = if matches!(items.len(), 7 | 8) { 4 } else { 3 };
        let cols = (((width + SP_16) / (264.0 + SP_16)) as usize).clamp(1, limit);
        let rows = items.len().div_ceil(cols);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(SP_16);
            let mut remaining = items;
            for left in (1..=rows).rev() {
                let count = remaining.len().div_ceil(left);
                let (row, rest) = remaining.split_at(count);
                remaining = rest;
                let w = (width + SP_16) / count as f32 - SP_16;
                ui.horizontal_top(|ui| {
                    for meta in row {
                        self.library_entry(ui, meta, w, color, true);
                    }
                });
            }
        });
    }

    pub(super) fn ui_home(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        let avail_w = ui.available_width();

        if !matches!(self.status, StatusMessage::Idle) {
            self.ui_status_banner(ui, avail_w);
            ui.add_space(SP_20);
        }

        let q = self.search_query.trim().to_ascii_lowercase();
        let dashboard = q.is_empty() && self.home_filter == HomeFilter::All;
        if dashboard {
            if ui_kit::drop_zone_hero(ui, avail_w) {
                self.pick_single_pdf_async();
            }
            ui.add_space(SP_12);
        }

        // Active PDF preview entry point
        if let Some(active) = self.single_pdf.clone() {
            let fname = active
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("document.pdf");
            let meta_line = if let Some(info) = &self.single_info {
                format!(
                    "{} page{}  \u{2022}  {}",
                    info.page_count,
                    if info.page_count == 1 { "" } else { "s" },
                    pdf_engine::format_bytes(info.file_size_bytes)
                )
            } else {
                "Inspecting\u{2026}".to_string()
            };
            ui_kit::elevated_card(ui, SP_12 as i8, |ui| {
                ui.set_width((avail_w - SP_24 - 2.0).max(200.0));
                ui.horizontal(|ui| {
                    let (ir, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                    ui_kit::pdf_badge(ui.painter(), ir.center());
                    ui.add_space(SP_4);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(theme::type_card_title("Active PDF", t));
                        ui.label(theme::type_caption(
                            format!("{fname}  \u{2022}  {meta_line}"),
                            t,
                        ));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (rect, preview) =
                            ui.allocate_exact_size(Vec2::new(112.0, 36.0), Sense::click());
                        preview.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Preview")
                        });
                        let active = preview.hovered() || preview.has_focus();
                        let fill = if active { t.accent } else { t.accent_soft };
                        let ink = if active { t.accent_fg } else { t.accent };
                        let painter = ui.painter();
                        painter.rect_filled(rect, theme::RADIUS_CONTROL, fill);
                        if preview.has_focus() {
                            painter.rect_stroke(
                                rect,
                                theme::RADIUS_CONTROL,
                                t.focus_ring(),
                                StrokeKind::Inside,
                            );
                        }
                        let label = painter.layout_no_wrap(
                            "Preview".into(),
                            egui::FontId::proportional(14.0),
                            ink,
                        );
                        let start = rect.center().x - (label.size().x + 26.0) * 0.5;
                        icons::paint_library(
                            painter,
                            Pos2::new(start + 9.0, rect.center().y),
                            LibraryIcon::Tool(IconKind::View),
                            18.0,
                            ink,
                        );
                        let pos =
                            Pos2::new(start + 26.0, rect.center().y - label.size().y * 0.5 - 1.5);
                        painter.galley(pos, label, ink);
                        if preview
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text("Open the active PDF in View PDF")
                            .clicked()
                        {
                            self.navigate_to(Tool::View);
                        }
                    });
                });
            });
            ui.add_space(SP_24);
        }

        if dashboard {
            ui.label(theme::type_section_title("Quick actions", t));
            ui.add_space(SP_4);
            let actions = [
                (
                    IconKind::Organize,
                    "Organize pages",
                    "Reorder, rotate or delete",
                    Tool::Organize,
                ),
                (
                    IconKind::Merge,
                    "Merge PDFs",
                    "Combine files into one",
                    Tool::Merge,
                ),
                (
                    IconKind::Compress,
                    "Compress PDF",
                    "Reduce file size",
                    Tool::Compress,
                ),
                (
                    IconKind::PdfToImages,
                    "PDF to images",
                    "Export pages as images",
                    Tool::PdfToImages,
                ),
            ];
            let cols = if avail_w >= 860.0 { 4 } else { 2 };
            let gap = SP_16;
            let width = ((avail_w + gap) / cols as f32).floor() - gap;
            for row in actions.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for &(icon, title, detail, tool) in row {
                        if ui_kit::quick_action_tile(ui, width, icon, title, detail) {
                            self.navigate_to(tool);
                        }
                    }
                });
            }
            ui.add_space(SP_16);

            // 4. Recent Files (one elevated card, aligned baseline header, grid rows)
            if !self.config.recent_files.is_empty() {
                let recents: Vec<PathBuf> =
                    self.config.recent_files.iter().take(5).cloned().collect();
                for p in &recents {
                    self.request_file_meta(p, true);
                }
                ui_kit::elevated_card(ui, SP_16 as i8, |ui| {
                    ui.set_width((avail_w - SP_32 - 2.0).max(200.0));
                    ui.horizontal(|ui| {
                        ui.label(theme::type_card_title("Recent files", t));
                        ui.label(theme::type_muted(format!("{}", recents.len()), t));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui_kit::ghost_button(ui, "Clear history", false, true).clicked() {
                                self.config.recent_files.clear();
                                self.save_settings();
                            }
                        });
                    });
                    ui.add_space(SP_12);
                    let mut open_file: Option<PathBuf> = None;
                    let mut remove_file: Option<PathBuf> = None;
                    for (i, p) in recents.iter().enumerate() {
                        let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("file.pdf");
                        let (meta_txt, badge) = match self.file_meta_cache.get(p) {
                            Some(m) if !m.exists => (
                                "File not found".to_string(),
                                Some(("Missing", ToastKind::Error)),
                            ),
                            Some(m) => {
                                let pages = m
                                    .page_count
                                    .map(|n| format!("{} · ", ui_kit::page_count_label(n)))
                                    .unwrap_or_default();
                                (
                                    format!("{}{}", pages, pdf_engine::format_bytes(m.size_bytes)),
                                    None,
                                )
                            }
                            None => ("Checking…".to_string(), Some(("Checking", ToastKind::Info))),
                        };
                        let out = ui_kit::recent_file_row(
                            ui,
                            i,
                            recents.len(),
                            ui_kit::FileRow {
                                name: fname,
                                full_path: &p.display().to_string(),
                                meta: &meta_txt,
                                badge,
                                reorderable: false,
                            },
                        );
                        if out.clicked {
                            if self.file_meta_cache.get(p).is_some_and(|m| m.exists) {
                                open_file = Some(p.clone());
                            } else {
                                self.status = StatusMessage::Error(format!(
                                    "File no longer exists: {}",
                                    p.display()
                                ));
                            }
                        }
                        if out.remove {
                            remove_file = Some(p.clone());
                        }
                        if i + 1 < recents.len() {
                            ui.add_space(SP_8);
                        }
                    }
                    if let Some(p) = remove_file {
                        self.config.recent_files.retain(|x| x != &p);
                        self.save_settings();
                    }
                    if let Some(p) = open_file {
                        self.navigate_to(Tool::View);
                        self.load_single_pdf(p);
                    }
                });
                ui.add_space(SP_24);
            }
        }

        #[cfg(windows)]
        if dashboard {
            self.notices.dashboard_notice(ui);
        }

        // 4. All Tools Section (4-col wide, 2-col medium, 1-col narrow — zero right-edge clip!)
        let header_title = match self.home_filter {
            HomeFilter::All if q.is_empty() => "All tools".to_string(),
            HomeFilter::All => format!("Search results for \"{}\"", self.search_query.trim()),
            HomeFilter::Favorites => "Favorites".to_string(),
            HomeFilter::Recent => "Recent Tools".to_string(),
            HomeFilter::Category(c) => c.title().to_string(),
        };
        ui.label(theme::type_section_title(header_title, t));
        ui.add_space(SP_4);

        let home_filter = self.home_filter;
        let favorites_snapshot = self.favorites.clone();
        let recent_snapshot = self.recent_tools.clone();
        let matches_filter = |m: &&ToolCardMeta| {
            let in_tab = match home_filter {
                HomeFilter::All => true,
                HomeFilter::Favorites => favorites_snapshot.contains(&m.tool),
                HomeFilter::Recent => recent_snapshot.contains(&m.tool),
                HomeFilter::Category(c) => m.cat == c,
            };
            let in_search = q.is_empty()
                || m.title.to_ascii_lowercase().contains(&q)
                || m.desc.to_ascii_lowercase().contains(&q);
            in_tab && in_search
        };

        let show_four_cols = matches!(home_filter, HomeFilter::All) && q.is_empty();
        let col_gap = SP_16;
        if show_four_cols && avail_w >= 1040.0 {
            let cw = ((avail_w - col_gap * 3.0) / 4.0).floor().max(180.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = col_gap;
                for cat in [
                    Category::Organize,
                    Category::Convert,
                    Category::Optimize,
                    Category::Security,
                ] {
                    let items: Vec<&ToolCardMeta> =
                        ALL_TOOLS.iter().filter(|m| m.cat == cat).collect();
                    self.paint_category_panel(ui, cat, &items, cw);
                }
            });
        } else if show_four_cols && avail_w >= 520.0 {
            let cw = ((avail_w - col_gap) * 0.5).floor().max(220.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = col_gap;
                let org: Vec<&ToolCardMeta> = ALL_TOOLS
                    .iter()
                    .filter(|m| m.cat == Category::Organize)
                    .collect();
                let conv: Vec<&ToolCardMeta> = ALL_TOOLS
                    .iter()
                    .filter(|m| m.cat == Category::Convert)
                    .collect();
                self.paint_category_panel(ui, Category::Organize, &org, cw);
                self.paint_category_panel(ui, Category::Convert, &conv, cw);
            });
            ui.add_space(col_gap);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = col_gap;
                let opt: Vec<&ToolCardMeta> = ALL_TOOLS
                    .iter()
                    .filter(|m| m.cat == Category::Optimize)
                    .collect();
                let sec: Vec<&ToolCardMeta> = ALL_TOOLS
                    .iter()
                    .filter(|m| m.cat == Category::Security)
                    .collect();
                self.paint_category_panel(ui, Category::Optimize, &opt, cw);
                self.paint_category_panel(ui, Category::Security, &sec, cw);
            });
        } else {
            let mut any_rendered = false;
            for cat in [
                Category::Organize,
                Category::Convert,
                Category::Optimize,
                Category::Security,
            ] {
                let items: Vec<&ToolCardMeta> = ALL_TOOLS
                    .iter()
                    .filter(|m| m.cat == cat)
                    .filter(matches_filter)
                    .collect();
                if items.is_empty() {
                    continue;
                }
                any_rendered = true;
                if matches!(home_filter, HomeFilter::Category(_)) {
                    self.category_grid(ui, cat, &items, avail_w);
                } else {
                    self.paint_category_panel(ui, cat, &items, avail_w);
                }
                ui.add_space(col_gap);
            }
            if !any_rendered {
                let (icon, title, desc) = match home_filter {
                    HomeFilter::Favorites => (
                        UiIcon::Star,
                        "No favorite tools yet",
                        "Click the star on any tool to pin it here.",
                    ),
                    HomeFilter::Recent => (
                        UiIcon::Clock,
                        "No recent tools yet",
                        "Tools you open will appear here automatically.",
                    ),
                    _ => (
                        UiIcon::Search,
                        "No matching tools found",
                        "Try a different keyword or clear the search field.",
                    ),
                };
                if ui_kit::empty_state(ui, icon, title, desc, Some("Show all tools")) {
                    self.home_filter = HomeFilter::All;
                    self.search_query.clear();
                }
            }
        }
    }
}
