mod setup;
use crate::config::app_data_dir;
use eframe::egui;
use semver::Version;
use std::{fs, sync::mpsc, time::Duration};

const REPO: &str = "https://github.com/badgujarkunal93-blip/rustpdf";
const INTERVAL: Duration = Duration::from_secs(1800);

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

#[derive(Debug, Clone, PartialEq)]
struct Message {
    id: String,
    title: String,
    text: String,
}

fn message(body: &str) -> Option<Message> {
    let json = body.lines().find_map(|line| {
        line.trim()
            .strip_prefix("<!-- rustpdf-message:")?
            .strip_suffix(" -->")
    })?;
    let data: serde_json::Value = serde_json::from_str(json).ok()?;
    let field = |key: &str, limit: usize| {
        let value = data[key].as_str()?.trim();
        (!value.is_empty()
            && value.chars().count() <= limit
            && !value.chars().any(char::is_control))
        .then(|| value.to_owned())
    };
    let id = field("id", 64)?;
    if !id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return None;
    }
    Some(Message {
        id,
        title: field("title", 60)?,
        text: field("text", 280)?,
    })
}

#[derive(Clone)]
struct Campaign {
    version: Version,
    star: bool,
    paused: bool,
    message: Option<Message>,
}
fn campaign(data: &str) -> Option<Campaign> {
    let releases: Vec<serde_json::Value> = serde_json::from_str(data).ok()?;
    let (version, body) = releases
        .iter()
        .filter(|r| r["draft"] == false && r["prerelease"] == false)
        .filter_map(|r| Some((windows_release(r)?, r["body"].as_str().unwrap_or_default())))
        .max_by(|a, b| a.0.cmp(&b.0))?;
    Some(Campaign {
        version,
        star: body.contains("<!-- rustpdf-star:on -->"),
        paused: body.contains("<!-- rustpdf-updates:paused -->"),
        message: message(body),
    })
}
#[cfg(test)]
fn latest(data: &str) -> Option<Version> {
    campaign(data).map(|c| c.version)
}

fn fetch() -> Option<Campaign> {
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
    next_check: Option<std::time::Instant>,
    message: Option<Message>,
    later: Option<Version>,
    check_failed: bool,
    pending: Option<mpsc::Receiver<Campaign>>,
    update: Option<Version>,
    error: bool,
}

