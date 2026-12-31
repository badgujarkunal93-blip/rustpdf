use super::*;

impl RustPdfApp {
    #[allow(dead_code)]
    fn request_thumb_pdf(&mut self, path: &PathBuf) {
        let key = (path.clone(), Self::file_mtime(path));
        if self.thumb_cache.contains_key(&key) || self.thumb_pending.contains(&key) {
            return;
        }
        self.thumb_cache.retain(|(p, _), _| p != path);
        self.thumb_pending.insert(key.clone());
        let p = path.clone();
        let tx = self.thumb_tx.clone();
        Self::spawn_preview(tx, key, None, move || {
            crate::pdf_preview::render_pdf_pages(&p, 160, 1)
                .ok()
                .and_then(|mut v| {
                    if v.is_empty() {
                        None
                    } else {
                        Some(v.remove(0))
                    }
                })
        });
    }

    pub(super) fn request_thumb_image(&mut self, path: &PathBuf) {
        let key = (path.clone(), Self::file_mtime(path));
        if self.thumb_cache.contains_key(&key) || self.thumb_pending.contains(&key) {
            return;
        }
        self.thumb_cache.retain(|(p, _), _| p != path);
        self.thumb_pending.insert(key.clone());
        let p = path.clone();
        let tx = self.thumb_tx.clone();
        Self::spawn_preview(tx, key, None, move || {
            image::ImageReader::open(&p)
                .ok()
                .and_then(|r| r.with_guessed_format().ok())
                .and_then(|r| r.decode().ok())
                .map(|img| {
                    let thumb = img.thumbnail(140, 140).to_rgba8();
                    let (w, h) = thumb.dimensions();
                    crate::pdf_preview::RenderedPage {
                        width: w as usize,
                        height: h as usize,
                        rgba: thumb.into_raw(),
                    }
                })
        });
    }

