use super::*;

impl RustPdfApp {
    pub(super) fn ui_settings(&mut self, ui: &mut egui::Ui) {
        let t = theme::tokens(ui.ctx());
        ui_kit::section_header(
            ui,
            LibraryIcon::Settings,
            "Settings",
            "Preferences stored locally on your device — 100% offline.",
        );
        ui.add_space(SP_16);
        let w = ui.available_width().min(760.0);
        let mut dirty = false;

        ui_kit::card(ui, SP_24 as i8, |ui| {
            ui.set_width((w - SP_32 - SP_16 - 2.0).max(260.0));

            // Appearance (Light / Dark / System)
            ui_kit::settings_row(
                ui,
                "Appearance",
                "Choose Light, Dark, or follow your Windows system theme.",
                |ui| {
                    let mut mode_idx = match self.config.theme_mode {
                        crate::config::ThemeMode::Light => 0,
                        crate::config::ThemeMode::Dark => 1,
                        crate::config::ThemeMode::System => 2,
                    };
                    if ui_kit::segmented_control(
                        ui,
                        "settings_theme_seg",
                        &["Light", "Dark", "System"],
                        &mut mode_idx,
                    ) {
                        self.config.theme_mode = match mode_idx {
                            1 => crate::config::ThemeMode::Dark,
                            2 => crate::config::ThemeMode::System,
                            _ => crate::config::ThemeMode::Light,
                        };
                        let sys_dark = ui
                            .ctx()
                            .system_theme()
                            .map(|th| th == egui::Theme::Dark)
                            .unwrap_or(false);
                        theme::apply_studio_theme(
                            ui.ctx(),
                            self.config.theme_mode.resolve_dark(sys_dark),
                        );
                        dirty = true;
                    }
                },
            );

            // Preview quality (directly controls lazy render width)
            ui_kit::settings_row(
                ui,
                "Preview Quality",
                "Higher quality renders crisper PDF pages using slightly more memory.",
                |ui| {
                    let mut q_idx = match self.config.preview_quality {
                        crate::config::PreviewQuality::Low => 0,
                        crate::config::PreviewQuality::Balanced => 1,
                        crate::config::PreviewQuality::High => 2,
                    };
                    if ui_kit::segmented_control(
                        ui,
                        "settings_qual_seg",
                        &["Low", "Balanced", "High"],
                        &mut q_idx,
                    ) {
                        self.config.preview_quality = match q_idx {
                            0 => crate::config::PreviewQuality::Low,
                            2 => crate::config::PreviewQuality::High,
                            _ => crate::config::PreviewQuality::Balanced,
                        };
                        self.lazy_preview_cache.clear();
                        self.lazy_preview_order.clear();
                        dirty = true;
                    }
                },
            );

            // Default PDF Viewer (per-user Windows file association with --view)
            let assoc_desc = if let Some(msg) = &self.pdf_assoc_message {
                msg.clone()
            } else if self.pdf_assoc_registered {
                "Registered for 'Open with RustPDF' (opens directly in View PDF).".to_string()
            } else {
                "Register RustPDF in Windows Default Apps to open PDFs in View PDF mode."
                    .to_string()
            };
            ui_kit::settings_row(ui, "Default PDF Viewer", &assoc_desc, |ui| {
                if self.pdf_assoc_registered
                    && ui_kit::ghost_button(ui, "Unregister", false, true).clicked()
                {
                    match crate::windows_integration::unregister_pdf_viewer() {
                        Ok(()) => {
                            self.pdf_assoc_registered = false;
                            self.pdf_assoc_message =
                                Some("Removed RustPDF PDF viewer registration.".to_string());
                        }
                        Err(e) => {
                            self.pdf_assoc_message = Some(format!("Unregister failed: {e}"));
                        }
                    }
                }
                if ui_kit::secondary_button(ui, "Set Default", true).clicked() {
                    if let Ok(exe) = std::env::current_exe() {
                        match crate::windows_integration::register_as_pdf_viewer(&exe) {
                            Ok(()) => {
                                self.pdf_assoc_registered = true;
                                let _ = crate::windows_integration::open_windows_default_apps();
                                self.pdf_assoc_message = Some(
                                    "Registered! Choose RustPDF under .pdf in Windows Default Apps."
                                        .to_string(),
                                );
                            }
                            Err(e) => {
                                self.pdf_assoc_message = Some(format!("Registration failed: {e}"));
                            }
                        }
                    }
                }
            });

            // Quick-Open PDF Viewer global hotkey
            let hk_desc = self.hotkey_status.clone().unwrap_or_else(|| {
                "In-app Alt+Space always opens View PDF. Enable a system-wide hotkey while running."
                    .to_string()
            });
            ui_kit::settings_row(ui, "Quick-Open Hotkey", &hk_desc, |ui| {
                let mut hk_idx = match self.config.quick_open_hotkey {
                    crate::config::QuickOpenHotkey::Off => 0,
                    crate::config::QuickOpenHotkey::AltSpace => 1,
                    crate::config::QuickOpenHotkey::CtrlAltP => 2,
                };
                if ui_kit::segmented_control(
                    ui,
                    "settings_hotkey_seg",
                    &["Off", "Alt+Space", "Ctrl+Alt+P"],
                    &mut hk_idx,
                ) {
                    let chosen = match hk_idx {
                        1 => crate::config::QuickOpenHotkey::AltSpace,
                        2 => crate::config::QuickOpenHotkey::CtrlAltP,
                        _ => crate::config::QuickOpenHotkey::Off,
                    };
                    self.config.quick_open_hotkey = chosen;
                    self.apply_global_hotkey(ui.ctx(), chosen);
                    dirty = true;
                }
            });

            // Ask before overwrite
            ui_kit::settings_row(
                ui,
                "Ask before overwriting",
                "Show a confirmation dialog when saving over an existing PDF.",
                |ui| {
                    if ui_kit::toggle_switch(
                        ui,
                        "Ask before overwriting",
                        &mut self.config.ask_before_overwrite,
                        true,
                    )
                    .clicked()
                    {
                        dirty = true;
                    }
                },
            );

            // Local error log
            ui_kit::settings_row(
                ui,
                "Write local error log",
                "Append errors to rustpdf.log in your local app data folder.",
                |ui| {
                    if ui_kit::toggle_switch(
                        ui,
                        "Write local error log",
                        &mut self.config.enable_local_log,
                        true,
                    )
                    .clicked()
                    {
                        dirty = true;
                    }
                },
            );

            // Default output folder with working Browse… button
            let dir_txt = self
                .config
                .default_output_dir
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "Remember last used folder".to_string());
            ui_kit::settings_row(ui, "Default output folder", &dir_txt, |ui| {
                if self.config.default_output_dir.is_some()
                    && ui_kit::ghost_button(ui, "Clear", false, true).clicked()
                {
                    self.config.default_output_dir = None;
                    dirty = true;
                }
                if ui_kit::secondary_button_with_icon(
                    ui,
                    Some(UiIcon::Folder),
                    "Browse…",
                    true,
                    false,
                )
                .clicked()
                {
                    self.pick_folder_dialog(DialogTarget::DefaultOutputDir);
                }
            });

            // History & Config
            ui_kit::settings_row(
                ui,
                "History & Data",
                "Clear recent files and tools, or inspect local config folder.",
                |ui| {
                    if ui_kit::secondary_button(ui, "Open Folder", true).clicked() {
                        let dir = crate::config::app_data_dir();
                        let _ = std::fs::create_dir_all(&dir);
                        #[cfg(windows)]
                        let _ = std::process::Command::new("explorer.exe").arg(dir).spawn();
                    }
                    if ui_kit::ghost_button(ui, "Clear History", false, true).clicked() {
                        self.config.recent_files.clear();
                        self.config.recent_tools.clear();
                        self.recent_tools.clear();
                        dirty = true;
                    }
                },
            );

            ui.add_space(SP_8);
            ui.label(theme::type_section_title("Privacy & About", t));
            ui.add_space(SP_4);
            ui.label(theme::type_body(
                format!(
                    "RustPDF v{} — {} offline PDF tools",
                    env!("CARGO_PKG_VERSION"),
                    ALL_TOOLS.len()
                ),
                t,
            ));
            ui.label(theme::type_caption(
                "All PDF processing stays on your device. No usage telemetry.",
                t,
            ));
            #[cfg(windows)]
            self.notices.settings(ui);
            ui.add_space(SP_4);
            ui.label(theme::type_muted(
                format!("Config file: {}", crate::config::config_path().display()),
                t,
            ));
        });

        if dirty {
            self.save_settings();
        }
    }
}