impl Default for Notices {
    fn default() -> Self {
        let dir = app_data_dir();
        Self {
            star: false,
            installed: setup::installed(),
            auto: !dir.join("auto-install-disabled").exists(),
            download: None,
            ready: None,
            failed: false,
            enabled: !dir.join("updates-disabled").exists(),
            next_check: None,
            message: None,
            later: None,
            check_failed: false,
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
                "Check GitHub for updates and notices every 30 minutes",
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
            self.next_check = None;
            self.message = None;
            self.check_failed = false;
            self.star = false;
            self.cancel();
            self.pending = None;
            self.update = None;
        }
        if self.enabled {
            if self.pending.is_some() {
                ui.label("Checking GitHub…");
            } else if ui.button("Check now").clicked() {
                self.next_check = None;
                self.later = None;
                ui.ctx().request_repaint();
            }
            if self.check_failed {
                ui.label("Could not reach GitHub. Will retry automatically.");
            }
        }
        if self.installed && self.enabled {
            if ui
                .checkbox(
                    &mut self.auto,
                    "Download updates in the background and install on exit",
                )
                .changed()
            {
                let ok = if self.auto {
                    fs::remove_file(app_data_dir().join("auto-install-disabled")).is_ok()
                } else {
                    save("auto-install-disabled", "")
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
    fn offer(&mut self, campaign: Campaign) {
        let Campaign {
            version,
            star: active,
            paused,
            message,
        } = campaign;
        self.message = message.filter(|m| {
            fs::read_to_string(app_data_dir().join("notice-read"))
                .ok()
                .as_ref()
                != Some(&m.id)
        });
        let dir = app_data_dir();
        self.star = active
            && !dir.join("star-dismissed").exists()
            && !fs::metadata(dir.join("star-later"))
                .ok()
                .and_then(|m| m.modified().ok()?.elapsed().ok())
                .is_some_and(|age| age < Duration::from_secs(7 * 86400));
        if !paused
            && self.later.as_ref() != Some(&version)
            && version > Version::parse(env!("CARGO_PKG_VERSION")).unwrap()
            && fs::read_to_string(app_data_dir().join("skip-version")).ok()
                != Some(version.to_string())
        {
            if self.update.as_ref() != Some(&version) {
                self.cancel();
            }
            self.update = Some(version);
        } else {
            self.cancel();
            self.update = None;
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        if self.enabled && !cfg!(test) {
            let now = std::time::Instant::now();
            if self.pending.is_none() && self.next_check.is_none_or(|t| now >= t) {
                let (tx, rx) = mpsc::channel();
                self.pending = Some(rx);
                self.next_check = Some(now + INTERVAL);
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    if let Some(c) = fetch() {
                        let _ = tx.send(c);
                    }
                    drop(tx);
                    ctx.request_repaint();
                });
            }
            if let Some(next) = self.next_check {
                ctx.request_repaint_after(next.saturating_duration_since(now));
            }
            if let Some(rx) = &self.pending {
                match rx.try_recv() {
                    Ok(c) => {
                        self.pending = None;
                        self.check_failed = false;
                        self.offer(c);
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.pending = None;
                        self.check_failed = true;
                    }
                    _ => {}
                }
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
        if let Some(msg) = self.message.clone() {
            let t = crate::theme::tokens(ui.ctx());
            let frame = egui::Frame::new()
                .fill(t.surface)
                .inner_margin(26)
                .corner_radius(20);
            let response =
                egui::Modal::new("rustpdf-news".into())
                    .frame(frame)
                    .show(ui.ctx(), |ui| {
                        ui.set_width(360.);
                        ui.label(
                            egui::RichText::new("RUSTPDF  /  NEWS")
                                .strong()
                                .color(t.text_secondary),
                        );
                        ui.add_space(12.);
                        ui.label(
                            egui::RichText::new(&msg.title)
                                .size(24.)
                                .strong()
                                .color(t.text_primary),
                        );
                        ui.add_space(10.);
                        ui.label(
                            egui::RichText::new(&msg.text)
                                .size(15.)
                                .color(t.text_secondary),
                        );
                        ui.add_space(20.);
                        ui.horizontal(|ui| {
                            if crate::ui_kit::primary_button_with_icon(
                                ui, None, "Got it", true, false,
                            )
                            .clicked()
                            {
                                self.error = !save("notice-read", &msg.id);
                                self.message = None;
                            }
                            ui.hyperlink_to("View releases", format!("{REPO}/releases"));
                        });
                    });
            if response.should_close() {
                self.error = !save("notice-read", &msg.id);
                self.message = None;
            }
            self.star = false;
        } else if self.star && self.update.is_none() {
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
                    self.later = Some(v.clone());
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
    let offer = Campaign {
        version: Version::new(0, 0, 1),
        star: true,
        message: None,
        paused: false,
    };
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
            .star
    );
    assert!(
        !campaign(&serde_json::json!([active, release("2.0.0", "")]).to_string())
            .unwrap()
            .star
    );
}

#[test]
fn remote_notice_is_plain_text_and_dismissible() {
    let body = r#"<!-- rustpdf-message:{"id":"demo-1","title":"New tools","text":"Try the new PDF tools."} -->"#;
    assert!(message(&body.replace("demo-1", "../invalid")).is_none());
    assert!(message(&body.replace("New tools", &"x".repeat(61))).is_none());
    let msg = message(body).unwrap();
    let mut app = Notices::default();
    let mut c = Campaign {
        version: Version::new(9, 0, 0),
        star: false,
        message: Some(msg.clone()),
        paused: false,
    };
    app.offer(c.clone());
    assert_eq!(app.message, Some(msg.clone()));
    assert!(app.update.is_some());
    assert!(save("notice-read", &msg.id));
    c.paused = true;
    app.offer(c.clone());
    assert!(app.message.is_none() && app.update.is_none());
    c.message.as_mut().unwrap().id = "demo-2".into();
    app.offer(c);
    assert!(app.message.is_some());
    fs::remove_file(app_data_dir().join("notice-read")).unwrap();
}