    pub(super) fn render_live_preview_card(&mut self, ui: &mut egui::Ui, width: f32) {
        let t = theme::tokens(ui.ctx());
        let doc_page_count = self
            .single_info
            .as_ref()
            .map(|i| i.page_count)
            .filter(|&n| n > 0)
            .unwrap_or_else(|| self.preview_total_pages.max(self.preview_textures.len()));
        let range_bound = doc_page_count as u32;
        let is_organize = self.active_tool == Tool::Organize && !self.organize_pages.is_empty();

        // Build page range filter set (only for range-based tools / Split mode 0)
        let range_set: HashSet<u32> = if range_bound > 0 {
            match self.active_tool {
                Tool::ExtractPages => {
                    if self.page_ranges.trim().is_empty() {
                        HashSet::new()
                    } else {
                        pdf_engine::validate_extract_ranges(&self.page_ranges, range_bound)
                            .unwrap_or_default()
                            .into_iter()
                            .collect()
                    }
                }
                Tool::Split if self.split_mode_idx == 0 => {
                    if self.page_ranges.trim().is_empty() {
                        HashSet::new()
                    } else {
                        pdf_engine::parse_page_ranges(&self.page_ranges, range_bound)
                            .unwrap_or_default()
                            .into_iter()
                            .collect()
                    }
                }
                Tool::RemovePages | Tool::Rotate => {
                    if self.page_ranges.trim().is_empty() {
                        if self.active_tool == Tool::Rotate {
                            (1..=range_bound).collect()
                        } else {
                            HashSet::new()
                        }
                    } else {
                        pdf_engine::parse_page_ranges(&self.page_ranges, range_bound)
                            .unwrap_or_default()
                            .into_iter()
                            .collect()
                    }
                }
                _ => HashSet::new(),
            }
        } else {
            HashSet::new()
        };

        let wm_range_set: Option<HashSet<u32>> = if self.active_tool == Tool::Watermark
            && !self.wm_range.trim().is_empty()
            && range_bound > 0
        {
            Some(
                pdf_engine::parse_page_ranges(&self.wm_range, range_bound)
                    .unwrap_or_default()
                    .into_iter()
                    .collect(),
            )
        } else {
            None
        };
        let pn_range_set: Option<HashSet<u32>> = if self.active_tool == Tool::PageNumbers
            && !self.pn_range.trim().is_empty()
            && range_bound > 0
        {
            Some(
                pdf_engine::parse_page_ranges(&self.pn_range, range_bound)
                    .unwrap_or_default()
                    .into_iter()
                    .collect(),
            )
        } else {
            None
        };

        let display_pages: Vec<DisplayPage> = if is_organize {
            self.organize_pages
                .iter()
                .map(|pt| {
                    let badge = if pt.rotation_delta.rem_euclid(360) != 0 {
                        Some((
                            format!("{}°", pt.rotation_delta.rem_euclid(360)),
                            ToastKind::Info,
                        ))
                    } else {
                        None
                    };
                    (pt.original_page as usize, pt.rotation_delta, badge, false)
                })
                .collect()
        } else if self.active_tool == Tool::SortPages && doc_page_count > 0 {
            let order: Vec<usize> = match self.sort_mode {
                SortMode::Reverse => (1..=doc_page_count).rev().collect(),
                SortMode::OddFirst => (1..=doc_page_count)
                    .filter(|p| p % 2 == 1)
                    .chain((1..=doc_page_count).filter(|p| p % 2 == 0))
                    .collect(),
                SortMode::EvenFirst => (1..=doc_page_count)
                    .filter(|p| p % 2 == 0)
                    .chain((1..=doc_page_count).filter(|p| p % 2 == 1))
                    .collect(),
            };
            order
                .into_iter()
                .map(|p| (p, 0, Some(("Sorted".to_owned(), ToastKind::Info)), false))
                .collect()
        } else {
            (1..=doc_page_count)
                .map(|p| {
                    let p32 = p as u32;
                    match self.active_tool {
                        Tool::Rotate if range_set.contains(&p32) => (
                            p,
                            self.bulk_rotate_deg,
                            Some((format!("+{}°", self.bulk_rotate_deg), ToastKind::Info)),
                            false,
                        ),
                        Tool::RemovePages if range_set.contains(&p32) => {
                            (p, 0, Some(("Remove".to_owned(), ToastKind::Error)), true)
                        }
                        Tool::ExtractPages => {
                            if range_set.contains(&p32) {
                                (p, 0, Some(("Keep".to_owned(), ToastKind::Success)), false)
                            } else {
                                (p, 0, Some(("Skip".to_owned(), ToastKind::Info)), true)
                            }
                        }
                        Tool::Split => match self.split_mode_idx {
                            0 => {
                                if range_set.contains(&p32) {
                                    (p, 0, Some(("Keep".to_owned(), ToastKind::Success)), false)
                                } else {
                                    (p, 0, Some(("Skip".to_owned(), ToastKind::Info)), true)
                                }
                            }
                            1 => (p, 0, Some((format!("File {}", p), ToastKind::Info)), false),
                            2 => {
                                let n = self.split_every_n.max(1) as usize;
                                let chunk = (p - 1) / n + 1;
                                (
                                    p,
                                    0,
                                    Some((format!("Part {}", chunk), ToastKind::Info)),
                                    false,
                                )
                            }
                            3 => (p, 0, Some(("By Size".to_owned(), ToastKind::Info)), false),
                            4 => (p, 0, Some(("Bookmark".to_owned(), ToastKind::Info)), false),
                            _ => (p, 0, None, false),
                        },
                        _ => (p, 0, None, false),
                    }
                })
                .collect()
        };

        let total_display = display_pages.len();
        let max_px_cap = self.current_preview_max_width();
        let dpi = ui.ctx().pixels_per_point();
        let mut to_request: Vec<(usize, u32)> = Vec::new();

        Self::framed_panel(ui, width, |ui| {
            ui_kit::page_strip_header(ui, "Preview", total_display, &mut self.preview_zoom);
            ui.add_space(SP_8);

            if self.pending_inspect.is_some() && total_display == 0 {
                ui.vertical_centered(|ui| {
                    ui.add_space(SP_32);
                    ui.label(theme::type_caption("Inspecting PDF pages…", t));
                    ui.add_space(SP_32);
                });
                return;
            }
            if let Some(err) = &self.preview_error {
                ui.label(theme::type_caption(
                    format!("Preview unavailable: {}", err),
                    t,
                ));
                return;
            }
            if total_display == 0 {
                ui.label(theme::type_muted("No pages to preview.", t));
                return;
            }

            let base_w = (width - SP_32 - SP_24).clamp(180.0, 620.0);
            let max_w = (base_w * self.preview_zoom).clamp(160.0, 960.0);
            let scroll_h = ui.available_height().max(240.0);
            let max_h = ((scroll_h - theme::CONTROL_H - SP_32) * self.preview_zoom).max(160.0);
            let avail_page_sizes = self
                .single_info
                .as_ref()
                .map(|i| i.page_sizes_pt.clone())
                .unwrap_or_default();
            let active_tool = self.active_tool;
            let wm_text = self.wm_text.clone();
            let wm_has_img = self.wm_image.is_some();
            let wm_color = self.wm_color;
            let wm_opacity = self.wm_opacity;
            let wm_font_size = self.wm_font_size;
            let wm_angle = self.wm_angle;
            let wm_pos = self.wm_position;
            let pn_pos = self.pn_position;
            let pn_fmt = self.pn_format;
            let pn_start = self.pn_start;
            let pn_font_size = self.pn_font_size;
            let pn_margin = self.pn_margin;
            let crop_l = self.crop_left;
            let crop_r = self.crop_right;
            let crop_t = self.crop_top;
            let crop_b = self.crop_bottom;
            let sig_page = self.sig_page;
            let mut clicked_display_idx: Option<usize> = None;

            egui::ScrollArea::both()
                .id_salt((
                    "pdf_live_scroll_preview_v2",
                    &self.single_pdf,
                    self.active_tool,
                ))
                .scroll_source(egui::scroll_area::ScrollSource {
                    drag: false,
                    ..Default::default()
                })
                .max_height(scroll_h)
                .min_scrolled_height(240.0)
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                .show(ui, |ui| {
                    for (display_idx, (orig_page_1based, rotation_deg, badge, dimmed)) in
                        display_pages.iter().enumerate()
                    {
                        let tex_idx = orig_page_1based.saturating_sub(1);
                        let is_selected = is_organize && self.preview_page_idx == display_idx;

                        // Subtle header line above page
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("Page {}", orig_page_1based))
                                    .font(theme::font_caption())
                                    .strong()
                                    .color(if is_selected {
                                        t.accent
                                    } else {
                                        t.text_secondary
                                    }),
                            );
                            if let Some((ref tag, kind)) = badge {
                                let (fg, bg, bd) = match kind {
                                    ToastKind::Success => {
                                        (t.success, t.success_bg, t.success_border)
                                    }
                                    ToastKind::Error => (t.error, t.error_bg, t.error_border),
                                    ToastKind::Warning => {
                                        (t.warning, t.warning_bg, t.warning_border)
                                    }
                                    ToastKind::Info => {
                                        (t.text_secondary, t.surface_subtle, t.border)
                                    }
                                };
                                ui_kit::badge_pill(ui, tag, fg, bg, bd);
                            }
                        });
                        ui.add_space(SP_4);

                        let (pw, ph) = avail_page_sizes
                            .get(tex_idx)
                            .copied()
                            .unwrap_or((595.28, 841.89));
                        let cached_tex = self.lazy_page_tex(tex_idx, {
                            let approx_w = (max_w * dpi).round() as u32;
                            (approx_w.div_ceil(128) * 128).clamp(384, max_px_cap)
                        });
                        let (raw_w, raw_h) = if let Some(tex) = cached_tex {
                            let [tw, th] = tex.size();
                            if rotation_deg % 180 != 0 {
                                (th as f32, tw as f32)
                            } else {
                                (tw as f32, th as f32)
                            }
                        } else if rotation_deg % 180 != 0 {
                            (ph, pw)
                        } else {
                            (pw, ph)
                        };
                        let scale = (max_w / raw_w.max(1.0)).min(max_h / raw_h.max(1.0));
                        let draw_size = Vec2::new(raw_w * scale, raw_h * scale);

                        let (outer_rect, resp) = ui.allocate_exact_size(
                            Vec2::new(
                                ui.available_width().max(draw_size.x + 8.0),
                                draw_size.y + 8.0,
                            ),
                            Sense::click(),
                        );
                        if resp.clicked() && is_organize {
                            clicked_display_idx = Some(display_idx);
                        }
                        let page_rect = Rect::from_center_size(outer_rect.center(), draw_size);

                        let desired_px = (draw_size.x * dpi).round() as u32;
                        let bucket_px = (desired_px.div_ceil(128) * 128).clamp(384, max_px_cap);
                        if ui.is_rect_visible(outer_rect) {
                            let have_exact = self.lazy_preview_cache.contains_key(&(
                                self.active_doc_request_id,
                                tex_idx,
                                bucket_px,
                            ));
                            if !have_exact {
                                to_request.push((tex_idx, bucket_px));
                            }
                        }

                        // Paper surface background (always white for PDF ink readability)
                        ui.painter().rect_filled(page_rect, 2.0, Color32::WHITE);
                        if let Some(tex) = cached_tex {
                            let uv_tl = Pos2::new(0.0, 0.0);
                            let uv_tr = Pos2::new(1.0, 0.0);
                            let uv_br = Pos2::new(1.0, 1.0);
                            let uv_bl = Pos2::new(0.0, 1.0);
                            let [u0, u1, u2, u3] = match rotation_deg.rem_euclid(360) {
                                90 => [uv_bl, uv_tl, uv_tr, uv_br],
                                180 => [uv_br, uv_bl, uv_tl, uv_tr],
                                270 => [uv_tr, uv_br, uv_bl, uv_tl],
                                _ => [uv_tl, uv_tr, uv_br, uv_bl],
                            };
                            let tint = if *dimmed {
                                Color32::from_rgba_unmultiplied(255, 255, 255, 110)
                            } else {
                                Color32::WHITE
                            };
                            let mut mesh = egui::Mesh::with_texture(tex.id());
                            mesh.vertices.push(egui::epaint::Vertex {
                                pos: page_rect.left_top(),
                                uv: u0,
                                color: tint,
                            });
                            mesh.vertices.push(egui::epaint::Vertex {
                                pos: page_rect.right_top(),
                                uv: u1,
                                color: tint,
                            });
                            mesh.vertices.push(egui::epaint::Vertex {
                                pos: page_rect.right_bottom(),
                                uv: u2,
                                color: tint,
                            });
                            mesh.vertices.push(egui::epaint::Vertex {
                                pos: page_rect.left_bottom(),
                                uv: u3,
                                color: tint,
                            });
                            mesh.add_triangle(0, 1, 2);
                            mesh.add_triangle(0, 2, 3);
                            ui.painter().add(egui::Shape::mesh(mesh));
                        } else if let Some(err) =
                            self.lazy_errors
                                .get(&(self.active_doc_request_id, tex_idx, bucket_px))
                        {
                            ui.scope_builder(
                                egui::UiBuilder::new().max_rect(page_rect.shrink(8.0)),
                                |ui| {
                                    ui.set_clip_rect(ui.clip_rect().intersect(page_rect));
                                    ui.label(egui::RichText::new(err).color(Color32::BLACK));
                                },
                            );
                        } else {
                            // Calm skeleton placeholder while page renders lazily
                            ui.painter()
                                .rect_filled(page_rect.shrink(2.0), 2.0, t.surface_subtle);
                            let lw = page_rect.width() * 0.6;
                            let x0 = page_rect.left() + page_rect.width() * 0.2;
                            for (k, frac) in [0.85, 0.95, 0.7, 0.9].iter().enumerate() {
                                let y = page_rect.top() + SP_32 + (k as f32) * SP_16;
                                if y + 8.0 < page_rect.bottom() {
                                    ui.painter().rect_filled(
                                        Rect::from_min_size(
                                            Pos2::new(x0, y),
                                            Vec2::new(lw * frac, 6.0),
                                        ),
                                        CornerRadius::same(3),
                                        t.border,
                                    );
                                }
                            }
                        }

                        let border_col = if is_selected {
                            t.accent
                        } else if *dimmed {
                            t.border
                        } else {
                            t.border_strong
                        };
                        ui.painter().rect_stroke(
                            page_rect,
                            2.0,
                            Stroke::new(if is_selected { 2.0_f32 } else { 1.0_f32 }, border_col),
                            StrokeKind::Middle,
                        );

                        // Live Tool-Specific Overlays
                        match active_tool {
                            Tool::Watermark => {
                                let in_range = wm_range_set
                                    .as_ref()
                                    .map(|s| s.contains(&(*orig_page_1based as u32)))
                                    .unwrap_or(true);
                                if in_range {
                                    let alpha = (wm_opacity.clamp(0.05, 1.0) * 230.0) as u8;
                                    let col = Color32::from_rgba_unmultiplied(
                                        (wm_color[0].clamp(0.0, 1.0) * 255.0) as u8,
                                        (wm_color[1].clamp(0.0, 1.0) * 255.0) as u8,
                                        (wm_color[2].clamp(0.0, 1.0) * 255.0) as u8,
                                        alpha,
                                    );
                                    if !wm_text.trim().is_empty() {
                                        let fsize = (wm_font_size
                                            * (page_rect.width() / pw.max(1.0))
                                            * 0.72)
                                            .clamp(10.0, 44.0);
                                        let angle_rad = -wm_angle.to_radians();
                                        let positions: Vec<Pos2> = match wm_pos {
                                            pdf_engine::WatermarkPosition::Center => {
                                                vec![page_rect.center()]
                                            }
                                            pdf_engine::WatermarkPosition::TopLeft => {
                                                vec![Pos2::new(
                                                    page_rect.left() + page_rect.width() * 0.24,
                                                    page_rect.top() + page_rect.height() * 0.16,
                                                )]
                                            }
                                            pdf_engine::WatermarkPosition::TopRight => {
                                                vec![Pos2::new(
                                                    page_rect.right() - page_rect.width() * 0.24,
                                                    page_rect.top() + page_rect.height() * 0.16,
                                                )]
                                            }
                                            pdf_engine::WatermarkPosition::BottomLeft => {
                                                vec![Pos2::new(
                                                    page_rect.left() + page_rect.width() * 0.24,
                                                    page_rect.bottom() - page_rect.height() * 0.16,
                                                )]
                                            }
                                            pdf_engine::WatermarkPosition::BottomRight => {
                                                vec![Pos2::new(
                                                    page_rect.right() - page_rect.width() * 0.24,
                                                    page_rect.bottom() - page_rect.height() * 0.16,
                                                )]
                                            }
                                            pdf_engine::WatermarkPosition::Tile => {
                                                let mut pts = Vec::new();
                                                for gy in [0.2, 0.5, 0.8] {
                                                    for gx in [0.25, 0.75] {
                                                        pts.push(Pos2::new(
                                                            page_rect.left()
                                                                + page_rect.width() * gx,
                                                            page_rect.top()
                                                                + page_rect.height() * gy,
                                                        ));
                                                    }
                                                }
                                                pts
                                            }
                                        };
                                        let painter = ui.painter().with_clip_rect(page_rect);
                                        for c in positions {
                                            let galley = ui.fonts(|f| {
                                                f.layout_no_wrap(
                                                    wm_text.trim().to_string(),
                                                    egui::FontId::proportional(fsize),
                                                    col,
                                                )
                                            });
                                            let gw = galley.size().x;
                                            let gh = galley.size().y;
                                            let cos_a = angle_rad.cos();
                                            let sin_a = angle_rad.sin();
                                            let pos = Pos2::new(
                                                c.x - ((gw * 0.5) * cos_a - (gh * 0.5) * sin_a),
                                                c.y - ((gw * 0.5) * sin_a + (gh * 0.5) * cos_a),
                                            );
                                            painter.add(
                                                egui::epaint::TextShape::new(pos, galley, col)
                                                    .with_angle(angle_rad),
                                            );
                                        }
                                    }
                                    if wm_has_img {
                                        let ir = Rect::from_center_size(
                                            page_rect.center(),
                                            Vec2::new(66.0, 22.0),
                                        );
                                        ui.painter().rect_filled(
                                            ir,
                                            CornerRadius::same(4),
                                            t.accent_soft.linear_multiply(0.9),
                                        );
                                        ui.painter().rect_stroke(
                                            ir,
                                            CornerRadius::same(4),
                                            Stroke::new(1.0_f32, t.accent),
                                            StrokeKind::Middle,
                                        );
                                        ui.painter().text(
                                            ir.center(),
                                            egui::Align2::CENTER_CENTER,
                                            "IMG STAMP",
                                            theme::font_micro(),
                                            t.accent,
                                        );
                                    }
                                }
                            }
                            Tool::PageNumbers => {
                                let in_range = pn_range_set
                                    .as_ref()
                                    .map(|s| s.contains(&(*orig_page_1based as u32)))
                                    .unwrap_or(true);
                                if in_range {
                                    let num =
                                        pn_start + (*orig_page_1based as u32).saturating_sub(1);
                                    let label = match pn_fmt {
                                        pdf_engine::PageNumberFormat::NumberOnly => {
                                            format!("{}", num)
                                        }
                                        pdf_engine::PageNumberFormat::PageN => {
                                            format!("Page {}", num)
                                        }
                                        pdf_engine::PageNumberFormat::OfTotal => {
                                            format!("{} / {}", num, doc_page_count.max(1))
                                        }
                                    };
                                    let m_px = (pn_margin * (page_rect.height() / ph.max(1.0)))
                                        .clamp(8.0, 48.0);
                                    let f_px =
                                        (pn_font_size * (page_rect.height() / ph.max(1.0)) * 1.1)
                                            .clamp(8.5, 22.0);
                                    let pos = match pn_pos {
                                        pdf_engine::PageNumberPosition::BottomLeft => Pos2::new(
                                            page_rect.left() + m_px + 12.0,
                                            page_rect.bottom() - m_px,
                                        ),
                                        pdf_engine::PageNumberPosition::BottomCenter => Pos2::new(
                                            page_rect.center().x,
                                            page_rect.bottom() - m_px,
                                        ),
                                        pdf_engine::PageNumberPosition::BottomRight => Pos2::new(
                                            page_rect.right() - m_px - 12.0,
                                            page_rect.bottom() - m_px,
                                        ),
                                        pdf_engine::PageNumberPosition::TopLeft => Pos2::new(
                                            page_rect.left() + m_px + 12.0,
                                            page_rect.top() + m_px,
                                        ),
                                        pdf_engine::PageNumberPosition::TopCenter => {
                                            Pos2::new(page_rect.center().x, page_rect.top() + m_px)
                                        }
                                        pdf_engine::PageNumberPosition::TopRight => Pos2::new(
                                            page_rect.right() - m_px - 12.0,
                                            page_rect.top() + m_px,
                                        ),
                                    };
                                    ui.painter().text(
                                        pos,
                                        egui::Align2::CENTER_CENTER,
                                        label,
                                        egui::FontId::proportional(f_px),
                                        Color32::from_rgb(30, 36, 46),
                                    );
                                }
                            }
                            Tool::Crop => {
                                let px_per_pt_x = page_rect.width() / pw.max(1.0);
                                let px_per_pt_y = page_rect.height() / ph.max(1.0);
                                let l = page_rect.left()
                                    + (crop_l.max(0.0) * px_per_pt_x).min(page_rect.width() - 4.0);
                                let r = page_rect.right()
                                    - (crop_r.max(0.0) * px_per_pt_x).min(page_rect.width() - 4.0);
                                let top = page_rect.top()
                                    + (crop_t.max(0.0) * px_per_pt_y).min(page_rect.height() - 4.0);
                                let b = page_rect.bottom()
                                    - (crop_b.max(0.0) * px_per_pt_y).min(page_rect.height() - 4.0);
                                let crop_rect = Rect::from_min_max(
                                    Pos2::new(l.min(r - 4.0), top.min(b - 4.0)),
                                    Pos2::new(r.max(l + 4.0), b.max(top + 4.0)),
                                );
                                ui.painter().rect_stroke(
                                    crop_rect,
                                    0.0,
                                    Stroke::new(1.8_f32, t.error),
                                    StrokeKind::Middle,
                                );
                            }
                            Tool::Sign if sig_page as usize == *orig_page_1based => {
                                self.signature_overlay(ui, page_rect, pw, ph, t.accent);
                            }
                            _ => {}
                        }
                        ui.add_space(SP_12);
                    }
                });

            if let Some(d_idx) = clicked_display_idx {
                self.preview_page_idx = d_idx;
            }
        });

        for (pidx, bpx) in to_request {
            self.request_lazy_page(pidx, bpx);
        }
    }
}

