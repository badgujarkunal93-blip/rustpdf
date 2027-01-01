use super::*;

impl RustPdfApp {
    /// Spawn a non-blocking OS file dialog on a dedicated thread so the UI never freezes.
    pub(super) fn open_dialog<F>(&mut self, f: F)
    where
        F: FnOnce() -> DialogResult + Send + 'static,
    {
        if self.pending_dialog.is_some() || self.processing.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        match std::thread::Builder::new().spawn(move || {
            let _ = tx.send(f());
        }) {
            Ok(_) => self.pending_dialog = Some(rx),
            Err(err) => {
                self.status = StatusMessage::Error(format!("Cannot open file dialog. {err}"))
            }
        }
    }

    pub(super) fn pick_single_pdf_async(&mut self) {
        let multiple = cfg!(any(windows, target_os = "linux", target_os = "macos"))
            && matches!(self.active_tool, Tool::Home | Tool::View);
        let initial = self.last_used_dir.clone();
        self.open_dialog(move || {
            let mut d = rfd::FileDialog::new().add_filter("PDF", &["pdf"]);
            if let Some(dir) = initial {
                d = d.set_directory(dir);
            }
            if multiple {
                DialogResult::Files(DialogTarget::SinglePdf, d.pick_files())
            } else {
                DialogResult::File(DialogTarget::SinglePdf, d.pick_file())
            }
        });
    }

    pub(super) fn pick_merge_pdfs_async(&mut self) {
        let initial = self.last_used_dir.clone();
        self.open_dialog(move || {
            let mut d = rfd::FileDialog::new().add_filter("PDF", &["pdf"]);
            if let Some(dir) = initial {
                d = d.set_directory(dir);
            }
            DialogResult::Files(DialogTarget::MergeAdd, d.pick_files())
        });
    }

    pub(super) fn pick_images_async(&mut self) {
        let initial = self.last_used_dir.clone();
        self.open_dialog(move || {
            let mut d =
                rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp"]);
            if let Some(dir) = initial {
                d = d.set_directory(dir);
            }
            DialogResult::Files(DialogTarget::ImagesAdd, d.pick_files())
        });
    }

    pub(super) fn pick_second_pdf_async(&mut self) {
        let initial = self.last_used_dir.clone();
        self.open_dialog(move || {
            let mut d = rfd::FileDialog::new().add_filter("PDF", &["pdf"]);
            if let Some(dir) = initial {
                d = d.set_directory(dir);
            }
            DialogResult::File(DialogTarget::SecondPdf, d.pick_file())
        });
    }

    pub(super) fn pick_sign_image_async(&mut self) {
        let initial = self.last_used_dir.clone();
        self.open_dialog(move || {
            let mut d =
                rfd::FileDialog::new().add_filter("Image", &["png", "jpg", "jpeg", "webp", "bmp"]);
            if let Some(dir) = initial {
                d = d.set_directory(dir);
            }
            DialogResult::File(DialogTarget::SignImage, d.pick_file())
        });
    }

    pub(super) fn default_output_name(&self, suffix: &str) -> String {
        let stem = self
            .single_pdf
            .as_ref()
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
            .unwrap_or("document");
        format!("{}_{}.pdf", stem, suffix)
    }

    pub(super) fn save_pdf_dialog(&mut self, target: DialogTarget, default_name: &str) {
        let name = if default_name.ends_with(".pdf") {
            let suffix = default_name.trim_end_matches(".pdf");
            if self.single_pdf.is_some()
                && !matches!(
                    target,
                    DialogTarget::SaveMerge | DialogTarget::SaveImagesToPdf
                )
            {
                self.default_output_name(suffix)
            } else {
                default_name.to_string()
            }
        } else {
            default_name.to_string()
        };
        let initial_dir = self.last_used_dir.clone().or_else(|| {
            self.single_pdf
                .as_ref()
                .and_then(|p| p.parent())
                .map(|p| p.to_path_buf())
        });
        self.open_dialog(move || {
            let mut dlg = rfd::FileDialog::new()
                .set_file_name(&name)
                .add_filter("PDF", &["pdf"]);
            if let Some(dir) = initial_dir {
                dlg = dlg.set_directory(dir);
            }
            let picked = dlg.save_file();
            DialogResult::File(target, picked)
        });
    }

    pub(super) fn pick_folder_dialog(&mut self, target: DialogTarget) {
        let initial = self.last_used_dir.clone();
        self.open_dialog(move || {
            let mut d = rfd::FileDialog::new();
            if let Some(dir) = initial {
                d = d.set_directory(dir);
            }
            DialogResult::File(target, d.pick_folder())
        });
    }
}
