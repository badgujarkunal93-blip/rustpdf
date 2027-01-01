use super::*;

pub(super) struct DocumentTab {
    id: u64,
    path: PathBuf,
    pub(super) viewer: crate::viewer::ViewerState,
    info: Option<PdfInfo>,
    inspection: Option<InspectTask>,
}

impl RustPdfApp {
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    pub(super) fn prepare_tabs(&mut self) {
        let mut tabs: Vec<_> = self
            .parked
            .iter()
            .map(|t| (t.id, t.path.clone(), t.viewer.dirty()))
            .collect();
        if let Some(path) = self.viewer.path().or(self.single_pdf.as_deref()) {
            tabs.push((
                self.active_doc_request_id,
                path.to_owned(),
                self.viewer.dirty(),
            ));
        }
        tabs.sort_by_key(|t| t.0);
        self.viewer.tabs = tabs;
    }

    fn park_current(&mut self) {
        let Some(path) = self.viewer.path().map(Path::to_owned) else {
            return;
        };
        self.viewer.park();
        self.parked.push(DocumentTab {
            id: self.active_doc_request_id,
            path,
            viewer: std::mem::take(&mut self.viewer),
            info: self.single_info.take(),
            inspection: self.pending_inspect.take(),
        });
    }

    pub(super) fn select_tab(&mut self, id: u64) {
        if let Some(index) = self.parked.iter().position(|t| t.id == id) {
            let tab = self.parked.remove(index);
            self.park_current();
            self.clear_single_pdf();
            self.active_doc_request_id = id;
            self.viewer_synced_request_id = id;
            self.viewer = tab.viewer;
            self.pending_inspect = tab.inspection;
            self.redact_source_mtime = Self::file_mtime(&tab.path);
            self.single_pdf = Some(tab.path.clone());
            if let Some(info) = tab.info {
                self.apply_loaded_pdf_info(tab.path, info);
            }
        }
        self.navigate_to(Tool::View);
    }

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    pub(super) fn close_tab(&mut self, id: u64) {
        if let Some(index) = self.parked.iter().position(|t| t.id == id) {
            if self.parked[index].viewer.confirm_leave() {
                self.parked.remove(index);
            }
        } else if id == self.active_doc_request_id {
            self.clear_single_pdf();
            if self.single_pdf.is_none() && self.active_tool == Tool::View {
                if let Some(tab) = self.parked.last() {
                    self.select_tab(tab.id);
                } else {
                    self.navigate_to(Tool::Home);
                }
            }
        }
    }

    pub(super) fn run_async<F>(
        &mut self,
        label: impl Into<String>,
        output_path: Option<PathBuf>,
        work: F,
    ) where
        F: FnOnce(CancelFlag) -> Result<String, String> + Send + 'static,
    {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_worker = Arc::clone(&cancel);
        self.status = StatusMessage::Idle;
        self.last_output_path = None;
        self.processing = Some(ProcessingTask {
            label: label.into(),
            started_at: Instant::now(),
            rx,
            cancel,
            cancelling: false,
            output_path,
        });
        if let Err(err) = std::thread::Builder::new().spawn(move || {
            let _ = tx.send(ProcessingOutcome::Message(work(cancel_worker)));
        }) {
            self.processing = None;
            self.status = StatusMessage::Error(format!("Could not start background task. {err}"));
        }
    }

    pub(super) fn run_compare_async(&mut self, a: PathBuf, b: PathBuf) {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_worker = Arc::clone(&cancel);
        self.status = StatusMessage::Idle;
        self.last_output_path = None;
        self.processing = Some(ProcessingTask {
            label: "Comparing PDFs...".to_string(),
            started_at: Instant::now(),
            rx,
            cancel,
            cancelling: false,
            output_path: None,
        });
        if let Err(err) = std::thread::Builder::new().spawn(move || {
            if let Err(e) = pdf_engine::check_cancel(Some(&cancel_worker)) {
                let _ = tx.send(ProcessingOutcome::Compare(Err(e.to_string())));
                return;
            }
            let res = pdf_engine::compare_pdfs(&a, &b).map_err(|e| e.to_string());
            if let Err(e) = pdf_engine::check_cancel(Some(&cancel_worker)) {
                let _ = tx.send(ProcessingOutcome::Compare(Err(e.to_string())));
                return;
            }
            let _ = tx.send(ProcessingOutcome::Compare(res));
        }) {
            self.processing = None;
            self.status = StatusMessage::Error(format!("Could not start background task. {err}"));
        }
    }

