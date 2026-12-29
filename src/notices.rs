mod setup;
use crate::config::app_data_dir;
use eframe::egui;
use semver::Version;
use std::{fs, sync::mpsc, time::Duration};

const REPO: &str = "https://github.com/badgujarkunal93-blip/rustpdf";
// Older caches may contain an Android-only release with a shared v-prefixed tag.
const UPDATE_CACHE: &str = "windows-notices-v2";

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

fn campaign(data: &str) -> Option<(Version, bool)> {
    let v = latest(data)?;
    let releases: Vec<serde_json::Value> = serde_json::from_str(data).ok()?;
    let active = releases.iter().any(|r| {
        r["draft"] == false
            && r["prerelease"] == false
            && windows_release(r).as_ref() == Some(&v)
            && r["body"]
                .as_str()
                .is_some_and(|s| s.contains("<!-- rustpdf-star:on -->"))
    });
    Some((v, active))
}

fn fetch() -> Option<(Version, bool)> {
    let mut response = ureq::get(
        "https://api.github.com/repos/badgujarkunal93-blip/rustpdf/releases?per_page=100",
    )
    .header("User-Agent", "RustPDF")
    .config()
    .timeout_global(Some(Duration::from_secs(12)))
    .build()
    .call()
    .ok()?;
    campaign(&response.body_mut().read_to_string().ok()?)
}

fn save(name: &str, value: &str) -> bool {
    let dir = app_data_dir();
    fs::create_dir_all(&dir)
        .and_then(|_| fs::write(dir.join(name), value))
        .is_ok()
}

pub struct Notices {
    star: bool,
    installed: bool,
    auto: bool,
    download: Option<mpsc::Receiver<Option<setup::Setup>>>,
    ready: Option<setup::Setup>,
    failed: bool,
    enabled: bool,
    started: bool,
    pending: Option<mpsc::Receiver<(Version, bool)>>,
    update: Option<Version>,
    error: bool,
}

impl Default for Notices {
    fn default() -> Self {
        let dir = app_data_dir();
        Self {
            star: false,
            installed: setup::installed(),
            auto: dir.join("auto-install").exists(),
            download: None,
            ready: None,
            failed: false,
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
            self.star = false;
            self.cancel();
            self.pending = None;
            self.update = None;
        }
        if self.installed && self.enabled {
            if ui
                .checkbox(
                    &mut self.auto,
                    "Automatically download and install updates on exit",
                )
                .changed()
            {
                let ok = if self.auto {
                    save("auto-install", "")
                } else {
                    fs::remove_file(app_data_dir().join("auto-install")).is_ok()
                };
                if !ok {
                    self.auto = !self.auto;
                    self.error = true;
                } else if !self.auto {
                    self.cancel();
                }
            }
            ui.label("Windows may ask for administrator approval.");
        }
        if self.error {
            ui.label("Could not save preference.");
        }
    }

