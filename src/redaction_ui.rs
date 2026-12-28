use super::*;
impl RustPdfApp {
    pub(super) fn ui_redact(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::tool_header(
            ui,
            IconKind::Redact,
            "Redact PDF",
            "Drag over sensitive areas. Review every page of the saved copy before sharing.",
        );
        ui.add_space(SP_12);
        self.studio_split(
            ui,
            |this, ui, w| {
                if this.single_pdf.is_none() {
                    this.single_pdf_panel(ui, w);
                    return;
                }
                let doc_pages = this
                    .single_info
                    .as_ref()
                    .map(|i| i.page_count)
                    .unwrap_or(this.preview_total_pages);
                let page_sizes = this.single_info.as_ref().map(|i| i.page_sizes_pt.clone()).unwrap_or_default();
                let preview_w_px = this.current_preview_max_width().min(960);
                let mut to_req: Vec<usize> = Vec::new();
                Self::framed_panel(ui, w, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(theme::type_section_title("Draw Redaction Boxes", t));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !this.redact_rects.is_empty() && ui_kit::ghost_button(ui, "Clear all", false, true).clicked() {
                                this.redact_rects.clear();
                            }
                        });
                    });
                    ui.add_space(SP_8);
                    if doc_pages == 0 {
                        ui.label(theme::type_muted("Inspecting PDF pages…", t));
                        return;
                    }
                    egui::ScrollArea::vertical()
                        .id_salt(("redact_preview_scroll_v2", &this.single_pdf))
                        .scroll_source(egui::scroll_area::ScrollSource { drag: false, ..Default::default() })
                        .max_height(520.0)
                        .show(ui, |ui| {
                            let img_w = (w - 48.0).clamp(240.0, 620.0);
                            for idx in 0..doc_pages {
                                let page_num = (idx + 1) as u32;
                                let (pw, ph) = page_sizes.get(idx).copied().unwrap_or((595.28, 841.89));
                                let tex = this.lazy_page_tex(idx, preview_w_px);
                                let aspect = if let Some(tx) = tex {
                                    let sz = tx.size_vec2();
                                    if sz.x > 0.0 { sz.y / sz.x } else { ph / pw.max(1.0) }
                                } else {
                                    ph / pw.max(1.0)
                                };
                                let draw_sz = Vec2::new(img_w, img_w * aspect);
                                ui.label(theme::type_caption(format!("Page {}", page_num), t));
                                let (rect, resp) = ui.allocate_exact_size(draw_sz, Sense::drag());
                                if ui.is_rect_visible(rect) && tex.is_none() {
                                    to_req.push(idx);
                                }
                                ui.painter().rect_filled(rect, 0.0, Color32::WHITE);
                                if let Some(tx) = tex {
                                    ui.painter().image(
                                        tx.id(),
                                        rect,
                                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                } else {
                                    ui.painter().rect_filled(rect.shrink(2.0), 0.0, t.surface_subtle);
                                }
                                ui.painter().rect_stroke(rect, 0.0, t.hairline(), StrokeKind::Middle);

                                for r in &this.redact_rects {
                                    if r.page == page_num {
                                        let nr = r.normalized();
                                        let br = Rect::from_min_max(
                                            Pos2::new(rect.left() + nr.x0 * rect.width(), rect.top() + nr.y0 * rect.height()),
                                            Pos2::new(rect.left() + nr.x1 * rect.width(), rect.top() + nr.y1 * rect.height()),
                                        );
                                        ui.painter().rect_filled(br, 0.0, Color32::BLACK);
                                        ui.painter().rect_stroke(br, 0.0, Stroke::new(1.5_f32, t.error), StrokeKind::Middle);
                                    }
                                }
                                if tex.is_some() && resp.drag_started() {
                                    if let Some(pos) = ui.input(|i| i.pointer.press_origin()) {
                                        let origin = Pos2::new(
                                            (pos.x - rect.left()) / rect.width(),
                                            (pos.y - rect.top()) / rect.height(),
                                        );
                                        this.redact_drag_start = Some((page_num, origin));
                                    }
                                }
                                if let Some((dp, start)) = this.redact_drag_start {
                                    if dp == page_num {
                                        if let Some(cur) = ui.ctx().pointer_interact_pos() {
                                            let anchor = rect.min + Vec2::new(start.x * rect.width(), start.y * rect.height());
                                            let preview = Rect::from_two_pos(anchor, cur).intersect(rect);
                                            ui.painter().rect_filled(preview, 0.0, t.error_bg.linear_multiply(0.75));
                                            ui.painter().rect_stroke(preview, 0.0, Stroke::new(1.5_f32, t.error), StrokeKind::Middle);
                                            if resp.drag_stopped() {
                                                let x0 = ((preview.left() - rect.left()) / rect.width()).clamp(0.0, 1.0);
                                                let y0 = ((preview.top() - rect.top()) / rect.height()).clamp(0.0, 1.0);
                                                let x1 = ((preview.right() - rect.left()) / rect.width()).clamp(0.0, 1.0);
                                                let y1 = ((preview.bottom() - rect.top()) / rect.height()).clamp(0.0, 1.0);
                                                if x1 > x0 && y1 > y0 {
                                                    this.redact_rects.push(pdf_engine::RedactionRect { page: page_num, x0, y0, x1, y1 });
                                                }
                                                this.redact_drag_start = None;
                                            }
                                        }
                                    }
                                }
                                ui.add_space(SP_12);
                            }
                        });
                });
                for pidx in to_req {
                    this.request_lazy_page(pidx, preview_w_px);
                }
            },
            |this, ui, w| {
                Self::framed_panel(ui, w, |ui| {
                    ui.label(theme::type_section_title("Redaction Regions", t));
                    ui.add_space(SP_4);
                    ui.label(theme::type_caption(format!("{} box(es) marked", this.redact_rects.len()), t));
                    let mut remove_idx = None;
                    for (i, r) in this.redact_rects.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(theme::type_caption(format!("P{} ({:.0}%, {:.0}%)", r.page, r.x0 * 100.0, r.y0 * 100.0), t));
                            if ui_kit::icon_button(ui, 24.0, false, true, true, "Remove box", |p, rect, c| {
                                icons::paint_ui_icon(p, rect, UiIcon::X, c);
                            })
                            .clicked()
                            {
                                remove_idx = Some(i);
                            }
                        });
                    }
                    if let Some(i) = remove_idx {
                        this.redact_rects.remove(i);
                    }
                    ui.add_space(SP_12);
                    ui.label(theme::type_muted(
                        "Every page becomes an image. Searchable text, links, forms and digital signatures are lost. Keep the original.",
                        t,
                    ));
                    ui.add_space(SP_16);
                    let can_go = this.single_pdf.is_some() && !this.redact_rects.is_empty();
                    if ui_kit::primary_button(ui, "Save redacted copy", can_go, true).clicked() {
                        if let Err(err) = this.validate_for_save(Tool::Redact) {
                            this.status = StatusMessage::Error(err);
                        } else {
                            this.save_pdf_dialog(DialogTarget::SaveRedact, "redacted.pdf");
                        }
                    }
                });
            },
        );
    }
}

#[test]
fn changing_documents_discards_boxes_and_unfinished_drag() {
    let mut app = RustPdfApp::default();
    app.redact_rects.push(pdf_engine::RedactionRect {
        page: 1,
        x0: 0.,
        y0: 0.,
        x1: 1.,
        y1: 1.,
    });
    app.redact_drag_start = Some((1, Pos2::ZERO));
    let dir = crate::tests::TempDirGuard::new("different");
    let path = dir.join("different.pdf");
    crate::tests::p2_make_pdf(&path, 1, "Different document");
    let info = pdf_engine::inspect_pdf(&path).unwrap();
    app.set_single_pdf_with_info(path, info);
    assert!(app.redact_rects.is_empty());
    assert!(app.redact_drag_start.is_none());
}
