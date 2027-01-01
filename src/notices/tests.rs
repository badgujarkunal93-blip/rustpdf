use super::*;
use serde_json::json;

fn latest(data: &str) -> Option<Version> {
    latest_for(data, "windows").unwrap().map(|r| r.version)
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
fn platform_releases_require_a_matching_uploaded_package() {
    let release = |tag: &str, asset: &str| {
        json!({
            "tag_name":tag, "draft":false, "prerelease":false,
            "assets":[{"name":asset,"state":"uploaded","size":123}]
        })
    };
    let linux = "RustPDF-linux-x64.tar.gz";
    let mac = "RustPDF-macOS-universal.dmg";
    let mut shared = release("desktop-v1.2.0", linux);
    shared["assets"]
        .as_array_mut()
        .unwrap()
        .push(release("v1.2.0", mac)["assets"][0].clone());
    let releases = json!([
        shared,
        release("macos-v1.3.0", mac),
        release("linux-v1.1.0", linux),
        release("v2.0.0", "RustPDF-2.0.0-Setup-x64.exe"),
        release("android-v9.0.0", linux),
        release("v1.9.0-beta", mac),
        release("linux-v99.0.0", mac)
    ])
    .to_string();
    for (platform, tag) in [
        ("windows", "v2.0.0"),
        ("linux", "desktop-v1.2.0"),
        ("macos", "macos-v1.3.0"),
    ] {
        assert_eq!(latest_for(&releases, platform).unwrap().unwrap().tag, tag);
    }
    let mut damaged = release("v2.0.0", linux);
    damaged["assets"][0]["size"] = json!(0);
    assert!(release_for(&damaged, "linux").is_none());
}

fn feed() -> serde_json::Value {
    json!({"schema":1,"message":{
        "id":"star-1","kind":"app","title":"New tools","text":"Try the new PDF tools.",
        "url":"https://example.org/try","platforms":["windows","macos"]
    }})
}

#[test]
fn announcements_require_valid_text_audience_and_safe_destination() {
    let data = feed();
    let parse = |data: &serde_json::Value| announcement(&data.to_string(), "windows");
    let msg = parse(&data).unwrap().unwrap();
    assert_eq!(msg.link.unwrap().host_str(), Some("example.org"));
    assert!(announcement(&data.to_string(), "linux").unwrap().is_none());
    assert!(parse(&json!({"schema":1,"message":null}))
        .unwrap()
        .is_none());
    assert!(parse(&json!({"schema":2,"message":null})).is_err());
    for (field, value) in [
        ("id", "../invalid"),
        ("title", &"x".repeat(61)),
        ("text", "message\ncontent"),
        ("url", "http://example.org"),
        ("url", "file:///etc/hosts"),
        ("url", "https://name@example.org"),
        ("kind", "run"),
    ] {
        let mut bad = data.clone();
        bad["message"][field] = json!(value);
        assert!(parse(&bad).is_err(), "{field}: {value}");
    }
    let mut star = data;
    star["message"]["kind"] = json!("star");
    let star = parse(&star).unwrap().unwrap();
    assert!(star.star && star.link.is_none());
}

#[test]
fn independently_handles_failures_pause_dismissal_and_withdrawal() {
    let mut msg = announcement(&feed().to_string(), "windows")
        .unwrap()
        .unwrap();
    msg.id = "demo-2".into();
    let release = Release {
        version: Version::new(9, 0, 0),
        tag: "v9.0.0".into(),
        paused: false,
    };
    let mut app = Notices::default();
    app.offer(Check {
        release: Err(anyhow::anyhow!("offline")),
        message: Ok(Some(msg.clone())),
    });
    assert_eq!(app.message, Some(msg.clone()));
    app.offer(Check {
        release: Ok(Some(release.clone())),
        message: Err(anyhow::anyhow!("offline")),
    });
    assert_eq!(app.update, Some(release.clone()));
    app.offer(Check {
        release: Ok(None),
        message: Ok(None),
    });
    assert!(app.update.is_none() && app.message.is_none());
    assert!(save("notice-read", &msg.id));
    app.offer(Check {
        release: Ok(Some(Release {
            paused: true,
            ..release
        })),
        message: Ok(Some(msg.clone())),
    });
    assert!(app.update.is_none() && app.message.is_none());
    fs::remove_file(app_data_dir().join("notice-read")).unwrap();
    app.announcements = false;
    app.offer(Check {
        release: Ok(None),
        message: Ok(Some(msg)),
    });
    assert!(app.message.is_none());
}

#[test]
fn star_reminder_persistence() {
    let mut notices = Notices::default();
    let mut data = feed();
    data["message"]["kind"] = json!("star");
    let check = || Check {
        release: Ok(None),
        message: announcement(&data.to_string(), "macos"),
    };
    notices.offer(check());
    assert!(notices.message.is_some());
    notices.dismiss_star(false);
    notices.offer(check());
    assert!(notices.message.is_none());
    fs::remove_file(app_data_dir().join("star-later")).unwrap();
    notices.dismiss_star(true);
    notices.offer(check());
    assert!(notices.message.is_none());
    fs::remove_file(app_data_dir().join("star-dismissed")).unwrap();
}

#[test]
#[ignore = "Queries the public announcement and release feeds"]
fn live_desktop_feeds() {
    let releases = fetch(RELEASES, 8 * 1024 * 1024).unwrap();
    let feed = fetch(FEED, 16 * 1024).unwrap();
    for platform in ["windows", "linux", "macos"] {
        assert!(
            latest_for(&releases, platform).unwrap().is_some(),
            "{platform}"
        );
        announcement(&feed, platform).unwrap();
    }
}
