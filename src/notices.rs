use crate::config::app_data_dir;
use eframe::egui;
use semver::Version;
use std::{fs, sync::mpsc, time::Duration};

const REPO: &str = "https://github.com/badgujarkunal93-blip/rustpdf";
// Older caches may contain an Android-only release with a shared v-prefixed tag.
const UPDATE_CACHE: &str = "latest-windows-version";

fn windows_release(release: &serde_json::Value) -> Option<Version> {
    let tag = release["tag_name"].as_str()?.strip_prefix('v')?;
    let version = Version::parse(tag).ok()?;
    if !version.pre.is_empty() {
        return None;
    }
    let setup = format!("RustPDF-{tag}-Setup-x64.exe");
    let standalone = format!("RustPDF-{tag}-Standalone-x64.exe");
    let ready = release["assets"].as_array()?.iter().any(|asset| {
        asset["state"] == "uploaded"
            && asset["size"].as_u64().is_some_and(|size| size > 0)
            && asset["name"].as_str().is_some_and(|name| {
                name == setup || name == standalone || name == "RustPDF-windows-x64-portable.zip"
            })
    });
    ready.then_some(version)
}

fn latest(data: &str) -> Option<Version> {
    let releases: Vec<serde_json::Value> = serde_json::from_str(data).ok()?;
    releases
        .iter()
        .filter(|r| r["draft"] == false && r["prerelease"] == false)
        .filter_map(windows_release)
        .max()
}

fn fetch() -> Option<Version> {
    let mut response = ureq::get(
        "https://api.github.com/repos/badgujarkunal93-blip/rustpdf/releases?per_page=100",
    )
    .header("User-Agent", "RustPDF")
    .config()
    .timeout_global(Some(Duration::from_secs(12)))
    .build()
    .call()
    .ok()?;
    latest(&response.body_mut().read_to_string().ok()?)
}

fn save(name: &str, value: &str) -> bool {
    let dir = app_data_dir();
    fs::create_dir_all(&dir)
        .and_then(|_| fs::write(dir.join(name), value))
        .is_ok()
}

pub struct Notices {
    star: bool,
    enabled: bool,
    started: bool,
    pending: Option<mpsc::Receiver<Version>>,
    update: Option<Version>,
    error: bool,
}

impl Default for Notices {
    fn default() -> Self {
        let dir = app_data_dir();
        Self {
            star: !dir.join("star-dismissed").exists(),
            enabled: !dir.join("updates-disabled").exists(),
            started: false,
            pending: None,
            update: None,
            error: false,
        }
    }
}

impl Notices {
    pub fn settings(&mut self, ui: &mut egui::Ui) {
        if ui
            .checkbox(
                &mut self.enabled,
                "Check GitHub for updates daily at startup",
            )
            .changed()
        {
            let ok = if self.enabled {
                fs::remove_file(app_data_dir().join("updates-disabled")).is_ok()
            } else {
                save("updates-disabled", "")
            };
            if !ok {
                self.enabled = !self.enabled;
                self.error = true;
            }
            self.started = false;
            self.pending = None;
            self.update = None;
        }
        if self.error {
            ui.label("Could not save preference.");
        }
    }

