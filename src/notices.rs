#[cfg(windows)]
mod setup;
use crate::config::app_data_dir;
use eframe::egui;
use semver::Version;
use std::{fs, sync::mpsc, time::Duration};

const REPO: &str = "https://github.com/badgujarkunal93-blip/rustpdf";
const INTERVAL: Duration = Duration::from_secs(1800);

const FEED: &str = "https://raw.githubusercontent.com/badgujarkunal93-blip/rustpdf/notifications/announcement.json";
const RELEASES: &str =
    "https://api.github.com/repos/badgujarkunal93-blip/rustpdf/releases?per_page=100";

fn windows_release(release: &serde_json::Value) -> Option<Version> {
    let tag = release["tag_name"].as_str()?.strip_prefix('v')?;
    let version = Version::parse(tag).ok()?;
    if !version.pre.is_empty() || !version.build.is_empty() {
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

#[derive(Clone, Debug, PartialEq)]
struct Release {
    version: Version,
    tag: String,
    paused: bool,
}

fn release_for(release: &serde_json::Value, platform: &str) -> Option<Release> {
    if release["draft"] != false || release["prerelease"] != false {
        return None;
    }
    let tag = release["tag_name"].as_str()?;
    let version = if platform == "windows" {
        windows_release(release)?
    } else {
        let filename = match platform {
            "linux" => "RustPDF-linux-x64.tar.gz",
            "macos" => "RustPDF-macOS-universal.dmg",
            _ => return None,
        };
        let version = tag
            .strip_prefix("desktop-v")
            .or_else(|| tag.strip_prefix(&format!("{platform}-v")))
            .or_else(|| tag.strip_prefix('v'))?;
        let version = Version::parse(version).ok()?;
        if !version.pre.is_empty()
            || !version.build.is_empty()
            || !release["assets"].as_array()?.iter().any(|a| {
                a["name"] == filename
                    && a["state"] == "uploaded"
                    && a["size"].as_u64().is_some_and(|n| n > 0)
            })
        {
            return None;
        }
        version
    };
    Some(Release {
        tag: tag.to_owned(),
        version,
        paused: release["body"]
            .as_str()
            .is_some_and(|s| s.contains("<!-- rustpdf-updates:paused -->")),
    })
}

fn latest_for(data: &str, platform: &str) -> Result<Option<Release>, serde_json::Error> {
    let releases: Vec<serde_json::Value> = serde_json::from_str(data)?;
    Ok(releases
        .iter()
        .filter_map(|r| release_for(r, platform))
        .max_by(|a, b| a.version.cmp(&b.version)))
}

#[derive(Debug, Clone, PartialEq)]
struct Message {
    id: String,
    title: String,
    text: String,
    star: bool,
    link: Option<url::Url>,
}

fn announcement(body: &str, platform: &str) -> anyhow::Result<Option<Message>> {
    use anyhow::{ensure, Context};
    let feed: serde_json::Value = serde_json::from_str(body)?;
    ensure!(feed["schema"] == 1, "Unknown announcement schema");
    let data = feed.get("message").context("Missing message")?;
    if data.is_null() {
        return Ok(None);
    }
    let platforms = data["platforms"].as_array().context("Missing audience")?;
    if !platforms.iter().any(|p| p == platform) {
        return Ok(None);
    }
    let field = |key: &str, limit: usize| -> anyhow::Result<String> {
        let value = data[key].as_str().context("Missing field")?.trim();
        ensure!(
            !value.is_empty()
                && value.chars().count() <= limit
                && !value.chars().any(char::is_control),
            "Invalid announcement field"
        );
        Ok(value.to_owned())
    };
    let id = field("id", 64)?;
    ensure!(
        id.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
        "Invalid message ID"
    );
    let kind = data["kind"].as_str().context("Missing kind")?;
    ensure!(
        matches!(kind, "star" | "app" | "custom"),
        "Unknown announcement kind"
    );
    // Only open links on a deliberate click. Star requests always point to our own repo.
    let link = match data["url"].as_str().unwrap_or_default() {
        "" => None,
        _ if kind == "star" => None,
        raw => {
            ensure!(
                raw.len() <= 2048
                    && raw.starts_with("https://")
                    && !raw.chars().any(char::is_whitespace),
                "Invalid link"
            );
            let url = url::Url::parse(raw)?;
            ensure!(
                url.has_host() && url.username().is_empty() && url.password().is_none(),
                "Invalid destination"
            );
            Some(url)
        }
    };
    Ok(Some(Message {
        id,
        title: field("title", 60)?,
        text: field("text", 280)?,
        star: kind == "star",
        link,
    }))
}

fn fetch(url: &str, limit: u64) -> anyhow::Result<String> {
    let mut response = ureq::get(url)
        .header("User-Agent", "RustPDF")
        .config()
        .timeout_global(Some(Duration::from_secs(12)))
        .build()
        .call()?;
    Ok(response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_string()?)
}

struct Check {
    release: anyhow::Result<Option<Release>>,
    message: anyhow::Result<Option<Message>>,
}

fn check(announcements: bool) -> Check {
    let platform = std::env::consts::OS;
    let release = fetch(RELEASES, 8 * 1024 * 1024).and_then(|s| Ok(latest_for(&s, platform)?));
    let message = if announcements {
        fetch(FEED, 16 * 1024).and_then(|s| announcement(&s, platform))
    } else {
        Ok(None)
    };
    Check { release, message }
}

fn save(name: &str, value: &str) -> bool {
    let dir = app_data_dir();
    fs::create_dir_all(&dir)
        .and_then(|_| fs::write(dir.join(name), value))
        .is_ok()
}

pub struct Notices {
    announcements: bool,
    #[cfg(windows)]
    installed: bool,
    #[cfg(windows)]
    auto: bool,
    #[cfg(windows)]
    download: Option<mpsc::Receiver<Option<setup::Setup>>>,
    #[cfg(windows)]
    ready: Option<setup::Setup>,
    #[cfg(windows)]
    failed: bool,
    enabled: bool,
    next_check: Option<std::time::Instant>,
    message: Option<Message>,
    later: Option<Version>,
    check_failed: bool,
    pending: Option<mpsc::Receiver<Check>>,
    update: Option<Release>,
    error: bool,
}

impl Default for Notices {
    fn default() -> Self {
        let dir = app_data_dir();
        Self {
            announcements: !dir.join("announcements-disabled").exists(),
            #[cfg(windows)]
            installed: setup::installed(),
            #[cfg(windows)]
            auto: !dir.join("auto-install-disabled").exists(),
            #[cfg(windows)]
            download: None,
            #[cfg(windows)]
            ready: None,
            #[cfg(windows)]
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
                ui.label("Some checks failed. RustPDF will retry automatically.");
            }
        }
        if self.enabled
            && ui
                .checkbox(
                    &mut self.announcements,
                    "Show announcements and app recommendations",
                )
                .changed()
        {
            let ok = if self.announcements {
                fs::remove_file(app_data_dir().join("announcements-disabled")).is_ok()
            } else {
                save("announcements-disabled", "")
            };
            if !ok {
                self.announcements = !self.announcements;
                self.error = true;
            }
            self.pending = None;
            self.next_check = None;
            self.message = None;
            ui.ctx().request_repaint();
        }
        #[cfg(windows)]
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
        #[cfg(windows)]
        {
            self.download = None;
            self.ready = None;
            self.failed = false;
        }
    }
    #[cfg(windows)]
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
    fn offer(&mut self, check: Check) {
        self.check_failed = check.release.is_err() || check.message.is_err();
        let dir = app_data_dir();
        if let Ok(message) = check.message {
            self.message = message.filter(|m| {
                self.announcements
                    && fs::read_to_string(dir.join("notice-read")).ok().as_ref() != Some(&m.id)
                    && (!m.star
                        || (!dir.join("star-dismissed").exists()
                            && !fs::metadata(dir.join("star-later"))
                                .ok()
                                .and_then(|m| m.modified().ok()?.elapsed().ok())
                                .is_some_and(|age| age < Duration::from_secs(7 * 86400))))
            });
        }
        if let Ok(release) = check.release {
            let update = release.filter(|r| {
                !r.paused
                    && self.later.as_ref() != Some(&r.version)
                    && r.version > Version::parse(env!("CARGO_PKG_VERSION")).unwrap()
                    && fs::read_to_string(dir.join("skip-version")).ok()
                        != Some(r.version.to_string())
            });
            if self.update != update {
                self.cancel();
                self.update = update;
            }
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
                let announcements = self.announcements;
                std::thread::spawn(move || {
                    let _ = tx.send(check(announcements));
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
        #[cfg(windows)]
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
        #[cfg(windows)]
        if self.auto
            && self.installed
            && self.download.is_none()
            && self.ready.is_none()
            && !self.failed
        {
            if let Some(v) = self.update.clone() {
                self.start(ctx, v.version);
            }
        }
    }
    #[cfg(windows)]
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
        if let Some(msg) = self.message.clone().filter(|m| !m.star) {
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
                            if let Some(link) = &msg.link {
                                let host = link.host_str().unwrap_or_default();
                                if ui
                                    .hyperlink_to(format!("Visit {host}"), link.as_str())
                                    .clicked()
                                {
                                    self.error = !save("notice-read", &msg.id);
                                    self.message = None;
                                }
                            }
                        });
                    });
            if response.should_close() {
                self.error = !save("notice-read", &msg.id);
                self.message = None;
            }
        } else if self.update.is_none() {
            if let Some(star) = self.message.clone() {
                self.star_banner(ui, &star);
            }
        }
        let Some(release) = self.update.clone() else {
            return;
        };
        let v = release.version;
        crate::ui_kit::card(ui, 10, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("RustPDF {v} is available"));
                #[cfg(windows)]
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
                }
                ui.hyperlink_to(
                    "Release & downloads",
                    format!("{REPO}/releases/tag/{}", release.tag),
                );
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
    fn star_banner(&mut self, ui: &mut egui::Ui, star: &Message) {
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
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(360., 112.), egui::Sense::hover());
                let p = ui.painter();
                let c = rect.center();
                for (radius, weight) in [(54., 0.06), (43., 0.12), (33., 0.21)] {
                    p.circle_filled(c, radius, ui_kit::lerp_color(t.surface, gold, weight));
                }
                icons::paint_star(
                    p,
                    egui::Rect::from_center_size(c, egui::Vec2::splat(48.)),
                    true,
                    gold,
                );
                for side in [-1., 1.] {
                    for (x, y, r) in [
                        (59., -22., 5.),
                        (84., 9., 3.),
                        (65., 31., 2.),
                        (108., -16., 2.),
                    ] {
                        let pt = c + egui::vec2(x * side, y * side);
                        for axis in [egui::Vec2::X, egui::Vec2::Y] {
                            p.line_segment(
                                [pt - axis * r, pt + axis * r],
                                egui::Stroke::new(1.8_f32, gold),
                            );
                        }
                    }
                }
                ui.add_space(10.);
                ui.label(
                    egui::RichText::new(&star.title)
                        .size(25.)
                        .strong()
                        .color(t.text_primary),
                );
                ui.add_space(8.);
                let copy = &star.text;
                ui.label(egui::RichText::new(copy).size(15.).color(t.text_secondary));
                ui.add_space(20.);
                if ui_kit::primary_button_with_icon(
                    ui,
                    Some(UiIcon::ExternalLink),
                    "Star RustPDF on GitHub",
                    true,
                    false,
                )
                .clicked()
                {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(REPO));
                    self.dismiss_star(false);
                }
                ui.add_space(12.);
                ui.columns(2, |cols| {
                    if ui_kit::ghost_button_with_icon(
                        &mut cols[0],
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
                        &mut cols[1],
                        Some(UiIcon::Clock),
                        "Remind me later",
                        false,
                        true,
                    )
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
        self.message = None;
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

#[cfg(test)]
mod tests;
