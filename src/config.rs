use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
    System,
}

impl ThemeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
            ThemeMode::System => "system",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "dark" => ThemeMode::Dark,
            "system" => ThemeMode::System,
            _ => ThemeMode::Light,
        }
    }

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::Light => "Light",
            ThemeMode::Dark => "Dark",
            ThemeMode::System => "System",
        }
    }

    pub fn resolve_dark(self, system_dark: bool) -> bool {
        match self {
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
            ThemeMode::System => system_dark,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewQuality {
    Low,
    Balanced,
    High,
}

impl PreviewQuality {
    pub fn as_str(self) -> &'static str {
        match self {
            PreviewQuality::Low => "low",
            PreviewQuality::Balanced => "balanced",
            PreviewQuality::High => "high",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "low" => PreviewQuality::Low,
            "high" => PreviewQuality::High,
            _ => PreviewQuality::Balanced,
        }
    }

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            PreviewQuality::Low => "Low (Fastest)",
            PreviewQuality::Balanced => "Balanced",
            PreviewQuality::High => "High (Crisp)",
        }
    }

    pub fn max_width_px(self) -> u32 {
        match self {
            PreviewQuality::Low => 768,
            PreviewQuality::Balanced => 1280,
            PreviewQuality::High => 1792,
        }
    }

    pub fn thumb_width_px(self) -> u32 {
        match self {
            PreviewQuality::Low => 220,
            PreviewQuality::Balanced => 320,
            PreviewQuality::High => 460,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QuickOpenHotkey {
    #[default]
    Off,
    AltSpace,
    CtrlAltP,
}

impl QuickOpenHotkey {
    pub fn as_str(self) -> &'static str {
        match self {
            QuickOpenHotkey::Off => "off",
            QuickOpenHotkey::AltSpace => "alt_space",
            QuickOpenHotkey::CtrlAltP => "ctrl_alt_p",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "alt_space" => QuickOpenHotkey::AltSpace,
            "ctrl_alt_p" => QuickOpenHotkey::CtrlAltP,
            _ => QuickOpenHotkey::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            QuickOpenHotkey::Off => "Off",
            QuickOpenHotkey::AltSpace => "Alt+Space",
            QuickOpenHotkey::CtrlAltP => "Ctrl+Alt+P",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub default_output_dir: Option<PathBuf>,
    pub last_used_dir: Option<PathBuf>,
    pub theme_mode: ThemeMode,
    pub ask_before_overwrite: bool,
    pub preview_quality: PreviewQuality,
    pub enable_local_log: bool,
    pub first_run_dismissed: bool,
    pub android_prompt_seen: bool,
    pub quick_open_hotkey: QuickOpenHotkey,
    pub favorites: Vec<String>,
    pub recent_tools: Vec<String>,
    pub recent_files: Vec<PathBuf>,
    pub window_width: f32,
    pub window_height: f32,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            default_output_dir: None,
            last_used_dir: None,
            theme_mode: ThemeMode::Light,
            ask_before_overwrite: true,
            preview_quality: PreviewQuality::Balanced,
            enable_local_log: true,
            first_run_dismissed: false,
            android_prompt_seen: false,
            quick_open_hotkey: QuickOpenHotkey::Off,
            favorites: vec![
                "Merge".into(),
                "Compress".into(),
                "Split".into(),
                "ImagesToPdf".into(),
            ],
            recent_tools: Vec::new(),
            recent_files: Vec::new(),
            window_width: 1240.0,
            window_height: 800.0,
        }
    }
}

pub fn app_data_dir() -> PathBuf {
    if let Ok(override_dir) = std::env::var("RUSTPDF_CONFIG_DIR") {
        if !override_dir.trim().is_empty() {
            return PathBuf::from(override_dir);
        }
    }
    #[cfg(test)]
    {
        std::env::temp_dir().join(format!("rustpdf_test_cfg_{}", std::process::id()))
    }
    #[cfg(not(test))]
    {
        #[cfg(windows)]
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata).join("RustPDF");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home).join(".config").join("rustpdf");
            }
        }
        std::env::temp_dir().join("rustpdf")
    }
}

pub fn config_path() -> PathBuf {
    app_data_dir().join("config.json")
}

pub fn log_path() -> PathBuf {
    app_data_dir().join("rustpdf.log")
}

pub fn crash_log_path() -> PathBuf {
    app_data_dir().join("crash.log")
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn json_unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(other) => out.push(other),
                None => break,
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn find_json_value<'a>(src: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{}\"", key);
    let idx = src.find(&needle)?;
    let rest = src[idx + needle.len()..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    Some(rest)
}

fn parse_json_string(rest: &str) -> Option<String> {
    let s = rest.strip_prefix('"')?;
    let mut escaped = false;
    for (i, ch) in s.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            return Some(json_unescape(&s[..i]));
        }
    }
    None
}