    pub(super) fn load_single_pdf(&mut self, path: PathBuf) {
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        if self.active_tool == Tool::View {
            if self.viewer.path() == Some(path.as_path()) {
                return;
            }
            if let Some(tab) = self.parked.iter().find(|t| t.path == path) {
                self.select_tab(tab.id);
                return;
            }
            self.park_current();
        }
        if !self.viewer.confirm_leave() {
            return;
        }
        self.viewer.clear();
        self.redact_source_mtime = Self::file_mtime(&path);
        self.redact_rects.clear();
        self.redact_drag_start = None;
        self.next_request_id += 1;
        let req_id = self.next_request_id;
        self.active_doc_request_id = req_id;

        let (tx, rx) = mpsc::channel();
        let p_clone = path.clone();
        self.note_used_dir(&path);
        self.record_recent_file(&path);
        self.single_pdf = Some(path.clone());
        self.single_info = None;
        self.organize_drag_idx = None;
        self.organize_last_anchor = None;
        self.organize_pages.clear();
        self.organize_selected.clear();
        self.organize_undo.clear();
        self.organize_redo.clear();
        self.preview_textures.clear();
        self.lazy_preview_cache.clear();
        self.lazy_preview_order.clear();
        self.lazy_preview_pending.clear();
        self.lazy_errors.clear();
        self.compress_est_cache = None;
        self.preview_total_pages = 0;
        self.preview_page_idx = 0;
        self.preview_error = None;
        self.compare_report = None;
        self.bookmarks.clear();
        self.status = StatusMessage::Idle;
        self.last_output_path = None;
        self.pending_inspect = Some(InspectTask {
            request_id: req_id,
            path: path.clone(),
            rx,
        });
        if let Err(err) = std::thread::Builder::new().spawn(move || {
            let res = pdf_engine::inspect_pdf(&p_clone).map_err(|e| e.to_string());
            let _ = tx.send(res);
        }) {
            self.pending_inspect = None;
            self.status = StatusMessage::Error(format!("Could not start background task. {err}"));
        }

        // Lazy page previews are rendered on demand via `request_lazy_page` for ALL pages (no 40-page cap).
        self.pending_preview = None;
    }

    pub(crate) fn clear_single_pdf(&mut self) {
        if !self.viewer.confirm_leave() {
            return;
        }
        self.redact_source_mtime = None;
        self.redact_rects.clear();
        self.redact_drag_start = None;
        self.next_request_id += 1;
        self.active_doc_request_id = self.next_request_id;
        self.pending_inspect = None;
        self.pending_preview = None;
        self.pending_overwrite = None;
        self.viewer.clear();
        self.single_pdf = None;
        self.single_info = None;
        self.organize_pages.clear();
        self.organize_undo.clear();
        self.organize_redo.clear();
        self.organize_selected.clear();
        self.organize_last_anchor = None;
        self.organize_drag_idx = None;
        self.preview_textures.clear();
        self.lazy_preview_cache.clear();
        self.lazy_preview_order.clear();
        self.lazy_preview_pending.clear();
        self.lazy_errors.clear();
        self.compress_est_cache = None;
        self.preview_total_pages = 0;
        self.preview_page_idx = 0;
        self.preview_error = None;
        self.compare_report = None;
        self.bookmarks.clear();
    }

    pub(super) fn apply_loaded_pdf_info(&mut self, path: PathBuf, info: PdfInfo) {
        // Home and the viewer share the active document's inspection result.
        self.file_meta_cache.insert(
            path.clone(),
            CachedFileMeta {
                exists: true,
                size_bytes: info.file_size_bytes,
                page_count: Some(info.page_count),
                modified: self.redact_source_mtime,
            },
        );
        let max_p = info.page_count.max(1) as u32;
        if self.active_tool == Tool::RemovePages {
            self.page_ranges.clear();
        } else {
            self.page_ranges = format!("1-{}", max_p);
        }
        self.organize_pages = (1..=info.page_count as u32)
            .map(|p| PageTransform {
                original_page: p,
                rotation_delta: 0,
            })
            .collect();
        self.meta_edit = info.metadata.clone();
        // Flatten bookmarks tree for the Bookmarks editing tool
        self.bookmarks = flatten_bookmarks(&info.bookmarks);
        self.sig_page = self.sig_page.clamp(1, max_p);
        self.new_bm_page = self.new_bm_page.clamp(1, max_p);
        self.compare_report = None;
        self.preview_total_pages = info.page_count;
        self.single_info = Some(info);
        self.single_pdf = Some(path);
    }