pub(super) type SignaturePreview = Arc<OnceLock<Result<(egui::TextureHandle, f32), String>>>;

fn load_signature(ctx: egui::Context, path: PathBuf) -> SignaturePreview {
    let pending = SignaturePreview::default();
    let result = pending.clone();
    rayon::spawn(move || {
        let image = pdf_engine::load_image_with_exif_orientation(&path).map(|img| {
            let aspect = img.height() as f32 / img.width() as f32;
            let rgba = img.thumbnail(1024, 1024).into_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &rgba);
            (
                ctx.load_texture("signature", pixels, egui::TextureOptions::LINEAR),
                aspect,
            )
        });
        let _ = result.set(image.map_err(|e| e.to_string()));
        ctx.request_repaint();
    });
    pending
}

// Work in preview coordinates. A corner's signs point away from its fixed opposite.
fn adjust_signature(
    page: Rect,
    rect: Rect,
    delta: Vec2,
    corner: Option<Vec2>,
    limits: (f32, f32),
) -> Rect {
    if let Some(dir) = corner {
        let anchor = rect.center() - rect.size() * dir * 0.5;
        let room = (page.center() - anchor) * dir + page.size() * 0.5;
        let ratio = rect.height() / rect.width();
        let axis = dir * Vec2::new(1., ratio);
        let max = limits.1.min(room.x).min(room.y / ratio).max(0.);
        let width =
            (rect.width() + delta.dot(axis) / axis.length_sq()).clamp(limits.0.min(max), max);
        Rect::from_two_pos(anchor, anchor + axis * width)
    } else {
        let top_left = (rect.min + delta).min(page.max - rect.size()).max(page.min);
        Rect::from_min_size(top_left, rect.size())
    }
}