fn parse_json_bool(rest: &str) -> Option<bool> {
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn parse_json_f32(rest: &str) -> Option<f32> {
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-')
        .unwrap_or(rest.len());
    rest[..end].parse::<f32>().ok()
}

fn parse_json_string_array(rest: &str) -> Option<Vec<String>> {
    let s = rest.strip_prefix('[')?;
    let mut items = Vec::new();
    let mut cur = s.trim_start();
    loop {
        if cur.starts_with(']') {
            break;
        }
        if cur.starts_with('"') {
            let val = parse_json_string(cur)?;
            let inner = cur.strip_prefix('"')?;
            let mut escaped = false;
            let mut end_idx = 0usize;
            for (i, ch) in inner.char_indices() {
                if escaped {
                    escaped = false;
                    continue;
                }
                if ch == '\\' {
                    escaped = true;
                    continue;
                }
                if ch == '"' {
                    end_idx = i + 1;
                    break;
                }
            }
            items.push(val);
            cur = inner[end_idx..].trim_start();
            if let Some(after_comma) = cur.strip_prefix(',') {
                cur = after_comma.trim_start();
            }
        } else {
            break;
        }
    }
    Some(items)
}

impl AppConfig {
    pub fn to_json(&self) -> String {
        let mut s = String::from("{\n");
        match &self.default_output_dir {
            Some(p) => s.push_str(&format!(
                "  \"default_output_dir\": \"{}\",\n",
                json_escape(&p.to_string_lossy())
            )),
            None => s.push_str("  \"default_output_dir\": null,\n"),
        }
        match &self.last_used_dir {
            Some(p) => s.push_str(&format!(
                "  \"last_used_dir\": \"{}\",\n",
                json_escape(&p.to_string_lossy())
            )),
            None => s.push_str("  \"last_used_dir\": null,\n"),
        }
        s.push_str(&format!(
            "  \"theme_mode\": \"{}\",\n",
            self.theme_mode.as_str()
        ));
        s.push_str(&format!(
            "  \"dark_theme\": {},\n",
            self.theme_mode == ThemeMode::Dark
        ));
        s.push_str(&format!(
            "  \"ask_before_overwrite\": {},\n",
            self.ask_before_overwrite
        ));
        s.push_str(&format!(
            "  \"preview_quality\": \"{}\",\n",
            self.preview_quality.as_str()
        ));
        s.push_str(&format!(
            "  \"enable_local_log\": {},\n",
            self.enable_local_log
        ));
        s.push_str(&format!(
            "  \"first_run_dismissed\": {},\n",
            self.first_run_dismissed
        ));
        s.push_str(&format!(
            "  \"android_prompt_seen\": {},\n",
            self.android_prompt_seen
        ));
        s.push_str(&format!(
            "  \"quick_open_hotkey\": \"{}\",\n",
            self.quick_open_hotkey.as_str()
        ));
        s.push_str(&format!("  \"window_width\": {:.1},\n", self.window_width));
        s.push_str(&format!(
            "  \"window_height\": {:.1},\n",
            self.window_height
        ));

        let favs: Vec<String> = self
            .favorites
            .iter()
            .map(|v| format!("\"{}\"", json_escape(v)))
            .collect();
        s.push_str(&format!("  \"favorites\": [{}],\n", favs.join(", ")));

        let rtools: Vec<String> = self
            .recent_tools
            .iter()
            .map(|v| format!("\"{}\"", json_escape(v)))
            .collect();
        s.push_str(&format!("  \"recent_tools\": [{}],\n", rtools.join(", ")));

        let rfiles: Vec<String> = self
            .recent_files
            .iter()
            .take(10)
            .map(|p| format!("\"{}\"", json_escape(&p.to_string_lossy())))
            .collect();
        s.push_str(&format!("  \"recent_files\": [{}]\n", rfiles.join(", ")));
        s.push('}');
        s
    }

    pub fn from_json(src: &str) -> Self {
        let mut cfg = AppConfig::default();
        if let Some(v) = find_json_value(src, "default_output_dir") {
            cfg.default_output_dir = if v.starts_with("null") {
                None
            } else {
                parse_json_string(v)
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
            };
        }
        if let Some(v) = find_json_value(src, "last_used_dir") {
            cfg.last_used_dir = if v.starts_with("null") {
                None
            } else {
                parse_json_string(v)
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
            };
        }
        if let Some(v) = find_json_value(src, "theme_mode").and_then(parse_json_string) {
            cfg.theme_mode = ThemeMode::from_str(&v);
        } else if let Some(v) = find_json_value(src, "dark_theme").and_then(parse_json_bool) {
            cfg.theme_mode = if v { ThemeMode::Dark } else { ThemeMode::Light };
        }
        if let Some(v) = find_json_value(src, "ask_before_overwrite").and_then(parse_json_bool) {
            cfg.ask_before_overwrite = v;
        }
        if let Some(v) = find_json_value(src, "preview_quality").and_then(parse_json_string) {
            cfg.preview_quality = PreviewQuality::from_str(&v);
        }
        if let Some(v) = find_json_value(src, "enable_local_log").and_then(parse_json_bool) {
            cfg.enable_local_log = v;
        }
        if let Some(v) = find_json_value(src, "first_run_dismissed").and_then(parse_json_bool) {
            cfg.first_run_dismissed = v;
        }
        if let Some(v) = find_json_value(src, "android_prompt_seen").and_then(parse_json_bool) {
            cfg.android_prompt_seen = v;
        }
        if let Some(v) = find_json_value(src, "quick_open_hotkey").and_then(parse_json_string) {
            cfg.quick_open_hotkey = QuickOpenHotkey::from_str(&v);
        }
        if let Some(v) = find_json_value(src, "window_width").and_then(parse_json_f32) {
            cfg.window_width = v.clamp(960.0, 4096.0);
        }
        if let Some(v) = find_json_value(src, "window_height").and_then(parse_json_f32) {
            cfg.window_height = v.clamp(640.0, 2160.0);
        }
        if let Some(v) = find_json_value(src, "favorites").and_then(parse_json_string_array) {
            cfg.favorites = v;
        }
        if let Some(v) = find_json_value(src, "recent_tools").and_then(parse_json_string_array) {
            cfg.recent_tools = v;
        }
        if let Some(v) = find_json_value(src, "recent_files").and_then(parse_json_string_array) {
            cfg.recent_files = v.into_iter().map(PathBuf::from).collect();
        }
        cfg
    }

    pub fn load() -> Self {
        let p = config_path();
        if let Ok(text) = fs::read_to_string(&p) {
            Self::from_json(&text)
        } else {
            Self::default()
        }
    }

    pub fn save(&self) -> anyhow::Result<()> {
        #[cfg(test)]
        if std::env::var_os("RUSTPDF_CONFIG_DIR").is_none() {
            return Ok(());
        }
        self.save_to(&config_path())
    }

    fn save_to(&self, target: &std::path::Path) -> anyhow::Result<()> {
        crate::pdf_engine::write_bytes_atomic(target, self.to_json().as_bytes(), None)
    }
}

pub fn append_log(enabled: bool, level: &str, message: &str) {
    if !enabled {
        return;
    }
    #[cfg(test)]
    if std::env::var_os("RUSTPDF_CONFIG_DIR").is_none() {
        return;
    }
    let dir = app_data_dir();
    let _ = fs::create_dir_all(&dir);
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path())
    {
        let _ = writeln!(f, "[{}] [{}] {}", ts, level, message);
    }
}