    pub(super) fn poll_background(&mut self, ctx: &egui::Context) {
        // Poll optional global quick-open hotkey (Alt+Space / Ctrl+Alt+P)
        let mut hotkey_fired = false;
        if let Some(rx) = &self.hotkey_rx {
            while rx.try_recv().is_ok() {
                hotkey_fired = true;
            }
        }
        if hotkey_fired {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            self.navigate_to(Tool::View);
            if self.single_pdf.is_none() {
                self.pick_single_pdf_async();
            }
        }

        // 0. Poll parallel batch updates
        let mut batch_disconnected = false;
        if let Some(rx) = &self.batch_rx {
            loop {
                match rx.try_recv() {
                    Ok((idx, status)) => {
                        if let Some(slot) = self.batch_statuses.get_mut(idx) {
                            *slot = status;
                        }
                        ctx.request_repaint();
                    }
                    Err(mpsc::TryRecvError::Empty) => {
                        if self.batch_running {
                            ctx.request_repaint();
                        }
                        break;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        batch_disconnected = true;
                        break;
                    }
                }
            }
        }
        if batch_disconnected {
            self.batch_rx = None;
            self.batch_running = false;
            self.batch_cancel = None;
            let was_cancelled = self.batch_cancelling;
            self.batch_cancelling = false;
            let mut interrupted = false;
            for status in &mut self.batch_statuses {
                if matches!(
                    status,
                    pdf_engine::BatchStatus::Pending | pdf_engine::BatchStatus::Running
                ) {
                    *status = pdf_engine::BatchStatus::Failed("Batch worker interrupted.".into());
                    interrupted = true;
                }
            }
            let ok_count = self
                .batch_statuses
                .iter()
                .filter(|s| matches!(s, pdf_engine::BatchStatus::Done(_)))
                .count();
            let err_count = self
                .batch_statuses
                .iter()
                .filter(|s| matches!(s, pdf_engine::BatchStatus::Failed(_)))
                .count();
            self.status = if interrupted {
                StatusMessage::Error(format!(
                    "Batch interrupted. {ok_count} completed, {err_count} failed or unfinished."
                ))
            } else if was_cancelled {
                StatusMessage::Info(format!(
                    "Batch cancelled: {} completed, {} skipped/failed.",
                    ok_count, err_count
                ))
            } else if err_count == 0 {
                StatusMessage::Success(format!("Batch complete: {} file(s) processed.", ok_count))
            } else {
                StatusMessage::Info(format!(
                    "Batch finished: {} succeeded, {} failed.",
                    ok_count, err_count
                ))
            };
        }

        // 0b. Poll async cached file metadata & page counts
        while let Ok((pb, meta)) = self.file_meta_rx.try_recv() {
            self.file_meta_pending.remove(&pb);
            if let Some(pc) = meta.page_count {
                self.merge_page_counts.insert(pb.clone(), pc);
            }
            self.file_meta_cache.insert(pb, meta);
            ctx.request_repaint();
        }
        if !self.file_meta_pending.is_empty() {
            ctx.request_repaint();
        }

        // 1. Poll async inspect_pdf
        let mut inspect_done = None;
        if let Some(insp) = &self.pending_inspect {
            match insp.rx.try_recv() {
                Ok(res) => inspect_done = Some((insp.request_id, insp.path.clone(), res)),
                Err(mpsc::TryRecvError::Disconnected) => {
                    inspect_done = Some((
                        insp.request_id,
                        insp.path.clone(),
                        Err("Inspection interrupted.".into()),
                    ));
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint();
                }
            }
        }
        if let Some((req_id, path, res)) = inspect_done {
            self.pending_inspect = None;
            if req_id == self.active_doc_request_id {
                match res {
                    Ok(info) => {
                        if info.is_encrypted && self.active_tool != Tool::Unlock {
                            self.password_prompt_path = Some(path.clone());
                            self.password_prompt_input.clear();
                            self.password_prompt_error = None;
                            self.single_info = Some(info);
                            self.single_pdf = Some(path);
                        } else {
                            self.apply_loaded_pdf_info(path, info);
                        }
                    }
                    Err(e) => {
                        let lower = e.to_ascii_lowercase();
                        if (lower.contains("encrypt") || lower.contains("password"))
                            && self.active_tool != Tool::Unlock
                        {
                            self.password_prompt_path = Some(path.clone());
                            self.password_prompt_input.clear();
                            self.password_prompt_error = None;
                            self.single_info = None;
                            self.single_pdf = Some(path);
                        } else if self.active_tool == Tool::Unlock
                            || self.active_tool == Tool::Repair
                        {
                            self.single_info = None;
                            self.single_pdf = Some(path);
                        } else {
                            self.status = StatusMessage::Error(e);
                        }
                    }
                }
            }
        }

        // 2. Poll async file dialog
        let mut dialog_done = None;
        if let Some(rx) = &self.pending_dialog {
            match rx.try_recv() {
                Ok(res) => dialog_done = Some(Some(res)),
                Err(mpsc::TryRecvError::Disconnected) => dialog_done = Some(None),
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint();
                }
            }
        }
        if let Some(maybe_res) = dialog_done {
            self.pending_dialog = None;
            if let Some(res) = maybe_res {
                self.handle_dialog_result(res);
            } else {
                self.status = StatusMessage::Error(
                    "File dialog stopped unexpectedly. Please try again.".into(),
                );
            }
        }