    fn offer(&mut self, version: Version) {
        if version > Version::parse(env!("CARGO_PKG_VERSION")).unwrap()
            && fs::read_to_string(app_data_dir().join("skip-version")).ok()
                != Some(version.to_string())
        {
            self.update = Some(version);
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        if self.enabled && !self.started && !cfg!(test) {
            self.started = true;
            let cache = app_data_dir().join(UPDATE_CACHE);
            let cached = fs::metadata(&cache)
                .ok()
                .filter(|m| m.len() <= 256)
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.elapsed().ok())
                .filter(|age| *age < Duration::from_secs(86400))
                .and_then(|_| fs::read_to_string(cache).ok())
                .and_then(|s| Version::parse(&s).ok())
                .filter(|v| v.pre.is_empty());
            if let Some(v) = cached {
                self.offer(v);
            } else {
                let (tx, rx) = mpsc::channel();
                self.pending = Some(rx);
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    if let Some(v) = fetch() {
                        save(UPDATE_CACHE, &v.to_string());
                        let _ = tx.send(v);
                        ctx.request_repaint();
                    }
                });
            }
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(v) => {
                    self.pending = None;
                    self.offer(v);
                }
                Err(mpsc::TryRecvError::Disconnected) => self.pending = None,
                _ => {}
            }
        }
    }

    pub fn dashboard_notice(&mut self, ui: &mut egui::Ui) {
        if !self.star && self.update.is_none() {
            return;
        }
        crate::ui_kit::card(ui, 10, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                if self.star {
                    self.star_banner(ui);
                } else if let Some(v) = self.update.clone() {
                    ui.strong(format!("RustPDF {v} is available"));
                    ui.horizontal(|ui| {
                        if ui
                            .hyperlink_to("Get update", format!("{REPO}/releases/tag/v{v}"))
                            .clicked()
                            || ui.button("Later").clicked()
                        {
                            self.update = None;
                        }
                        if ui.button("Skip version").clicked() {
                            self.error = !save("skip-version", &v.to_string());
                            if !self.error {
                                self.update = None;
                            }
                        }
                    });
                }
                if self.error {
                    ui.label("Could not save preference.");
                }
            });
        });
        ui.add_space(crate::theme::SP_16);
    }
    fn star_banner(&mut self, ui: &mut egui::Ui) {
        use crate::{
            icons::{self, UiIcon},
            theme, ui_kit,
        };
        use egui::{Align, Align2, Color32, Layout, Sense, Stroke, Vec2};

        let t = theme::tokens(ui.ctx());
        let gold = if t.dark {
            Color32::from_rgb(255, 195, 76)
        } else {
            Color32::from_rgb(205, 125, 7)
        };
        let wide = ui.available_width() >= 730.0;
        let (mark, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(mark, 11, ui_kit::lerp_color(t.surface, gold, 0.13));
        icons::paint_star(p, mark.shrink(7.5), true, gold);
        for (offset, radius) in [(Vec2::new(10.0, -10.0), 2.5), (Vec2::new(-10.0, 8.0), 1.6)] {
            let pos = mark.center() + offset;
            for axis in [Vec2::X, Vec2::Y] {
                p.line_segment(
                    [pos - axis * radius, pos + axis * radius],
                    Stroke::new(1.2_f32, gold),
                );
            }
        }
        let (copy, _) = ui.allocate_exact_size(Vec2::new(249.0, 36.0), Sense::hover());
        let p = ui.painter();
        let line = |dy| copy.left_center() + Vec2::new(2.0, dy);
        p.text(
            line(-9.0),
            Align2::LEFT_CENTER,
            "Enjoying RustPDF?",
            theme::font_card_title(),
            t.text_primary,
        );
        p.text(
            line(10.0),
            Align2::LEFT_CENTER,
            "A star helps others discover RustPDF.",
            theme::font_caption(),
            t.text_secondary,
        );
        let actions = |ui: &mut egui::Ui| {
            if ui_kit::primary_button_with_icon(
                ui,
                Some(UiIcon::ExternalLink),
                "Star on GitHub",
                true,
                false,
            )
            .on_hover_text(REPO)
            .clicked()
            {
                ui.ctx().open_url(egui::OpenUrl::new_tab(REPO));
            }
            if ui_kit::ghost_button_with_icon(
                ui,
                Some(UiIcon::Check),
                "Already starred",
                false,
                true,
            )
            .clicked()
            {
                self.dismiss_star(true);
            }
            if ui_kit::ghost_button_with_icon(
                ui,
                Some(UiIcon::Clock),
                "Remind me later",
                false,
                true,
            )
            .clicked()
            {
                self.dismiss_star(false);
            }
        };
        if !wide {
            ui.end_row();
        }
        ui.with_layout(Layout::right_to_left(Align::Center), actions);
    }

    fn dismiss_star(&mut self, permanent: bool) {
        self.star = permanent && !save("star-dismissed", "");
        self.error = self.star;
    }
}

#[test]
fn star_reminder_persistence() {
    let mut notices = Notices::default();
    assert!(notices.star);
    notices.dismiss_star(false);
    assert!(!notices.star);
    assert!(Notices::default().star);
    notices.dismiss_star(true);
    assert!(!Notices::default().star);
    fs::remove_file(app_data_dir().join("star-dismissed")).unwrap();
}

#[test]
fn selects_stable_desktop_release() {
    let data = r#"[{"tag_name":"android-v5.0.0","draft":false,"prerelease":false},
    {"tag_name":"v5.0.0","draft":false,"prerelease":false,
     "assets":[{"name":"RustPDF-5.0.0-universal.apk","state":"uploaded","size":100}]},
    {"tag_name":"v1.0.0","draft":false,"prerelease":true,
     "assets":[{"name":"RustPDF-windows-x64-portable.zip","state":"uploaded","size":100}]},
    {"tag_name":"v0.10.0","draft":false,"prerelease":false,
     "assets":[{"name":"RustPDF-0.10.0-Setup-x64.exe","state":"uploaded","size":100}]},
    {"tag_name":"v0.9.0","draft":false,"prerelease":false,
     "assets":[{"name":"RustPDF-0.9.0-Standalone-x64.exe","state":"uploaded","size":100}]}]"#;
    assert_eq!(latest(data), Some(Version::new(0, 10, 0)));
}

#[test]
fn windows_updates_require_a_completed_matching_package() {
    let mut releases = serde_json::json!([{
        "tag_name":"v1.2.3", "draft":false, "prerelease":false,
        "assets":[{"name":"RustPDF-windows-x64-portable.zip","size":1,"state":"uploaded"}]
    }]);
    for (name, size, state, valid) in [
        ("RustPDF-windows-x64-portable.zip", 1, "uploaded", true),
        ("RustPDF-1.2.3-Standalone-x64.exe", 1, "uploaded", true),
        ("RustPDF-1.2.2-Setup-x64.exe", 1, "uploaded", false),
        ("RustPDF-1.2.3-Setup-x64.exe", 0, "uploaded", false),
        ("RustPDF-1.2.3-Setup-x64.exe", 1, "starter", false),
    ] {
        releases[0]["assets"][0] = serde_json::json!({"name":name,"size":size,"state":state});
        assert_eq!(latest(&releases.to_string()).is_some(), valid, "{name}");
    }
    releases[0]["assets"] = serde_json::Value::Null;
    assert_eq!(latest(&releases.to_string()), None);
}
