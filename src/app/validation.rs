use super::*;

impl RustPdfApp {
    pub(super) fn require_single_pdf(&self) -> Result<&PathBuf, String> {
        let Some(p) = self.single_pdf.as_ref() else {
            return Err("Select a PDF first.".to_string());
        };
        if !p.is_file() {
            return Err(format!("Selected PDF file not found: {}", p.display()));
        }
        Ok(p)
    }

    pub(crate) fn validate_for_save(&self, tool: Tool) -> Result<(), String> {
        match tool {
            Tool::Home => Ok(()),
            Tool::View => Ok(()),
            Tool::Organize => {
                self.require_single_pdf()?;
                if self.organize_pages.is_empty() {
                    return Err("At least 1 page is required to save.".into());
                }
                if let Some(info) = &self.single_info {
                    for pt in &self.organize_pages {
                        if pt.original_page == 0 || pt.original_page as usize > info.page_count {
                            return Err(format!(
                                "Page {} is out of bounds (1..={}).",
                                pt.original_page, info.page_count
                            ));
                        }
                    }
                }
                Ok(())
            }
            Tool::Merge => {
                if self.merge_files.is_empty() {
                    return Err("Add at least one PDF first.".into());
                }
                for p in &self.merge_files {
                    if !p.is_file() {
                        return Err(format!("PDF file not found: {}", p.display()));
                    }
                }
                Ok(())
            }
            Tool::Split => {
                self.require_single_pdf()?;
                if !self.split_burst_all {
                    let max_pages = self
                        .single_info
                        .as_ref()
                        .map(|i| i.page_count as u32)
                        .unwrap_or(u32::MAX);
                    if max_pages == 0 {
                        return Err("PDF has no pages.".into());
                    }
                    pdf_engine::validate_extract_ranges(&self.page_ranges, max_pages)
                        .map_err(|e| e.to_string())?;
                }
                Ok(())
            }
            Tool::ExtractPages => {
                self.require_single_pdf()?;
                let max_pages = self
                    .single_info
                    .as_ref()
                    .map(|i| i.page_count as u32)
                    .unwrap_or(u32::MAX);
                if max_pages == 0 {
                    return Err("PDF has no pages.".into());
                }
                pdf_engine::validate_extract_ranges(&self.page_ranges, max_pages)
                    .map_err(|e| e.to_string())?;
                Ok(())
            }
            Tool::RemovePages => {
                self.require_single_pdf()?;
                let max_pages = self
                    .single_info
                    .as_ref()
                    .map(|i| i.page_count as u32)
                    .unwrap_or(u32::MAX);
                if max_pages == 0 {
                    return Err("PDF has no pages.".into());
                }
                pdf_engine::validate_remove_ranges(&self.page_ranges, max_pages)
                    .map_err(|e| e.to_string())?;
                Ok(())
            }
            Tool::Rotate => {
                self.require_single_pdf()?;
                if !self.page_ranges.trim().is_empty() {
                    let max_pages = self
                        .single_info
                        .as_ref()
                        .map(|i| i.page_count as u32)
                        .unwrap_or(u32::MAX);
                    if max_pages == 0 {
                        return Err("PDF has no pages.".into());
                    }
                    pdf_engine::parse_page_ranges(&self.page_ranges, max_pages)
                        .map_err(|e| e.to_string())?;
                }
                Ok(())
            }
            Tool::Watermark => {
                self.require_single_pdf()?;
                if self.wm_text.trim().is_empty() && self.wm_image.is_none() {
                    return Err("Enter watermark text or select an image watermark.".into());
                }
                Ok(())
            }
            Tool::Sign => {
                self.require_single_pdf()?;
                let Some(sig) = self.sig_image.as_ref() else {
                    return Err("Select both a PDF and a signature image.".into());
                };
                if !sig.is_file() {
                    return Err(format!("Signature image not found: {}", sig.display()));
                }
                Self::check_readable_image_header(sig)?;
                if self.sig_page == 0 {
                    return Err("Target page must be at least 1.".into());
                }
                if let Some(info) = &self.single_info {
                    if info.page_count == 0 {
                        return Err("PDF has no pages.".into());
                    }
                    if self.sig_page as usize > info.page_count {
                        return Err(format!(
                            "Target page {} exceeds PDF page count ({}).",
                            self.sig_page, info.page_count
                        ));
                    }
                }
                Ok(())
            }
            Tool::Protect => {
                self.require_single_pdf()?;
                if self.sec_user_pw.is_empty() && self.sec_owner_pw.is_empty() {
                    return Err("Provide at least a user or owner password.".into());
                }
                if !self.sec_user_pw.is_empty()
                    && !self.sec_user_pw_confirm.is_empty()
                    && self.sec_user_pw != self.sec_user_pw_confirm
                {
                    return Err("User password confirmation does not match.".into());
                }
                if self.single_info.as_ref().is_some_and(|i| i.is_encrypted) {
                    return Err(
                        "PDF is already encrypted. Unlock it first before re-encrypting.".into(),
                    );
                }
                Ok(())
            }
            Tool::Crop => {
                self.require_single_pdf()?;
                if let Some(info) = &self.single_info {
                    if info.page_count == 0 {
                        return Err("PDF has no pages.".into());
                    }
                    let left = self.crop_left.max(0.0);
                    let right = self.crop_right.max(0.0);
                    let top = self.crop_top.max(0.0);
                    let bottom = self.crop_bottom.max(0.0);
                    for (idx, &(pw, ph)) in info.page_sizes_pt.iter().enumerate() {
                        let rw = pw - left - right;
                        let rh = ph - top - bottom;
                        if rw <= 20.0 || rh <= 20.0 {
                            return Err(format!(
                                "Crop margins are too large for page {} (resulting size {:.0}x{:.0} pt must exceed 20x20 pt).",
                                idx + 1,
                                rw,
                                rh
                            ));
                        }
                    }
                }
                Ok(())
            }
            Tool::Bookmarks => {
                self.require_single_pdf()?;
                for (title, page) in &self.bookmarks {
                    let t = title.trim();
                    if t.is_empty() {
                        continue;
                    }
                    if *page == 0 {
                        return Err(format!("Bookmark '{}' must target page >= 1.", t));
                    }
                    if let Some(info) = &self.single_info {
                        if *page as usize > info.page_count {
                            return Err(format!(
                                "Bookmark '{}' targets page {} (PDF has {} pages).",
                                t, page, info.page_count
                            ));
                        }
                    }
                }
                Ok(())
            }
            Tool::ImagesToPdf => {
                if self.img2pdf_files.is_empty() {
                    return Err("Add at least one image first.".into());
                }
                for p in &self.img2pdf_files {
                    if !p.is_file() {
                        return Err(format!("Image file not found: {}", p.display()));
                    }
                    Self::check_readable_image_header(p)?;
                }
                Ok(())
            }
            Tool::Overlay | Tool::Compare => {
                self.require_single_pdf()?;
                let Some(sec) = self.second_pdf.as_ref() else {
                    return Err(if tool == Tool::Overlay {
                        "Select both a base PDF and an overlay PDF.".into()
                    } else {
                        "Select both PDFs first.".into()
                    });
                };
                if !sec.is_file() {
                    return Err(format!("Second PDF file not found: {}", sec.display()));
                }
                Ok(())
            }
            Tool::Compress
            | Tool::SortPages
            | Tool::PagesPerSheet
            | Tool::ExtractImages
            | Tool::PageNumbers
            | Tool::PageSize
            | Tool::Flatten
            | Tool::RemoveMetadata
            | Tool::EditMetadata
            | Tool::Unlock
            | Tool::Repair
            | Tool::WebOptimize
            | Tool::PdfToImages
            | Tool::PdfToText => {
                self.require_single_pdf()?;
                Ok(())
            }
            Tool::Settings => Ok(()),
            Tool::Batch => {
                if self.batch_files.is_empty() {
                    return Err("Add at least one PDF to the batch queue first.".into());
                }
                Ok(())
            }
            Tool::Redact => {
                self.require_single_pdf()?;
                if self.redact_rects.is_empty() {
                    return Err("Draw at least one redaction box on the preview first.".into());
                }
                Ok(())
            }
        }
    }
}
