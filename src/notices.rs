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

    pub fn show(&mut self, ctx: &egui::Context) {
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
        if !self.star && self.update.is_none() {
            return;
        }
        egui::Window::new("RustPDF notices")
            .title_bar(false)
            .resizable(false)
            .anchor(egui::Align2::RIGHT_BOTTOM, [-16., -16.])
            .auto_sized()
            .show(ctx, |ui| {
                if self.star {
                    ui.horizontal(|ui| {
                        let time = ui.input(|i| i.time) as f32;
                        let pulse = if time < 2.0 {
                            ui.ctx().request_repaint();
                            (time * std::f32::consts::TAU).sin().abs()
                        } else {
                            0.
                        };
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(29., 29.), egui::Sense::hover());
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "★",
                            egui::FontId::proportional(20. + 6. * pulse),
                            egui::Color32::from_rgb(238, 163, 25),
                        );
                        ui.strong("Enjoying RustPDF?");
                        ui.hyperlink_to("Star us on GitHub", REPO);
                    });
                    ui.horizontal(|ui| {
                        if ui.button("I already gave a star").clicked() {
                            self.dismiss_star(true);
                        }
                        if ui.button("Remind me later").clicked() {
                            self.dismiss_star(false);
                        }
                    });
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