    fn cancel(&mut self) {
        self.download = None;
        self.ready = None;
        self.failed = false;
    }
    pub fn on_exit(&mut self) {
        if let Some(setup) = self.ready.take() {
            if setup.launch().is_err() {
                let _ = rfd::MessageDialog::new()
                    .set_title("RustPDF update")
                    .set_description("Setup could not start. Try again from Home.")
                    .show();
            }
        }
    }
    fn offer(&mut self, (version, active): (Version, bool)) {
        let dir = app_data_dir();
        self.star = active
            && !dir.join("star-dismissed").exists()
            && !fs::metadata(dir.join("star-later"))
                .ok()
                .and_then(|m| m.modified().ok()?.elapsed().ok())
                .is_some_and(|age| age < Duration::from_secs(7 * 86400));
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
                .and_then(|s| {
                    let (v, active) = s.split_once(' ')?;
                    Some((Version::parse(v).ok()?, active.parse::<bool>().ok()?))
                })
                .filter(|(v, _)| v.pre.is_empty());
            if let Some(v) = cached {
                self.offer(v);
            } else {
                let (tx, rx) = mpsc::channel();
                self.pending = Some(rx);
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    if let Some(v) = fetch() {
                        save(UPDATE_CACHE, &format!("{} {}", v.0, v.1));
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
        if let Some(rx) = &self.download {
            match rx.try_recv() {
                Ok(result) => {
                    self.ready = result;
                    self.failed = self.ready.is_none();
                    self.download = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.failed = true;
                    self.download = None;
                }
                _ => {}
            }
        }
        if self.auto
            && self.installed
            && self.download.is_none()
            && self.ready.is_none()
            && !self.failed
        {
            if let Some(v) = self.update.clone() {
                self.start(ctx, v);
            }
        }
    }
    fn start(&mut self, ctx: &egui::Context, v: Version) {
        let (tx, rx) = mpsc::channel();
        self.download = Some(rx);
        self.failed = false;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(setup::Setup::download(v).ok());
            ctx.request_repaint();
        });
    }
    pub fn dashboard_notice(&mut self, ui: &mut egui::Ui) {
        if self.star && self.update.is_none() {
            self.star_banner(ui);
        }
        let Some(v) = self.update.clone() else { return };
        crate::ui_kit::card(ui, 10, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("RustPDF {v} is available"));
                if self.ready.is_some() {
                    ui.label("Verified. Setup will start when you exit RustPDF.");
                } else if self.download.is_some() {
                    ui.spinner();
                    ui.label("Downloading and verifying…");
                } else {
                    if self.failed {
                        ui.label("Could not download or verify setup.");
                    }
                    if self.installed && ui.button("Install on exit").clicked() {
                        self.start(ui.ctx(), v.clone());
                    }
                    ui.hyperlink_to("Release & downloads", format!("{REPO}/releases/tag/v{v}"));
                }
                if ui.button("Later").clicked() {
                    self.cancel();
                    self.update = None;
                }
                if ui.button("Skip version").clicked() {
                    self.error = !save("skip-version", &v.to_string());
                    if !self.error {
                        self.cancel();
                        self.update = None;
                    }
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
        let t = theme::tokens(ui.ctx());
        let gold = egui::Color32::from_rgb(255, 184, 44);
        let frame = egui::Frame::new()
            .fill(t.surface)
            .corner_radius(22)
            .inner_margin(24)
            .stroke(egui::Stroke::new(
                1_f32,
                ui_kit::lerp_color(t.surface, gold, 0.35),
            ));
        let modal = egui::Modal::new("support-rustpdf".into()).frame(frame);
        let response = modal.show(ui.ctx(), |ui| {
            ui.set_width(360.);
            ui.vertical_centered(|ui| {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(360., 112.), egui::Sense::hover());
                let p = ui.painter();
                let c = rect.center();
                for (radius, weight) in [(54., 0.06), (43., 0.12), (33., 0.21)] {
                    p.circle_filled(c, radius, ui_kit::lerp_color(t.surface, gold, weight));
                }
                icons::paint_star(p, egui::Rect::from_center_size(c, egui::Vec2::splat(48.)), true, gold);
                for side in [-1., 1.] {
                    for (x, y, r) in [(59., -22., 5.), (84., 9., 3.), (65., 31., 2.), (108., -16., 2.)] {
                        let pt = c + egui::vec2(x * side, y * side);
                        for axis in [egui::Vec2::X, egui::Vec2::Y] {
                            p.line_segment([pt - axis * r, pt + axis * r], egui::Stroke::new(1.8_f32, gold));
                        }
                    }
                }
                ui.add_space(10.);
                ui.label(egui::RichText::new("Enjoying RustPDF?").size(25.).strong().color(t.text_primary));
                ui.add_space(8.);
                let copy = "A star on GitHub helps more people discover this free, open-source PDF toolkit.";
                ui.label(egui::RichText::new(copy).size(15.).color(t.text_secondary));
                ui.add_space(20.);
                if ui_kit::primary_button_with_icon(ui, Some(UiIcon::ExternalLink), "Star RustPDF on GitHub", true, false).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(REPO));
                    self.dismiss_star(false);
                }
                ui.add_space(12.);
                ui.columns(2, |cols| {
                    if ui_kit::ghost_button_with_icon(&mut cols[0], Some(UiIcon::Check), "Already starred", false, true).clicked() {
                        self.dismiss_star(true);
                    }
                    if ui_kit::ghost_button_with_icon(&mut cols[1], Some(UiIcon::Clock), "Remind me later", false, true)
                        .on_hover_text("Remind me in a week")
                        .clicked()
                    {
                        self.dismiss_star(false);
                    }
                });
                if self.error {
                    ui.label("Could not save preference.");
                }
            });
        });
        if response.should_close() {
            self.dismiss_star(false);
        }
    }
    fn dismiss_star(&mut self, permanent: bool) {
        self.star = false;
        self.error = !save(
            if permanent {
                "star-dismissed"
            } else {
                "star-later"
            },
            "",
        );
    }
}

#[test]
fn star_reminder_persistence() {
    let mut notices = Notices::default();
    let offer = (Version::new(0, 0, 1), true);
    assert!(!notices.star);
    notices.offer(offer.clone());
    assert!(notices.star);
    notices.dismiss_star(false);
    notices.offer(offer.clone());
    assert!(!notices.star);
    fs::remove_file(app_data_dir().join("star-later")).unwrap();
    notices.dismiss_star(true);
    notices.offer(offer);
    assert!(!notices.star);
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

#[test]
fn only_latest_windows_release_controls_prompt() {
    let release = |v: &str, body: &str| {
        serde_json::json!({
            "tag_name":format!("v{v}"),"draft":false,"prerelease":false,"body":body,
            "assets":[{"name":format!("RustPDF-{v}-Setup-x64.exe"),"size":1,"state":"uploaded"}]
        })
    };
    let active = release("1.0.0", "<!-- rustpdf-star:on -->");
    assert!(
        campaign(&serde_json::json!([active]).to_string())
            .unwrap()
            .1
    );
    assert!(
        !campaign(&serde_json::json!([active, release("2.0.0", "")]).to_string())
            .unwrap()
            .1
    );
}