pub fn friendly_error_message(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("password") || lower.contains("encrypt") {
        "This PDF is password-protected. Enter the password or open Unlock PDF first.".to_string()
    } else if lower.contains("permission denied") || lower.contains("os error 5") {
        "Cannot write to this location because the file is open in another app or access was denied."
            .to_string()
    } else if lower.contains("no such file")
        || lower.contains("cannot find")
        || lower.contains("not found")
    {
        "The selected file could not be found. It may have been moved or deleted.".to_string()
    } else if lower.contains("corrupt")
        || lower.contains("invalid xref")
        || lower.contains("trailer")
        || lower.contains("malformed")
        || lower.contains("eof")
    {
        "This PDF appears damaged or incomplete. Try Repair PDF to rebuild its structure."
            .to_string()
    } else if lower.contains("out of range") || lower.contains("page range") {
        raw.to_string()
    } else if raw.len() > 140 {
        format!(
            "Operation failed: {}… (click 'Copy error details' for full info)",
            &raw[..136]
        )
    } else {
        raw.to_string()
    }
}

#[cfg(test)]
mod recovery_tests {
    use super::*;
    use crate::tests::TempDirGuard;

    #[test]
    fn settings_save_ignores_unrelated_temp_file_and_replaces_atomically() {
        let dir = TempDirGuard::new("settings_atomic");
        let path = dir.join("config.json");
        let unrelated = dir.join("config.json.tmp");
        fs::write(&unrelated, b"other writer").unwrap();
        let mut config = AppConfig::default();
        config.save_to(&path).unwrap();
        config.window_width += 50.;
        config.save_to(&path).unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), config.to_json());
        assert_eq!(fs::read(unrelated).unwrap(), b"other writer");
    }

    #[cfg(windows)]
    #[test]
    fn locked_settings_survive_failed_replacement_and_retry() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = TempDirGuard::new("settings_locked");
        let path = dir.join("config.json");
        let mut config = AppConfig::default();
        config.save_to(&path).unwrap();
        let before = fs::read(&path).unwrap();
        let lock = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap();
        config.window_width += 80.;
        assert!(config.save_to(&path).is_err());
        drop(lock);
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        config.save_to(&path).unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), config.to_json());
    }
}
