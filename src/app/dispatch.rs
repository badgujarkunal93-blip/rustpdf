use super::*;

impl RustPdfApp {
    fn format_compression_msg(before: u64, after: u64, out: &Path) -> String {
        if after < before && before > 0 {
            let pct = ((before - after) as f64 / before as f64) * 100.0;
            format!(
                "{} -> {} ({:.1}% saved) | {}",
                pdf_engine::format_bytes(before),
                pdf_engine::format_bytes(after),
                pct,
                out.display()
            )
        } else {
            format!(
                "{} -> {} (Already optimized) | {}",
                pdf_engine::format_bytes(before),
                pdf_engine::format_bytes(after),
                out.display()
            )
        }
    }

    pub(super) fn needs_overwrite_confirmation(&self, res: &DialogResult) -> bool {
        if !self.config.ask_before_overwrite {
            return false;
        }
        if let DialogResult::File(DialogTarget::SaveOriginal(_), Some(path)) = res {
            return path.exists();
        }
        false
    }

    pub(super) fn handle_dialog_result(&mut self, res: DialogResult) {
        if let DialogResult::File(ref target, Some(ref p)) = res {
            let would_replace_pdf_source = matches!(
                target,
                DialogTarget::SaveOrganize(_) | DialogTarget::SaveSelectedPdf
            );
            let would_replace_text_source = matches!(target, DialogTarget::SaveSelectedText);
            if (would_replace_pdf_source || would_replace_text_source)
                && self.single_pdf.as_ref().is_some_and(|input| {
                    let out_path = if would_replace_pdf_source {
                        Self::ensure_pdf_extension(p.clone())
                    } else {
                        p.clone()
                    };
                    Self::paths_match(input, &out_path)
                })
            {
                self.status =
                    StatusMessage::Error("Choose a different filename to save a copy.".into());
                return;
            }
            self.note_used_dir(p);
        }
        if self.needs_overwrite_confirmation(&res) {
            self.pending_overwrite = Some(res);
            return;
        }
        self.execute_dialog_result(res);
    }