        // 2b. Poll DPI-aware lazy page preview textures (bounded LRU cache)
        while let Ok((key, maybe_rp)) = self.lazy_preview_rx.try_recv() {
            self.lazy_preview_pending.remove(&key);
            if key.0 == self.active_doc_request_id {
                if let Ok(rp) = maybe_rp {
                    let img =
                        egui::ColorImage::from_rgba_unmultiplied([rp.width, rp.height], &rp.rgba);
                    let tex = ctx.load_texture(
                        format!("lazy_preview_{}_{}_{}", key.0, key.1, key.2),
                        img,
                        egui::TextureOptions::LINEAR,
                    );
                    self.lazy_preview_cache.insert(key, tex);
                    self.lazy_preview_order.retain(|k| *k != key);
                    self.lazy_preview_order.push_back(key);
                    // Zoomed pages are much larger than thumbnails. Bound their combined
                    // texture memory separately so browsing a long PDF stays affordable.
                    let mut bytes: usize = self
                        .lazy_preview_cache
                        .values()
                        .map(|tex| tex.byte_size())
                        .sum();
                    while self.lazy_preview_order.len() > LAZY_CACHE_LIMIT
                        || (bytes > 192 * 1024 * 1024 && self.lazy_preview_order.len() > 1)
                    {
                        if let Some(old_key) = self.lazy_preview_order.pop_front() {
                            if let Some(tex) = self.lazy_preview_cache.remove(&old_key) {
                                bytes = bytes.saturating_sub(tex.byte_size());
                            }
                        }
                    }
                    ctx.request_repaint();
                } else if let Err(err) = maybe_rp {
                    self.lazy_errors.insert(key, err);
                }
            }
        }
        if !self.lazy_preview_pending.is_empty() {
            ctx.request_repaint();
        }

        // 4. Poll async PDF preview renderer
        let mut preview_done = None;
        if let Some(prev) = &self.pending_preview {
            match prev.rx.try_recv() {
                Ok(res) => preview_done = Some((prev.request_id, res)),
                Err(mpsc::TryRecvError::Disconnected) => {
                    preview_done = Some((prev.request_id, Err("Preview renderer stopped.".into())));
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint();
                }
            }
        }
        if let Some((req_id, res)) = preview_done {
            self.pending_preview = None;
            if req_id == self.active_doc_request_id {
                match res {
                    Ok(bundle) => {
                        self.preview_total_pages = bundle.total_pages;
                        self.preview_textures = bundle
                            .pages
                            .into_iter()
                            .enumerate()
                            .map(|(i, rp)| {
                                let img = egui::ColorImage::from_rgba_unmultiplied(
                                    [rp.width, rp.height],
                                    &rp.rgba,
                                );
                                ctx.load_texture(
                                    format!("pdf_preview_page_{}_{}", req_id, i),
                                    img,
                                    egui::TextureOptions::LINEAR,
                                )
                            })
                            .collect();
                        self.preview_page_idx = 0;
                        self.preview_error = None;
                    }
                    Err(err) => {
                        self.preview_total_pages = 0;
                        self.preview_error = Some(err);
                    }
                }
            }
        }