impl RustPdfApp {
    fn signature_overlay(
        &mut self,
        ui: &mut egui::Ui,
        page: Rect,
        pw: f32,
        ph: f32,
        color: Color32,
    ) {
        let Some(path) = &self.sig_image else { return };
        let pending = self
            .sig_preview
            .get_or_insert_with(|| load_signature(ui.ctx().clone(), path.clone()));
        let Some(result) = pending.get() else { return };
        let Ok((tex, aspect)) = result else {
            ui.painter().text(
                page.center(),
                egui::Align2::CENTER_CENTER,
                "Cannot preview signature",
                theme::font_caption(),
                Color32::RED,
            );
            return;
        };
        let scale = page.width() / pw.max(1.);
        let max_pt = 320_f32.min(pw).min(ph / aspect);
        if max_pt <= 0. || scale <= 0. {
            return;
        }
        let width = self.sig_width_pt.min(max_pt);
        let size = Vec2::new(width * scale, width * aspect * page.height() / ph);
        let offset = (page.size() - size) * Vec2::new(self.sig_x_pct, 1. - self.sig_y_pct);
        let mut rect = Rect::from_min_size(page.min + offset, size);
        let id = ui.make_persistent_id(("sign", self.sig_page));
        let body = ui
            .interact(rect.expand(3.), id, Sense::drag())
            .on_hover_cursor(egui::CursorIcon::Grab);
        let corners = [
            Vec2::new(-1., -1.),
            Vec2::new(1., -1.),
            Vec2::new(-1., 1.),
            Vec2::new(1., 1.),
        ];
        // Pointer movement before the press may arrive in the same frame.
        let delta = |response: &egui::Response| {
            if response.drag_started() {
                return ui.input(
                    |i| match (i.pointer.interact_pos(), i.pointer.press_origin()) {
                        (Some(pos), Some(origin)) => pos - origin,
                        _ => Vec2::ZERO,
                    },
                );
            }
            response.drag_delta()
        };
        let mut action = body.dragged().then(|| (None, delta(&body)));
        for (index, dir) in corners.into_iter().enumerate() {
            let center = rect.center() + size * dir * 0.5;
            let cursor = if dir.x == dir.y {
                egui::CursorIcon::ResizeNwSe
            } else {
                egui::CursorIcon::ResizeNeSw
            };
            let handle = ui
                .interact(
                    Rect::from_center_size(center, Vec2::splat(14.)),
                    id.with(index),
                    Sense::drag(),
                )
                .on_hover_cursor(cursor);
            if handle.dragged() {
                action = Some((Some(dir), delta(&handle)));
            }
        }
        if let Some((corner, delta)) = action {
            if corner.is_none() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }
            rect = adjust_signature(page, rect, delta, corner, (40. * scale, max_pt * scale));
            if corner.is_some() {
                self.sig_width_pt = (rect.width() / scale).clamp(40., 320.);
            }
            let room = page.size() - rect.size();
            if room.x > 0.001 {
                self.sig_x_pct = ((rect.left() - page.left()) / room.x).clamp(0., 1.);
            }
            if room.y > 0.001 {
                self.sig_y_pct = ((page.bottom() - rect.bottom()) / room.y).clamp(0., 1.);
            }
        }
        ui.painter().image(
            tex.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
            Color32::WHITE,
        );
        ui.painter()
            .rect_stroke(rect, 0., Stroke::new(1.0_f32, color), StrokeKind::Outside);
        for dir in corners {
            ui.painter().circle(
                rect.center() + rect.size() * dir * 0.5,
                4.,
                Color32::WHITE,
                Stroke::new(1.5_f32, color),
            );
        }
    }
}

