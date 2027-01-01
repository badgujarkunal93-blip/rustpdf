use super::*;

impl eframe::App for RustPdfApp {
    #[cfg(windows)]
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.notices.on_exit();
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::from(visuals.panel_fill).to_array()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(windows)]
        self.notices.poll(ctx);
        // Keep ThemeMode::System synchronized with OS preference
        if self.config.theme_mode == crate::config::ThemeMode::System {
            let sys_dark = ctx
                .system_theme()
                .map(|t| t == egui::Theme::Dark)
                .unwrap_or(false);
            if ctx.style().visuals.dark_mode != sys_dark {
                theme::apply_studio_theme(ctx, sys_dark);
            }
        }
        let splash_id = egui::Id::new("theme_splash");
        let mut splash = ctx.data(|d| d.get_temp::<ThemeSplash>(splash_id));
        if let Some(wave) = &mut splash {
            if wave.previous.is_none() {
                // Wait for the old app frame before changing any theme colors.
                let frame = ctx.input(|input| {
                    input.events.iter().find_map(|event| match event {
                        egui::Event::Screenshot {
                            user_data, image, ..
                        } if user_data.data.as_ref()?.downcast_ref::<Instant>()
                            == Some(&wave.start) =>
                        {
                            Some(image.clone())
                        }
                        _ => None,
                    })
                });
                if frame.is_some() || wave.start.elapsed().as_secs_f32() > 0.75 {
                    wave.previous = frame.map(|image| {
                        ctx.load_texture("previous theme", image, egui::TextureOptions::LINEAR)
                    });
                    wave.start = Instant::now();
                    self.config.theme_mode = if wave.dark {
                        crate::config::ThemeMode::Dark
                    } else {
                        crate::config::ThemeMode::Light
                    };
                    theme::apply_studio_theme(ctx, wave.dark);
                    self.save_settings();
                    ctx.data_mut(|d| d.insert_temp(splash_id, wave.clone()));
                    if wave.previous.is_none() {
                        ctx.data_mut(|d| d.remove::<ThemeSplash>(splash_id));
                    }
                }
                ctx.request_repaint();
            }
        }
        let t = theme::tokens(ctx);

        // Persist window size (debounced) when resized. Skip while the viewer
        // is full screen so monitor-sized bounds do not overwrite the saved
        // windowed dimensions.
        let viewer_fullscreen_persist_guard = (self.active_tool == Tool::View
            && self.viewer.is_fullscreen())
            || ctx.input(|i| i.viewport().maximized == Some(true));
        let screen_sz = ctx.screen_rect().size();
        if viewer_fullscreen_persist_guard {
            self.window_size_dirty_at = None;
        } else if screen_sz.x >= theme::MIN_WINDOW_W * 0.8
            && screen_sz.y >= theme::MIN_WINDOW_H * 0.8
        {
            let cur = [screen_sz.x.round(), screen_sz.y.round()];
            if self.last_window_size != Some(cur) {
                self.last_window_size = Some(cur);
                self.window_size_dirty_at = Some(Instant::now());
            }
        }
        if !viewer_fullscreen_persist_guard {
            if let Some(dirty_at) = self.window_size_dirty_at {
                if dirty_at.elapsed().as_secs_f32() > 0.6 {
                    if let Some([w, h]) = self.last_window_size {
                        if (self.config.window_width - w).abs() > 2.0
                            || (self.config.window_height - h).abs() > 2.0
                        {
                            self.config.window_width = w.max(theme::MIN_WINDOW_W);
                            self.config.window_height = h.max(theme::MIN_WINDOW_H);
                            self.save_settings();
                        }
                    }
                    self.window_size_dirty_at = None;
                }
            }
        }

        if ctx.input(|i| i.viewport().close_requested())
            && (!self.viewer.confirm_leave()
                || self.parked.iter_mut().any(|t| !t.viewer.confirm_leave()))
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        self.poll_background(ctx);
        let is_busy = self.is_busy();
        if !is_busy {
            self.handle_dropped_files(ctx);
        } else {
            let _ = ctx.input(|i| i.raw.dropped_files.len());
        }

        let is_hovering_files = !is_busy && ctx.input(|i| !i.raw.hovered_files.is_empty());

        #[cfg(windows)]
        let android_open = self.android_download.open;
        #[cfg(not(windows))]
        let android_open = false;
        if !is_busy && !android_open {
            let (ctrl_k, ctrl_o, ctrl_s, alt_space, esc, qmark, alt_left, alt_right) =
                ctx.input(|i| {
                    (
                        i.modifiers.command && i.key_pressed(egui::Key::K),
                        i.modifiers.command && i.key_pressed(egui::Key::O),
                        i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::S),
                        i.modifiers.alt && !i.modifiers.command && i.key_pressed(egui::Key::Space),
                        i.key_pressed(egui::Key::Escape),
                        i.events
                            .iter()
                            .any(|e| matches!(e, egui::Event::Text(txt) if txt == "?")),
                        i.modifiers.alt
                            && !i.modifiers.command
                            && i.key_pressed(egui::Key::ArrowLeft),
                        i.modifiers.alt
                            && !i.modifiers.command
                            && i.key_pressed(egui::Key::ArrowRight),
                    )
                });

            if self.active_tool == Tool::View
                && cfg!(any(windows, target_os = "linux", target_os = "macos"))
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::K))
            {
                #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
                self.viewer.focus_tools();
            } else if ctrl_k {
                self.navigate_to(Tool::Home);
                ctx.memory_mut(|m| m.request_focus(egui::Id::new("home_search_input")));
            } else if alt_space {
                self.navigate_to(Tool::View);
                if self.single_pdf.is_none() {
                    self.pick_single_pdf_async();
                }
            } else if ctrl_o {
                self.pick_single_pdf_async();
            } else if ctrl_s {
                self.trigger_active_tool_save();
            } else if qmark && !ctx.wants_keyboard_input() {
                self.show_shortcuts = !self.show_shortcuts;
            } else if esc {
                let org_modal_id = egui::Id::new("org_space_preview_open");
                let org_modal_open = ctx
                    .data(|d| d.get_temp::<bool>(org_modal_id))
                    .unwrap_or(false);
                if self.pending_overwrite.is_some() {
                    self.pending_overwrite = None;
                } else if self.pending_clear_queue.is_some() {
                    self.pending_clear_queue = None;
                } else if self.password_prompt_path.is_some() {
                    self.password_prompt_path = None;
                    self.password_prompt_error = None;
                } else if self.show_shortcuts {
                    self.show_shortcuts = false;
                } else if org_modal_open {
                    ctx.data_mut(|d| d.insert_temp(org_modal_id, false));
                } else if self.active_tool == Tool::View && self.viewer.escape_editor() {
                    ctx.request_repaint();
                } else if self.active_tool == Tool::View && self.viewer.is_fullscreen() {
                    self.viewer.set_fullscreen(false, ctx);
                } else if self.active_tool == Tool::Home && !self.search_query.is_empty() {
                    self.search_query.clear();
                } else if self.active_tool != Tool::Home && !ctx.wants_keyboard_input() {
                    self.navigate_to(Tool::Home);
                }
            } else if alt_left && !ctx.wants_keyboard_input() {
                self.go_back();
            } else if alt_right && !ctx.wants_keyboard_input() {
                self.go_forward();
            }
        }

        // If the user navigates away from the viewer while it is full screen,
        // restore the normal application chrome and window mode.
        if self.active_tool != Tool::View && self.viewer.is_fullscreen() {
            self.viewer.set_fullscreen(false, ctx);
        }
        let reading = self.active_tool == Tool::View
            && (self.single_pdf.is_some()
                || self.viewer.path().is_some()
                || self.viewer.is_fullscreen());

        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        {
            let waiting_for_sizes = cfg!(target_os = "linux")
                && self.pending_inspect.is_some()
                && self.single_info.is_none();
            let custom = (reading && !waiting_for_sizes) || self.active_tool == Tool::Home;
            let id = egui::Id::new("custom_window_frame");
            if ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false) != custom {
                ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(!custom));
                ctx.data_mut(|d| d.insert_temp(id, custom));
            }
            if custom {
                crate::viewer::resize_edges(ctx);
            }
        }
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        if self.active_tool == Tool::Home {
            use crate::viewer::ViewerAction;
            self.prepare_tabs();
            egui::TopBottomPanel::top("home_document_tabs")
                .exact_height(36.)
                .frame(Frame::NONE)
                .show(ctx, |ui| self.viewer.home_tabs(ui));
            match self.viewer.take_action() {
                Some(ViewerAction::Navigate(tool)) => {
                    self.home_filter = HomeFilter::All;
                    self.search_query.clear();
                    self.navigate_to(tool);
                }
                Some(ViewerAction::Select(id)) => self.select_tab(id),
                Some(ViewerAction::Close(id)) => self.close_tab(id),
                Some(ViewerAction::Open) => self.pick_single_pdf_async(),
                _ => {}
            }
        }
        // 1. Studio top bar with centered search and aligned utility controls
        if !reading {
            egui::TopBottomPanel::top("top_bar").show_separator_line(false)
            .exact_height(theme::TOPBAR_H)
            .frame(
                Frame::new()
                    .fill(t.bg_topbar)
                    .inner_margin(Margin::symmetric(
                        if ctx.screen_rect().width() < 1120.0 { SP_16 as i8 } else { SP_32 as i8 },
                        0,
                    )),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let brand_size = Vec2::splat(40.0);
                    let (brand_rect, brand_resp) = ui.allocate_exact_size(brand_size, Sense::click());
                    let id = egui::Id::new("rustpdf_brand");
                    let cached = ui.ctx().data(|data| data.get_temp::<egui::TextureHandle>(id));
                    let logo = cached.unwrap_or_else(|| {
                        let image = image::load_from_memory(include_bytes!("../../assets/rustpdf.png"))
                            .expect("bundled RustPDF logo").to_rgba8();
                        let pixels = egui::ColorImage::from_rgba_unmultiplied(
                            [image.width() as usize, image.height() as usize], &image,
                        );
                        let texture = ui.ctx().load_texture("rustpdf_brand", pixels, egui::TextureOptions::LINEAR);
                        ui.ctx().data_mut(|data| data.insert_temp(id, texture.clone()));
                        texture
                    });
                    ui.painter().image(logo.id(), brand_rect,
                        egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)), egui::Color32::WHITE);
                    if brand_resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text("RustPDF — Home")
                        .clicked()
                    {
                        self.home_filter = HomeFilter::All;
                        self.navigate_to(Tool::Home);
                    }
                    let (wordmark, _) = ui.allocate_exact_size(Vec2::new(158.0, brand_size.y), Sense::hover());
                    let painter = ui.painter();
                    let name = painter.layout_no_wrap("RustPDF".into(), theme::font_emphasis(17.), t.text_primary);
                    let subtitle = painter.layout_no_wrap("Offline PDF Studio".into(), theme::font_caption(), t.text_secondary);
                    let top = brand_rect.center().y - (name.size().y + subtitle.size().y) * 0.5;
                    let origin = Pos2::new(wordmark.left(), top);
                    let second = origin + Vec2::new(0.0, name.size().y);
                    painter.galley(origin, name, t.text_primary);
                    painter.galley(second, subtitle, t.text_secondary);

                    // Centered search / command field
                    let avail = ui.available_width();
                    let right_cluster_w = 164.0;
                    let compact_topbar = ctx.screen_rect().width() < 1120.0;
                    let brand_block_w = if compact_topbar { 172.0 } else { 220.0 };
                    let pill_w = if compact_topbar {
                        (avail - right_cluster_w - brand_block_w - SP_12).clamp(120.0, 300.0)
                    } else {
                        (avail - right_cluster_w - brand_block_w - SP_24).clamp(180.0, 440.0)
                    };
                    let lead_space = ((avail - right_cluster_w - brand_block_w - pill_w) * 0.5)
                        .max(if compact_topbar { SP_8 } else { SP_16 });
                    ui.add_space(lead_space);
                    Frame::new()
                        .fill(t.surface_elevated)
                        .stroke(t.hairline())
                        .corner_radius(CornerRadius::same(theme::RADIUS_CONTROL))
                        .inner_margin(Margin::symmetric(SP_12 as i8, 6))
                        .show(ui, |ui| {
                            ui.set_width(pill_w);
                            ui.horizontal(|ui| {
                                let (irec, _) = ui.allocate_exact_size(
                                    Vec2::splat(theme::ICON_NAV),
                                    Sense::hover(),
                                );
                                icons::paint_ui_icon(
                                    ui.painter(),
                                    irec.shrink(1.0),
                                    UiIcon::Search,
                                    t.text_muted,
                                );
                                let te = ui_kit::single_line(&mut self.search_query)
                                    .id(egui::Id::new("home_search_input"))
                                    .frame(false)
                                    .text_color(t.text_primary)
                                    .hint_text(format!(
                                        "Search {} tools, files, or actions…",
                                        ALL_TOOLS.len()
                                    ))
                                    .desired_width((pill_w - 90.0).max(80.0));
                                let resp = ui.add(te);
                                if resp.changed() && self.active_tool != Tool::Home {
                                    self.navigate_to(Tool::Home);
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    Frame::new()
                                        .fill(t.surface)
                                        .stroke(t.hairline_soft())
                                        .corner_radius(CornerRadius::same(4))
                                        .inner_margin(Margin::symmetric(6, 2))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new("Ctrl K")
                                                    .font(theme::font_micro())
                                                    .color(t.text_secondary),
                                            );
                                        });
                                });
                            });
                        });

                    // Keep both controls aligned and give each a distinct keyboard focus target.
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = SP_8;
                        let header_button = |ui: &mut egui::Ui, icon, label: &str, active| {
                            ui_kit::icon_button(ui, 34.0, active, true, false, label, |p, r, col| {
                                let tile = Rect::from_center_size(r.center(), Vec2::splat(34.0));
                                p.rect_stroke(tile, 10, if active { Stroke::new(1.0_f32, t.accent_border) } else { t.hairline() }, StrokeKind::Inside);
                                icons::paint_ui_icon(p, r.expand(1.0), icon, col);
                            })
                        };
                        if header_button(ui, UiIcon::Help, "Keyboard shortcuts (?)", self.show_shortcuts).clicked() {
                            self.show_shortcuts = !self.show_shortcuts;
                        }
                        let toggle = header_button(ui,
                            if t.dark { UiIcon::Sun } else { UiIcon::Moon },
                            if t.dark { "Switch to light mode" } else { "Switch to dark mode" },
                            false,
                        );
                        if toggle.clicked() && splash.is_none() {
                            let start = Instant::now();
                            ctx.data_mut(|d| d.insert_temp(splash_id, ThemeSplash {
                                start, origin: toggle.rect.center(), dark: !t.dark, previous: None,
                            }));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(start)));
                            ctx.request_repaint();
                        }
                        let (local, response) = ui.allocate_exact_size(Vec2::new(68.0, 32.0), Sense::hover());
                        icons::paint_ui_icon(ui.painter(), Rect::from_center_size(local.left_center() + Vec2::new(11.0, 0.0), Vec2::splat(17.0)), UiIcon::Shield, t.success);
                        ui.painter().text(local.left_center() + Vec2::new(24.0, 0.0), egui::Align2::LEFT_CENTER, "Local", theme::font_body(), t.text_secondary);
                        response.on_hover_text("All processing happens locally on your device. Zero data is uploaded.");
                    });
                });
            });
        }

        // 3. Left navigation rail with clear active states and equal row heights
        if !reading {
            let compact_sidebar = ctx.screen_rect().width() < 1040.0;
            let sidebar_w = if compact_sidebar {
                theme::SIDEBAR_RAIL_W
            } else {
                theme::SIDEBAR_W
            };
            egui::SidePanel::left("studio_sidebar")
                .show_separator_line(false)
                .exact_width(sidebar_w)
                .resizable(false)
                .frame(
                    Frame::new()
                        .fill(t.bg_sidebar)
                        .inner_margin(Margin::symmetric(if compact_sidebar { 10 } else { 12 }, 16)),
                )
                .show(ctx, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    let nav_row = |ui: &mut egui::Ui,
                                   active: bool,
                                   label: &str,
                                   count: Option<usize>,
                                   icon: LibraryIcon,
                                   tint: Option<Color32>| {
                        let (r, resp) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 40.0),
                            Sense::click(),
                        );
                        let p = ui.painter();
                        let color = tint.unwrap_or(t.accent);
                        let selected = ui_kit::lerp_color(
                            t.bg_sidebar,
                            color,
                            if t.dark { 0.14 } else { 0.10 },
                        );
                        if active || resp.hovered() {
                            p.rect_filled(r, 10, if active { selected } else { t.surface_subtle });
                        }
                        if resp.has_focus() {
                            p.rect_stroke(r, 10, t.focus_ring(), StrokeKind::Inside);
                        }
                        let center = if compact_sidebar {
                            r.center()
                        } else {
                            r.left_center() + Vec2::new(21.0, 0.0)
                        };
                        if !t.dark && tint.is_some() && !active && !compact_sidebar {
                            p.rect_filled(
                                Rect::from_center_size(center, Vec2::splat(29.0)),
                                8,
                                selected,
                            );
                        }
                        icons::paint_library(
                            p,
                            center,
                            icon,
                            18.0,
                            if active || tint.is_some() {
                                color
                            } else {
                                t.text_secondary
                            },
                        );
                        if !compact_sidebar {
                            p.text(
                                r.left_center() + Vec2::new(43.0, 0.0),
                                egui::Align2::LEFT_CENTER,
                                label,
                                theme::font_body(),
                                if active { color } else { t.text_primary },
                            );
                            if let Some(n) = count {
                                let badge = Rect::from_center_size(
                                    r.right_center() - Vec2::new(18.0, 0.0),
                                    Vec2::new(23.0, 19.0),
                                );
                                if !t.dark {
                                    p.rect_filled(
                                        badge,
                                        7,
                                        if active { t.surface } else { t.surface_subtle },
                                    );
                                }
                                p.text(
                                    badge.center(),
                                    egui::Align2::CENTER_CENTER,
                                    n.to_string(),
                                    theme::font_micro(),
                                    if active { color } else { t.text_secondary },
                                );
                            }
                        }
                        let resp = if compact_sidebar {
                            resp.on_hover_text(label)
                        } else {
                            resp
                        };
                        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                    };

                    let home_active =
                        self.active_tool == Tool::Home && self.home_filter == HomeFilter::All;
                    if nav_row(ui, home_active, "Home", None, LibraryIcon::Home, None) {
                        self.home_filter = HomeFilter::All;
                        self.search_query.clear();
                        self.navigate_to(Tool::Home);
                    }

                    let fav_active =
                        self.active_tool == Tool::Home && self.home_filter == HomeFilter::Favorites;
                    if nav_row(
                        ui,
                        fav_active,
                        "Favorites",
                        Some(self.favorites.len()),
                        LibraryIcon::Star,
                        None,
                    ) {
                        self.home_filter = HomeFilter::Favorites;
                        self.search_query.clear();
                        self.navigate_to(Tool::Home);
                    }

                    let rec_active =
                        self.active_tool == Tool::Home && self.home_filter == HomeFilter::Recent;
                    if nav_row(
                        ui,
                        rec_active,
                        "Recent tools",
                        Some(self.recent_tools.len()),
                        LibraryIcon::Recent,
                        None,
                    ) {
                        self.home_filter = HomeFilter::Recent;
                        self.search_query.clear();
                        self.navigate_to(Tool::Home);
                    }

                    ui.add_space(SP_20);
                    if !compact_sidebar {
                        ui.label(
                            RichText::new("  TOOL LIBRARY")
                                .font(theme::font_micro())
                                .strong()
                                .color(t.text_muted),
                        );
                        ui.add_space(SP_8);
                    }
                    for cat in [
                        Category::Organize,
                        Category::Convert,
                        Category::Optimize,
                        Category::Security,
                    ] {
                        let (icon, color) = cat.style(t.dark);
                        let count = ALL_TOOLS.iter().filter(|m| m.cat == cat).count();
                        let active = (self.active_tool == Tool::Home
                            && self.home_filter == HomeFilter::Category(cat))
                            || ALL_TOOLS
                                .iter()
                                .any(|m| m.cat == cat && m.tool == self.active_tool);
                        if nav_row(ui, active, cat.title(), Some(count), icon, Some(color)) {
                            self.home_filter = HomeFilter::Category(cat);
                            self.search_query.clear();
                            self.navigate_to(Tool::Home);
                        }
                    }

                    ui.add_space(SP_12);
                    let (sep, _) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                    ui.painter().rect_filled(sep, 0.0, t.border);
                    ui.add_space(SP_12);

                    let batch_count = if self.batch_files.is_empty() {
                        None
                    } else {
                        Some(self.batch_files.len())
                    };
                    if nav_row(
                        ui,
                        self.active_tool == Tool::Batch,
                        "Batch",
                        batch_count,
                        LibraryIcon::Batch,
                        None,
                    ) {
                        self.navigate_to(Tool::Batch);
                    }

                    if nav_row(
                        ui,
                        self.active_tool == Tool::Settings,
                        "Settings",
                        None,
                        LibraryIcon::Settings,
                        None,
                    ) {
                        self.navigate_to(Tool::Settings);
                    }

                    ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                        #[cfg(windows)]
                        if self.android_download.sidebar(ui, compact_sidebar) {
                            self.android_download.open = true;
                        }
                        if !compact_sidebar && ui.available_height() > 24.0 {
                            let (row, _) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 24.),
                                Sense::hover(),
                            );
                            let text = ui.painter().layout_no_wrap(
                                "Files stay on this device".into(),
                                theme::font_caption(),
                                t.text_secondary,
                            );
                            let x = row.center().x - (text.size().x + 25.) * 0.5;
                            let icon = egui::Rect::from_center_size(
                                Pos2::new(x + 8.5, row.center().y),
                                Vec2::splat(17.),
                            );
                            icons::paint_ui_icon(ui.painter(), icon, UiIcon::Shield, t.success);
                            ui.painter().galley(
                                Pos2::new(x + 25., row.center().y - text.size().y * 0.5 - 1.),
                                text,
                                t.text_secondary,
                            );
                        }
                    });
                });
        }

        // 4. Main workspace canvas with responsive page padding
        egui::CentralPanel::default()
            .frame(Frame::new().fill(t.bg_app).inner_margin(Margin::symmetric(
                if reading {
                    0
                } else if ctx.screen_rect().width() < 1120.0 {
                    SP_16 as i8
                } else {
                    SP_32 as i8
                },
                if reading { 0 } else { SP_28 as i8 },
            )))
            .show(ctx, |ui| {
                if self.active_tool == Tool::View {
                    let max_w = ui.available_width();
                    ui.vertical(|ui| {
                        ui.set_width(max_w);
                        self.ui_view(ui);
                    });
                } else {
                    let viewport_height = ui.available_height();
                    egui::ScrollArea::vertical()
                        .id_salt(("main_canvas_scroll", self.active_tool, self.home_filter))
                        .max_height(ui.available_height())
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let outer_w = ui.available_width();
                            let max_w = if self.active_tool == Tool::Home {
                                outer_w.min(theme::HOME_MAX_CONTENT_W)
                            } else {
                                outer_w
                            };
                            let pad_x = ((outer_w - max_w) * 0.5).max(0.0);
                            ui.horizontal(|ui| {
                                if pad_x > 1.0 {
                                    ui.add_space((pad_x - ui.spacing().item_spacing.x).max(0.0));
                                }
                                ui.vertical(|ui| {
                                    ui.set_width(max_w);
                                    ui.set_max_height(viewport_height);
                                    self.tool_content(ui);
                                });
                            });
                        });
                }
            });

        #[cfg(windows)]
        if self.android_download.open
            && !is_busy
            && !is_hovering_files
            && self.password_prompt_path.is_none()
            && self.pending_overwrite.is_none()
            && self.pending_clear_queue.is_none()
            && !self.show_shortcuts
        {
            self.android_download.show(ctx);
            if !self.android_download.open && !self.config.android_prompt_seen {
                self.config.android_prompt_seen = true;
                self.save_settings();
            }
        }

        // 5. Tokenized Processing Modal Overlay
        if let Some(task) = &mut self.processing {
            let mut cancel_clicked = false;
            let is_cancelling = task.cancelling;
            let label_text = if is_cancelling {
                "Cancelling…".to_string()
            } else {
                task.label.clone()
            };
            let elapsed = task.started_at.elapsed().as_secs_f32();
            let prog = (1.0 - (-elapsed * 0.45).exp()).clamp(0.08, 0.94);
            let step = if is_cancelling {
                "Waiting for worker to stop safely…"
            } else {
                "Writing atomically on your device…"
            };
            ui_kit::modal_card(ctx, "processing_overlay", 400.0, |ui| {
                ui_kit::progress_card(ui, &label_text, step, prog, elapsed, &mut cancel_clicked);
            });
            if cancel_clicked {
                task.cancel.store(true, Ordering::Relaxed);
                task.cancelling = true;
            }
        }

        // 6. Tokenized Password Prompt Modal
        if let Some(enc_path) = self.password_prompt_path.clone() {
            let mut close_prompt = false;
            let mut go_unlock = false;
            let mut try_unlock = false;
            let fname = enc_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("document.pdf")
                .to_string();

            ui_kit::modal_card(ctx, "encrypted_password_modal", 420.0, |ui| {
                ui.label(theme::type_section_title("Password-Protected PDF", t));
                ui.add_space(SP_4);
                ui.label(theme::type_caption(
                    format!("'{}' is encrypted. Enter its password to unlock a temporary copy, or switch to Unlock PDF.", fname),
                    t,
                ));
                ui.add_space(SP_12);
                let resp = ui_kit::password_input(
                    ui,
                    "PDF Password",
                    &mut self.password_prompt_input,
                    &mut self.password_prompt_show,
                    "Enter PDF password…",
                    self.password_prompt_error.as_deref(),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    try_unlock = true;
                }
                ui.add_space(SP_16);
                ui.horizontal(|ui| {
                    if ui_kit::primary_button(
                        ui,
                        "Unlock & Open",
                        !self.password_prompt_input.is_empty(),
                        false,
                    )
                    .clicked()
                    {
                        try_unlock = true;
                    }
                    if ui_kit::secondary_button(ui, "Unlock PDF Tool", true).clicked() {
                        go_unlock = true;
                    }
                    if ui_kit::ghost_button(ui, "Cancel", false, true).clicked() {
                        close_prompt = true;
                    }
                });
            });

            if try_unlock {
                let tmp_out = std::env::temp_dir().join(format!(
                    "rustpdf_unlocked_{}_{}.pdf",
                    std::process::id(),
                    self.next_request_id
                ));
                match pdf_engine::unlock_pdf(&enc_path, &tmp_out, &self.password_prompt_input) {
                    Ok(()) => {
                        self.password_prompt_path = None;
                        self.password_prompt_input.clear();
                        self.password_prompt_error = None;
                        self.load_single_pdf(tmp_out);
                        self.status = StatusMessage::Info(
                            "PDF unlocked to a temporary copy for editing.".into(),
                        );
                    }
                    Err(e) => {
                        self.password_prompt_error = Some(format!("Could not unlock: {}", e));
                    }
                }
            } else if go_unlock {
                self.password_prompt_path = None;
                self.password_prompt_error = None;
                self.navigate_to(Tool::Unlock);
            } else if close_prompt {
                self.password_prompt_path = None;
                self.password_prompt_error = None;
            }
        }

        // 7. File Overwrite Confirmation
        if let Some(res) = self.pending_overwrite.take() {
            let path = match &res {
                DialogResult::File(_, Some(path)) => path.clone(),
                _ => PathBuf::new(),
            };
            if path.as_os_str().is_empty() {
                self.pending_overwrite = Some(res);
            } else {
                let fname = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("file.pdf")
                    .to_string();
                let is_original =
                    matches!(&res, DialogResult::File(DialogTarget::SaveOriginal(_), _));
                let title = if is_original {
                    "Replace original PDF?"
                } else {
                    "Overwrite existing file?"
                };
                let detail = if is_original {
                    format!(
                        "'{}' already exists. Organize will overwrite it with the current page order and rotations.",
                        fname
                    )
                } else {
                    format!("'{}' already exists. Continue and replace it?", fname)
                };
                let action = if is_original {
                    "Replace original"
                } else {
                    "Overwrite"
                };
                match ui_kit::confirm_dialog(
                    ctx,
                    "confirm_overwrite_modal",
                    title,
                    &detail,
                    action,
                    true,
                ) {
                    ui_kit::ConfirmOutcome::Confirmed => {
                        self.execute_dialog_result(res);
                    }
                    ui_kit::ConfirmOutcome::Cancelled => {}
                    ui_kit::ConfirmOutcome::None => {
                        self.pending_overwrite = Some(res);
                    }
                }
            }
        }

        // 8. Clear Queue Confirmation Dialog
        if let Some(kind) = self.pending_clear_queue.take() {
            let label = match kind {
                ClearQueueKind::Merge => "Merge queue",
                ClearQueueKind::Batch => "Batch queue",
                ClearQueueKind::ImagesToPdf => "Images list",
            };
            match ui_kit::confirm_dialog(
                ctx,
                "confirm_clear_queue_modal",
                &format!("Clear {}?", label),
                "This removes all queued items from the list. Your files on disk are never deleted.",
                "Clear all",
                true,
            ) {
                ui_kit::ConfirmOutcome::Confirmed => match kind {
                    ClearQueueKind::Merge => {
                        self.merge_files.clear();
                        self.merge_ranges.clear();
                        self.merge_drag_idx = None;
                        self.thumb_cache.clear();
                    }
                    ClearQueueKind::Batch => {
                        self.batch_files.clear();
                        self.batch_statuses.clear();
                    }
                    ClearQueueKind::ImagesToPdf => {
                        self.img2pdf_files.clear();
                        self.thumb_cache.clear();
                    }
                },
                ui_kit::ConfirmOutcome::Cancelled => {}
                ui_kit::ConfirmOutcome::None => {
                    self.pending_clear_queue = Some(kind);
                }
            }
        }

        // 9. Keyboard Shortcuts Modal (?)
        if self.show_shortcuts {
            let mut close = false;
            ui_kit::modal_card(ctx, "shortcuts_modal", 420.0, |ui| {
                ui.horizontal(|ui| {
                    ui.label(theme::type_section_title("Keyboard Shortcuts", t));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui_kit::icon_button(
                            ui,
                            28.0,
                            false,
                            true,
                            false,
                            "Close (Esc)",
                            |p, r, c| {
                                icons::paint_ui_icon(p, r, UiIcon::X, c);
                            },
                        )
                        .clicked()
                        {
                            close = true;
                        }
                    });
                });
                ui.add_space(SP_12);
                egui::Grid::new("shortcuts_grid")
                    .num_columns(2)
                    .spacing([24.0, 10.0])
                    .show(ui, |ui| {
                        for (k, v) in [
                            ("Ctrl + K", "Search tools"),
                            ("Ctrl + O", "Open a PDF file"),
                            ("Ctrl + S", "Save / apply current tool"),
                            ("Ctrl + Z / Y", "Undo / Redo (Organize PDFs)"),
                            ("Space", "Preview selected page (Organize)"),
                            ("Esc", "Close dialog / Return Home"),
                            ("Alt + Left / Right", "Navigate back / forward"),
                            ("?", "Toggle this shortcuts sheet"),
                            ("Viewer: + / -", "Zoom in / out"),
                            ("Viewer: 0", "Fit page to width"),
                            ("Viewer: F", "Toggle fit width / fit page"),
                            ("Viewer: Home / End", "Jump to first / last page"),
                            ("Alt+Space", "Quick-open PDF Viewer"),
                            ("Viewer: F11", "Toggle full screen (Esc exits)"),
                        ] {
                            ui.label(RichText::new(k).monospace().strong().color(t.text_primary));
                            ui.label(theme::type_caption(v, t));
                            ui.end_row();
                        }
                    });
            });
            if close {
                self.show_shortcuts = false;
            }
        }

        // 10. Calm Studio Drag & Drop Overlay (theme-aware)
        if is_hovering_files {
            let screen_rect = ctx.screen_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("drop_overlay"),
            ));
            painter.rect_filled(screen_rect, 0.0, t.backdrop);
            let card = Rect::from_center_size(screen_rect.center(), Vec2::new(460.0, 180.0));
            painter.rect(
                card,
                CornerRadius::same(theme::RADIUS_CARD),
                t.surface,
                t.selection_ring(),
                StrokeKind::Middle,
            );
            let badge = Rect::from_center_size(
                Pos2::new(card.center().x, card.top() + 54.0),
                Vec2::splat(44.0),
            );
            painter.rect_filled(
                badge,
                CornerRadius::same(theme::RADIUS_CONTROL + 2),
                t.accent_soft,
            );
            icons::paint_ui_icon(&painter, badge.shrink(10.0), UiIcon::Upload, t.accent);
            painter.text(
                Pos2::new(card.center().x, card.center().y + 18.0),
                egui::Align2::CENTER_CENTER,
                "Release to drop PDF or image files",
                theme::font_section(),
                t.text_primary,
            );
            painter.text(
                Pos2::new(card.center().x, card.center().y + 42.0),
                egui::Align2::CENTER_CENTER,
                "Processed locally — never uploaded",
                theme::font_caption(),
                t.text_secondary,
            );
        }

        if let Some(ThemeSplash {
            start,
            origin,
            previous: Some(texture),
            ..
        }) = splash
        {
            let progress = start.elapsed().as_secs_f32() / 1.55;
            let screen = ctx.screen_rect();
            if progress >= 1.0
                || (texture.size_vec2() - screen.size() * ctx.pixels_per_point())
                    .abs()
                    .max_elem()
                    > 2.0
            {
                ctx.data_mut(|d| d.remove::<ThemeSplash>(splash_id));
            } else {
                ctx.debug_painter()
                    .add(splash_mask(screen, origin, progress, texture.id()));
                ctx.request_repaint();
            }
        }
    }
}