        // 4b. Poll async thumbnails for Merge PDF & Images to PDF
        while let Ok((key, maybe_rp)) = self.thumb_rx.try_recv() {
            self.thumb_pending.remove(&key);
            if let Some(rp) = maybe_rp {
                let img = egui::ColorImage::from_rgba_unmultiplied([rp.width, rp.height], &rp.rgba);
                let tex = ctx.load_texture(
                    format!("thumb_{}", key.0.display()),
                    img,
                    egui::TextureOptions::LINEAR,
                );
                self.thumb_cache.insert(key, tex);
            }
        }
        if !self.thumb_pending.is_empty() {
            ctx.request_repaint();
        }

        // 3. Poll async PDF processing
        let mut proc_done = None;
        if let Some(task) = &self.processing {
            match task.rx.try_recv() {
                Ok(outcome) => {
                    proc_done = Some((task.cancelling, task.output_path.clone(), Some(outcome)))
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    proc_done = Some((task.cancelling, task.output_path.clone(), None));
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint();
                }
            }
        }
        if let Some((was_cancelling, task_output_path, maybe_outcome)) = proc_done {
            self.processing = None;
            match maybe_outcome {
                Some(ProcessingOutcome::Message(Ok(msg))) => {
                    if let Some(ref out) = task_output_path {
                        self.thumb_cache
                            .retain(|(p, _), _| !Self::paths_match(p, out));
                        if out.is_file()
                            && self
                                .single_pdf
                                .as_ref()
                                .is_some_and(|sp| Self::paths_match(sp, out))
                        {
                            self.load_single_pdf(out.clone());
                        }
                        if self
                            .second_pdf
                            .as_ref()
                            .is_some_and(|sp| Self::paths_match(sp, out))
                        {
                            self.compare_report = None;
                        }
                    }
                    self.last_output_path = task_output_path;
                    self.status = StatusMessage::Success(msg);
                }
                Some(ProcessingOutcome::Message(Err(err))) => {
                    self.last_output_path = None;
                    if was_cancelling || err.contains("cancelled by user") {
                        self.status = StatusMessage::Info("Operation cancelled.".into());
                    } else {
                        self.status = StatusMessage::Error(err);
                    }
                }
                Some(ProcessingOutcome::Compare(Ok(rep))) => {
                    self.last_output_path = None;
                    self.compare_report = Some(rep);
                    self.status = StatusMessage::Success("Comparison complete.".into());
                }
                Some(ProcessingOutcome::Compare(Err(err))) => {
                    self.last_output_path = None;
                    if was_cancelling || err.contains("cancelled by user") {
                        self.status = StatusMessage::Info("Operation cancelled.".into());
                    } else {
                        self.status = StatusMessage::Error(err);
                    }
                }
                None => {
                    self.last_output_path = None;
                    if was_cancelling {
                        self.status = StatusMessage::Info("Operation cancelled.".into());
                    } else {
                        self.status = StatusMessage::Error("Processing interrupted.".into());
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod recovery_tests {
    use super::*;
    use pdf_engine::BatchStatus;

    #[test]
    fn interrupted_batch_never_reports_success() {
        let (tx, rx) = mpsc::channel();
        let mut app = RustPdfApp {
            batch_running: true,
            batch_rx: Some(rx),
            batch_cancel: Some(Arc::new(AtomicBool::new(false))),
            batch_statuses: vec![BatchStatus::Pending; 3],
            ..Default::default()
        };
        tx.send((0, BatchStatus::Done("saved".into()))).unwrap();
        tx.send((1, BatchStatus::Running)).unwrap();
        drop(tx);
        app.poll_background(&egui::Context::default());
        assert!(matches!(app.status, StatusMessage::Error(_)));
        assert!(!app.batch_running && app.batch_rx.is_none() && app.batch_cancel.is_none());
        assert!(matches!(app.batch_statuses[0], BatchStatus::Done(_)));
        assert!(app.batch_statuses[1..]
            .iter()
            .all(|s| matches!(s, BatchStatus::Failed(_))));
    }

    #[test]
    fn preview_worker_recovers_after_decoder_panic() {
        let (tx, rx) = mpsc::channel();
        RustPdfApp::spawn_preview(tx.clone(), 1, None, || panic!("simulated decoder failure"));
        let timeout = std::time::Duration::from_secs(5);
        assert_eq!(rx.recv_timeout(timeout).unwrap(), (1, None));
        RustPdfApp::spawn_preview(tx, 2, None, || Some(42));
        assert_eq!(rx.recv_timeout(timeout).unwrap(), (2, Some(42)));
    }
}