#[cfg(test)]
mod signature_tests {
    use super::*;

    #[test]
    fn signature_drag_and_resize() {
        let ctx = egui::Context::default();
        let tex = ctx.load_texture(
            "test",
            egui::ColorImage::filled([2, 1], Color32::BLACK),
            Default::default(),
        );
        let mut app = RustPdfApp {
            sig_image: Some("test.png".into()),
            sig_preview: Some(Arc::new(OnceLock::from(Ok((tex, 0.5))))),
            sig_width_pt: 100.,
            sig_x_pct: 0.5,
            sig_y_pct: 0.5,
            ..Default::default()
        };
        let page = Rect::from_min_size(Pos2::new(50., 50.), Vec2::splat(300.));
        let mut frame = |events| {
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        app.signature_overlay(ui, page, 300., 300., Color32::BLUE);
                    });
                },
            );
        };
        frame(vec![]);
        let mut drag = |start, end| {
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            frame(vec![egui::Event::PointerMoved(start), button(start, true)]);
            frame(vec![egui::Event::PointerMoved(end)]);
            frame(vec![button(end, false)]);
        };
        drag(page.center(), Pos2::new(20., 20.));
        drag(Pos2::new(150., 100.), Pos2::new(190., 120.));
        assert_eq!(app.sig_width_pt, 140.);
        assert_eq!((app.sig_x_pct, app.sig_y_pct), (0., 1.));
    }

    #[test]
    fn signature_corners_preserve_anchor_and_bounds() {
        let page = Rect::from_min_size(Pos2::ZERO, Vec2::splat(300.));
        let rect = Rect::from_center_size(page.center(), Vec2::new(100., 50.));
        for x in [-1., 1.] {
            for y in [-1., 1.] {
                let dir = Vec2::new(x, y);
                let anchor = |r: Rect| r.center() - r.size() * dir * 0.5;
                for (motion, width) in [(500., 200.), (-500., 40.)] {
                    let resized =
                        adjust_signature(page, rect, dir * motion, Some(dir), (40., 320.));
                    assert_eq!(anchor(rect), anchor(resized));
                    assert_eq!(resized.size(), Vec2::new(width, width / 2.));
                    assert!(page.contains_rect(resized));
                }
            }
        }
    }
}