#[derive(Clone)]
struct ThemeSplash {
    start: Instant,
    origin: Pos2,
    dark: bool,
    previous: Option<egui::TextureHandle>,
}

// Only the portion outside the expanding paint edge retains the old frame.
// UVs are fixed in window coordinates so the content never stretches.
fn splash_mask(screen: Rect, origin: Pos2, progress: f32, texture: egui::TextureId) -> egui::Mesh {
    let mut mesh = egui::Mesh::with_texture(texture);
    let farthest = (screen.size() * 0.5 + (origin - screen.center()).abs()).length();
    let travel = progress * (0.6 + 0.4 * progress * (3.0 - 2.0 * progress));
    let radius = farthest * travel;
    const STEPS: u32 = 384;
    for i in 0..STEPS {
        let angle = std::f32::consts::TAU * i as f32 / STEPS as f32;
        let direction = Vec2::angled(angle);
        let lobe = 0.07 * (9.0 * angle).sin()
            + 0.045 * (17.0 * angle).cos()
            + 0.025 * (31.0 * angle).sin();
        let edge = radius * (1.0 + lobe * (1.0 - progress * progress));
        let softness = 1.0 + 6.0 * (std::f32::consts::PI * progress).sin();
        for (distance, color) in [
            (edge, Color32::TRANSPARENT),
            (edge + softness, Color32::WHITE),
            (farthest * 1.2, Color32::WHITE),
        ] {
            let pos = origin + direction * distance;
            let uv = ((pos - screen.min) / screen.size()).to_pos2();
            mesh.vertices.push(egui::epaint::Vertex { pos, uv, color });
        }
        let a = 3 * i;
        let b = 3 * ((i + 1) % STEPS);
        for j in 0..2 {
            mesh.add_triangle(a + j, b + j, a + j + 1);
            mesh.add_triangle(a + j + 1, b + j, b + j + 1);
        }
    }
    mesh
}