    pub(super) fn execute_dialog_result(&mut self, res: DialogResult) {
        match res {
            DialogResult::Files(DialogTarget::MergeAdd, Some(files)) => {
                if let Some(first) = files.first() {
                    self.note_used_dir(first);
                }
                for f in files {
                    self.request_file_meta(&f, true);
                    self.merge_files.push(f);
                    self.merge_ranges.push(String::new());
                }
            }
            DialogResult::Files(DialogTarget::BatchAdd, Some(files)) => {
                if let Some(first) = files.first() {
                    self.note_used_dir(first);
                }
                for f in files {
                    self.request_file_meta(&f, true);
                    self.batch_files.push(f);
                    self.batch_statuses.push(pdf_engine::BatchStatus::Pending);
                }
            }
            DialogResult::File(DialogTarget::WatermarkImage, Some(f)) => {
                self.wm_image = Some(f);
            }
            DialogResult::Files(DialogTarget::ImagesAdd, Some(files)) => {
                if let Some(first) = files.first() {
                    self.note_used_dir(first);
                }
                for f in &files {
                    self.request_file_meta(f, false);
                }
                self.img2pdf_files.extend(files);
            }
            DialogResult::Files(DialogTarget::SinglePdf, Some(files)) => {
                self.navigate_to(Tool::View);
                for path in files {
                    self.load_single_pdf(path);
                    self.sync_viewer_with_active_pdf();
                }
            }
            DialogResult::File(DialogTarget::SinglePdf, Some(f)) => {
                if matches!(self.active_tool, Tool::Home | Tool::Settings) {
                    self.navigate_to(Tool::View);
                }
                self.load_single_pdf(f);
            }
            DialogResult::File(DialogTarget::SecondPdf, Some(f)) => {
                self.second_pdf = Some(f);
                self.compare_report = None;
            }
            DialogResult::File(DialogTarget::SignImage, Some(f)) => {
                self.sig_preview = None;
                self.sig_image = Some(f);
            }

            DialogResult::File(DialogTarget::SaveMerge, Some(raw_out)) => {
                let out = Self::ensure_pdf_extension(raw_out);
                let items: Vec<(PathBuf, String)> = self
                    .merge_files
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        (
                            p.clone(),
                            self.merge_ranges.get(i).cloned().unwrap_or_default(),
                        )
                    })
                    .collect();
                let out_work = out.clone();
                self.run_async("Merging PDFs...", Some(out), move |cancel| {
                    pdf_engine::merge_pdfs_with_ranges_cancellable(&items, &out_work, Some(&cancel))
                        .map(|n| format!("Merged {} pages -> {}", n, out_work.display()))
                        .map_err(|e| e.to_string())
                });
            }
            DialogResult::File(DialogTarget::BurstDir, Some(dir)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let dir_work = dir.clone();
                    self.run_async("Bursting PDF pages...", Some(dir), move |cancel| {
                        pdf_engine::split_pdf_cancellable(
                            &input,
                            "",
                            true,
                            &dir_work,
                            Some(&cancel),
                        )
                        .map(|n| format!("Exported {} PDFs -> {}", n, dir_work.display()))
                        .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveSplit, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let ranges = self.page_ranges.clone();
                    let out_work = out.clone();
                    self.run_async("Splitting PDF...", Some(out), move |cancel| {
                        pdf_engine::split_pdf_cancellable(
                            &input,
                            &ranges,
                            false,
                            &out_work,
                            Some(&cancel),
                        )
                        .map(|n| format!("Extracted {} pages -> {}", n, out_work.display()))
                        .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveCompress, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let use_custom = self.compress_use_custom;
                    let level = self.compress_level;
                    let q = self.compress_quality;
                    let max_dim = if self.compress_max_dim > 0 {
                        Some(self.compress_max_dim)
                    } else {
                        None
                    };
                    let target_kb = if self.compress_target_kb_enabled {
                        Some(self.compress_target_kb.max(20))
                    } else {
                        None
                    };
                    let strip_meta = self.compress_strip_meta;
                    let out_work = out.clone();
                    self.run_async("Compressing PDF...", Some(out), move |cancel| {
                        let res = if use_custom || target_kb.is_some() {
                            pdf_engine::compress_pdf_advanced_cancellable(
                                &input,
                                &out_work,
                                q,
                                max_dim,
                                target_kb,
                                strip_meta,
                                Some(&cancel),
                            )
                        } else {
                            pdf_engine::compress_pdf_cancellable(
                                &input,
                                &out_work,
                                level,
                                Some(&cancel),
                            )
                        };
                        res.map(|(b, a)| Self::format_compression_msg(b, a, &out_work))
                            .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(
                target @ (DialogTarget::SaveOrganize(_) | DialogTarget::SaveOriginal(_)),
                Some(raw_out),
            ) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = match target {
                        DialogTarget::SaveOriginal(id)
                            if id == self.active_doc_request_id && input == raw_out =>
                        {
                            input.clone()
                        }
                        DialogTarget::SaveOrganize(id) if id == self.active_doc_request_id => {
                            Self::ensure_pdf_extension(raw_out)
                        }
                        _ => return,
                    };
                    let ops = self.organize_pages.clone();
                    let out_work = out.clone();
                    self.run_async("Applying page changes...", Some(out), move |cancel| {
                        pdf_engine::transform_pages_cancellable(
                            &input,
                            &out_work,
                            &ops,
                            Some(&cancel),
                        )
                        .map(|n| format!("Saved {} pages -> {}", n, out_work.display()))
                        .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveSelectedPdf, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let ops = self.selected_page_transforms();
                    if ops.is_empty() {
                        self.status =
                            StatusMessage::Error("Select at least one page to export.".into());
                        return;
                    }
                    let out = Self::ensure_pdf_extension(raw_out);
                    let out_work = out.clone();
                    self.run_async(
                        "Exporting selected pages as PDF...",
                        Some(out),
                        move |cancel| {
                            pdf_engine::transform_pages_cancellable(
                                &input,
                                &out_work,
                                &ops,
                                Some(&cancel),
                            )
                            .map(|n| {
                                format!("Exported {} selected pages -> {}", n, out_work.display())
                            })
                            .map_err(|e| e.to_string())
                        },
                    );
                }
            }
            DialogResult::File(
                target @ (DialogTarget::SelectedImagesPngDir | DialogTarget::SelectedImagesJpgDir),
                Some(dir),
            ) => {
                if let Some(input) = self.single_pdf.clone() {
                    let ops = self.selected_page_transforms();
                    if ops.is_empty() {
                        self.status =
                            StatusMessage::Error("Select at least one page to export.".into());
                        return;
                    }
                    let format = match target {
                        DialogTarget::SelectedImagesPngDir => pdf_engine::ImageExportFormat::Png,
                        _ => pdf_engine::ImageExportFormat::Jpg,
                    };
                    let dir_work = dir.clone();
                    let dpi = 150;
                    self.run_async(
                        "Exporting selected pages as images...",
                        Some(dir),
                        move |cancel| {
                            pdf_engine::pdf_pages_to_images_cancellable(
                                &input,
                                &dir_work,
                                &ops,
                                format,
                                dpi,
                                Some(&cancel),
                            )
                            .map(|n| {
                                format!(
                                    "Exported {} selected pages as {} images -> {}",
                                    n,
                                    format.ext(),
                                    dir_work.display()
                                )
                            })
                            .map_err(|e| e.to_string())
                        },
                    );
                }
            }
            DialogResult::File(DialogTarget::SaveSelectedText, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let ops = self.selected_page_transforms();
                    if ops.is_empty() {
                        self.status =
                            StatusMessage::Error("Select at least one page to export.".into());
                        return;
                    }
                    let mut out = raw_out;
                    if out.extension().is_none() {
                        out.set_extension("txt");
                    }
                    let out_work = out.clone();
                    self.run_async(
                        "Extracting text from selected pages...",
                        Some(out),
                        move |cancel| {
                            pdf_engine::pdf_pages_to_text_cancellable(
                                &input,
                                &out_work,
                                &ops,
                                Some(&cancel),
                            )
                            .map(|(pages, chars)| {
                                format!(
                                    "Exported text from {} selected pages ({} chars) -> {}",
                                    pages,
                                    chars,
                                    out_work.display()
                                )
                            })
                            .map_err(|e| e.to_string())
                        },
                    );
                }
            }
            DialogResult::File(DialogTarget::SaveRotate, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let ranges = self.page_ranges.clone();
                    let deg = self.bulk_rotate_deg;
                    let out_work = out.clone();
                    self.run_async("Rotating pages...", Some(out), move |cancel| {
                        pdf_engine::rotate_pages_bulk_cancellable(
                            &input,
                            &out_work,
                            &ranges,
                            deg,
                            Some(&cancel),
                        )
                        .map(|n| format!("Rotated {} pages -> {}", n, out_work.display()))
                        .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveRemove, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let ranges = self.page_ranges.clone();
                    let out_work = out.clone();
                    self.run_async("Removing pages...", Some(out), move |cancel| {
                        pdf_engine::remove_pages_cancellable(
                            &input,
                            &out_work,
                            &ranges,
                            Some(&cancel),
                        )
                        .map(|n| format!("Removed {} pages -> {}", n, out_work.display()))
                        .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveExtract, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let ranges = self.page_ranges.clone();
                    let out_work = out.clone();
                    self.run_async("Extracting pages...", Some(out), move |cancel| {
                        pdf_engine::split_pdf_cancellable(
                            &input,
                            &ranges,
                            false,
                            &out_work,
                            Some(&cancel),
                        )
                        .map(|n| format!("Extracted {} pages -> {}", n, out_work.display()))
                        .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveSort, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let mode = self.sort_mode;
                    let out_work = out.clone();
                    self.run_async("Sorting pages...", Some(out), move |cancel| {
                        pdf_engine::sort_pages_mode_cancellable(
                            &input,
                            &out_work,
                            mode,
                            Some(&cancel),
                        )
                        .map(|n| format!("Sorted {} pages -> {}", n, out_work.display()))
                        .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveImagesToPdf, Some(raw_out)) => {
                let out = Self::ensure_pdf_extension(raw_out);
                let files = self.img2pdf_files.clone();
                let preset = self.img2pdf_preset;
                let margin = self.img2pdf_margin;
                let out_work = out.clone();
                self.run_async("Building PDF from images...", Some(out), move |cancel| {
                    pdf_engine::images_to_pdf_cancellable(
                        &files,
                        &out_work,
                        preset,
                        margin,
                        Some(&cancel),
                    )
                    .map(|n| format!("Created {}-page PDF -> {}", n, out_work.display()))
                    .map_err(|e| e.to_string())
                });
            }
            DialogResult::File(DialogTarget::ExtractImagesDir, Some(dir)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let dir_work = dir.clone();
                    self.run_async("Extracting embedded images...", Some(dir), move |cancel| {
                        match pdf_engine::extract_images_from_pdf_cancellable(
                            &input,
                            &dir_work,
                            Some(&cancel),
                        ) {
                            Ok(0) => {
                                Err("No embedded raster images found in this PDF.".to_string())
                            }
                            Ok(n) => {
                                Ok(format!("Extracted {} images -> {}", n, dir_work.display()))
                            }
                            Err(e) => Err(e.to_string()),
                        }
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveWatermark, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let cfg = pdf_engine::WatermarkConfig {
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
                    let out_work = out.clone();
                    self.run_async("Applying watermark...", Some(out), move |cancel| {
                        pdf_engine::add_watermark_advanced_cancellable(
                            &input,
                            &out_work,
                            &cfg,
                            Some(&cancel),
                        )
                        .map(|n| format!("Watermarked {} pages -> {}", n, out_work.display()))
                        .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SavePageNumbers, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let opts = pdf_engine::PageNumberOptions {
                        position: self.pn_position,
                        format: self.pn_format,
                        start_number: self.pn_start,
                        font_size: self.pn_font_size,
                        margin_pt: self.pn_margin,
                        page_range: self.pn_range.clone(),
                    };
                    let out_work = out.clone();
                    self.run_async("Stamping page numbers...", Some(out), move |cancel| {
                        pdf_engine::add_page_numbers_advanced_cancellable(
                            &input,
                            &out_work,
                            &opts,
                            Some(&cancel),
                        )
                        .map(|n| format!("Numbered {} pages -> {}", n, out_work.display()))
                        .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveOverlay, Some(raw_out)) => {
                if let (Some(base), Some(ov)) = (self.single_pdf.clone(), self.second_pdf.clone()) {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let out_work = out.clone();
                    self.run_async("Overlaying PDFs...", Some(out), move |cancel| {
                        pdf_engine::overlay_pdf_cancellable(&base, &ov, &out_work, Some(&cancel))
                            .map(|n| format!("Overlaid {} pages -> {}", n, out_work.display()))
                            .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveSign, Some(raw_out)) => {
                if let (Some(input), Some(sig)) = (self.single_pdf.clone(), self.sig_image.clone())
                {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let (pg, xp, yp, wp) = (
                        self.sig_page,
                        self.sig_x_pct,
                        self.sig_y_pct,
                        self.sig_width_pt,
                    );
                    let out_work = out.clone();
                    self.run_async("Signing PDF...", Some(out), move |cancel| {
                        pdf_engine::sign_pdf_cancellable(
                            &input,
                            &sig,
                            &out_work,
                            pdf_engine::SignaturePlacement {
                                target_page: pg,
                                x_pct: xp,
                                y_pct: yp,
                                width_pt: wp,
                            },
                            Some(&cancel),
                        )
                        .map(|_| format!("Signed PDF -> {}", out_work.display()))
                        .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveCrop, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let (t, r, b, l) = (
                        self.crop_top,
                        self.crop_right,
                        self.crop_bottom,
                        self.crop_left,
                    );
                    let out_work = out.clone();
                    self.run_async("Cropping PDF pages...", Some(out), move |cancel| {
                        pdf_engine::crop_pdf_cancellable(
                            &input,
                            &out_work,
                            t,
                            r,
                            b,
                            l,
                            Some(&cancel),
                        )
                        .map(|n| format!("Cropped {} pages -> {}", n, out_work.display()))
                        .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveNup, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let nup = self.n_up;
                    let out_work = out.clone();
                    self.run_async("Generating N-up sheets...", Some(out), move |cancel| {
                        pdf_engine::pages_per_sheet_cancellable(
                            &input,
                            &out_work,
                            nup,
                            Some(&cancel),
                        )
                        .map(|n| format!("Created {}-sheet N-up PDF -> {}", n, out_work.display()))
                        .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SavePageSize, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let ps = self.target_page_size;
                    let out_work = out.clone();
                    self.run_async("Resizing PDF pages...", Some(out), move |cancel| {
                        pdf_engine::resize_pdf_pages_cancellable(
                            &input,
                            &out_work,
                            ps,
                            Some(&cancel),
                        )
                        .map(|n| format!("Resized {} pages -> {}", n, out_work.display()))
                        .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveFlatten, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let out_work = out.clone();
                    self.run_async("Flattening PDF...", Some(out), move |cancel| {
                        pdf_engine::flatten_pdf_cancellable(&input, &out_work, Some(&cancel))
                            .map(|n| format!("Flattened {} pages -> {}", n, out_work.display()))
                            .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveRemoveMeta, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let out_work = out.clone();
                    self.run_async("Stripping metadata...", Some(out), move |cancel| {
                        pdf_engine::remove_metadata_cancellable(&input, &out_work, Some(&cancel))
                            .map(|_| format!("Metadata stripped -> {}", out_work.display()))
                            .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveEditMeta, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let meta = self.meta_edit.clone();
                    let out_work = out.clone();
                    self.run_async("Updating metadata...", Some(out), move |cancel| {
                        pdf_engine::edit_metadata_cancellable(
                            &input,
                            &out_work,
                            &meta,
                            Some(&cancel),
                        )
                        .map(|_| format!("Saved metadata -> {}", out_work.display()))
                        .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveBookmarks, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let bms = self.bookmarks.clone();
                    let out_work = out.clone();
                    self.run_async("Writing bookmarks...", Some(out), move |cancel| {
                        pdf_engine::edit_bookmarks_cancellable(
                            &input,
                            &out_work,
                            &bms,
                            Some(&cancel),
                        )
                        .map(|n| format!("Saved {} bookmarks -> {}", n, out_work.display()))
                        .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveProtect, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let (up, op) = (self.sec_user_pw.clone(), self.sec_owner_pw.clone());
                    let perms = pdf_engine::PdfPermissions {
                        allow_print: self.sec_allow_print,
                        allow_copy: self.sec_allow_copy,
                        allow_edit: self.sec_allow_edit,
                    };
                    let out_work = out.clone();
                    self.run_async("Encrypting PDF (AES-256)...", Some(out), move |cancel| {
                        pdf_engine::protect_pdf_aes256_cancellable(
                            &input,
                            &out_work,
                            &up,
                            &op,
                            perms,
                            Some(&cancel),
                        )
                        .map(|_| format!("Encrypted PDF (AES-256) -> {}", out_work.display()))
                        .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveUnlock, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let pw = self.sec_unlock_pw.clone();
                    let out_work = out.clone();
                    self.run_async("Unlocking PDF...", Some(out), move |cancel| {
                        pdf_engine::unlock_pdf_cancellable(&input, &out_work, &pw, Some(&cancel))
                            .map(|_| format!("Unlocked PDF -> {}", out_work.display()))
                            .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveRepair, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let out_work = out.clone();
                    self.run_async("Repairing PDF structure...", Some(out), move |cancel| {
                        pdf_engine::repair_pdf_cancellable(&input, &out_work, Some(&cancel))
                            .map(|n| format!("Repaired {} pages -> {}", n, out_work.display()))
                            .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveWebOpt, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let out_work = out.clone();
                    self.run_async("Optimizing for web...", Some(out), move |cancel| {
                        pdf_engine::web_optimize_pdf_cancellable(&input, &out_work, Some(&cancel))
                            .map(|(b, a)| Self::format_compression_msg(b, a, &out_work))
                            .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::PdfToImagesDir, Some(dir)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let fmt = self.pdf2img_format;
                    let dpi = self.pdf2img_dpi;
                    let dir_work = dir.clone();
                    self.run_async("Rendering pages to images...", Some(dir), move |cancel| {
                        pdf_engine::pdf_to_images_cancellable(
                            &input,
                            &dir_work,
                            fmt,
                            dpi,
                            Some(&cancel),
                        )
                        .map(|n| {
                            format!(
                                "Exported {} {} image(s) -> {}",
                                n,
                                fmt.ext().to_uppercase(),
                                dir_work.display()
                            )
                        })
                        .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SavePdfToText, Some(out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out_path = if out.extension().is_none() {
                        out.with_extension("txt")
                    } else {
                        out
                    };
                    let out_work = out_path.clone();
                    self.run_async("Extracting text...", Some(out_path), move |cancel| {
                        pdf_engine::pdf_to_text_cancellable(&input, &out_work, Some(&cancel))
                            .map(|(p, c)| {
                                format!(
                                    "Extracted {} chars from {} pages -> {}",
                                    c,
                                    p,
                                    out_work.display()
                                )
                            })
                            .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SaveRedact, Some(raw_out)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let out = Self::ensure_pdf_extension(raw_out);
                    let expected = self.redact_source_mtime;
                    let rects = self.redact_rects.clone();
                    let out_work = out.clone();
                    self.run_async("Creating redacted copy...", Some(out), move |cancel| {
                        if expected.is_none() || Self::file_mtime(&input) != expected {
                            return Err("Source changed or is unavailable. Reopen it and mark the areas again.".into());
                        }
                        pdf_engine::redact_pdf_cancellable(&input, &out_work, &rects, Some(&cancel))
                            .map(|n| {
                                format!(
                                    "Saved image-only PDF. Redacted {} region(s) -> {}",
                                    n,
                                    out_work.display()
                                )
                            })
                            .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::SplitOutDir, Some(dir)) => {
                if let Some(input) = self.single_pdf.clone() {
                    let mode = match self.split_mode_idx {
                        2 => pdf_engine::SplitMode::EveryN(self.split_every_n.max(1)),
                        3 => pdf_engine::SplitMode::BySizeKb(self.split_size_kb.max(32)),
                        4 => pdf_engine::SplitMode::ByBookmarks,
                        _ => pdf_engine::SplitMode::BurstAll,
                    };
                    let dir_work = dir.clone();
                    self.run_async("Splitting PDF...", Some(dir), move |cancel| {
                        pdf_engine::split_pdf_advanced_cancellable(
                            &input,
                            mode,
                            &dir_work,
                            Some(&cancel),
                        )
                        .map(|n| format!("Created {} split PDF(s) -> {}", n, dir_work.display()))
                        .map_err(|e| e.to_string())
                    });
                }
            }
            DialogResult::File(DialogTarget::BatchOutDir, Some(dir)) => {
                self.batch_out_dir = Some(dir.clone());
                self.note_used_dir(&dir);
            }
            DialogResult::File(DialogTarget::DefaultOutputDir, Some(dir)) => {
                self.config.default_output_dir = Some(dir.clone());
                self.last_used_dir = Some(dir.clone());
                if self.batch_out_dir.is_none() {
                    self.batch_out_dir = Some(dir);
                }
                self.save_settings();
            }
            _ => {}
        }
    }
}
