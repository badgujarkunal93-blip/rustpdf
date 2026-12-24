use crate::config::QuickOpenHotkey;
use anyhow::{bail, Result};
#[cfg(windows)]
use anyhow::Context;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

/// Parsed CLI launch arguments for RustPDF.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LaunchArgs {
    pub path: Option<PathBuf>,
    pub open_in_viewer: bool,
}

/// Parse command-line arguments (excluding argv[0]).
///
/// Supports `--view <file.pdf>` (used by Windows file associations and quick-open
/// workflows) as well as a bare `<file.pdf>` path.
#[must_use]
pub fn parse_launch_args<I, S>(args: I) -> LaunchArgs
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut open_in_viewer = false;
    let mut path: Option<PathBuf> = None;

    for raw in args {
        let s = raw.as_ref();
        if s.eq_ignore_ascii_case("--view") || s.eq_ignore_ascii_case("-v") {
            open_in_viewer = true;
            continue;
        }
        if path.is_none() && !s.starts_with('-') {
            let candidate = PathBuf::from(s);
            let is_pdf = candidate
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("pdf"))
                .unwrap_or(false);
            if is_pdf {
                path = Some(candidate);
            }
        }
    }

    LaunchArgs {
        path,
        open_in_viewer,
    }
}

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const PROG_ID: &str = "RustPDF.Document";

#[cfg(windows)]
fn run_reg(args: &[&str]) -> Result<()> {
    use std::os::windows::process::CommandExt;
    let status = std::process::Command::new("reg.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .context("failed to launch reg.exe")?;
    if !status.success() {
        bail!("reg.exe exited with status {status}");
    }
    Ok(())
}

/// Returns true if RustPDF is registered as a per-user Windows `.pdf` handler.
#[must_use]
pub fn is_registered_pdf_handler() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("reg.exe")
            .args([
                "query",
                &format!(r"HKCU\Software\Classes\{PROG_ID}\shell\open\command"),
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Register RustPDF under `HKCU` (no administrator privileges required) so it appears
/// in Windows "Open with" and Default Apps with `--view "%1"` for instant PDF viewing.
pub fn register_as_pdf_viewer(exe_path: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        let exe = exe_path
            .to_str()
            .context("executable path contains invalid UTF-8")?;
        let command = format!("\"{exe}\" --view \"%1\"");
        let icon = format!("\"{exe}\",0");

        let prog_key = format!(r"HKCU\Software\Classes\{PROG_ID}");
        run_reg(&["add", &prog_key, "/ve", "/d", "PDF Document", "/f"])
            .context("failed to register ProgId")?;
        run_reg(&[
            "add",
            &prog_key,
            "/v",
            "FriendlyTypeName",
            "/d",
            "RustPDF Document",
            "/f",
        ])?;
        run_reg(&[
            "add",
            &format!(r"{prog_key}\DefaultIcon"),
            "/ve",
            "/d",
            &icon,
            "/f",
        ])?;
        run_reg(&[
            "add",
            &format!(r"{prog_key}\shell\open\command"),
            "/ve",
            "/d",
            &command,
            "/f",
        ])
        .context("failed to register open command")?;

        run_reg(&[
            "add",
            r"HKCU\Software\Classes\.pdf\OpenWithProgids",
            "/v",
            PROG_ID,
            "/t",
            "REG_NONE",
            "/f",
        ])?;

        // Also register per-exe Applications entry so Windows 11 Default Apps & Open With show the icon.
        let app_key = r"HKCU\Software\Classes\Applications\rustpdf.exe";
        run_reg(&[
            "add",
            app_key,
            "/v",
            "FriendlyAppName",
            "/d",
            "RustPDF",
            "/f",
        ])?;
        run_reg(&[
            "add",
            &format!(r"{app_key}\DefaultIcon"),
            "/ve",
            "/d",
            &icon,
            "/f",
        ])?;
        run_reg(&[
            "add",
            &format!(r"{app_key}\shell\open\command"),
            "/ve",
            "/d",
            &command,
            "/f",
        ])?;
        run_reg(&[
            "add",
            &format!(r"{app_key}\SupportedTypes"),
            "/v",
            ".pdf",
            "/t",
            "REG_SZ",
            "/d",
            "",
            "/f",
        ])?;

        run_reg(&[
            "add",
            r"HKCU\Software\RustPDF\Capabilities",
            "/v",
            "ApplicationName",
            "/d",
            "RustPDF",
            "/f",
        ])?;
        run_reg(&[
            "add",
            r"HKCU\Software\RustPDF\Capabilities",
            "/v",
            "ApplicationDescription",
            "/d",
            "Offline pure-Rust PDF viewer and toolkit",
            "/f",
        ])?;
        run_reg(&[
            "add",
            r"HKCU\Software\RustPDF\Capabilities",
            "/v",
            "ApplicationIcon",
            "/d",
            &icon,
            "/f",
        ])?;
        run_reg(&[
            "add",
            r"HKCU\Software\RustPDF\Capabilities\FileAssociations",
            "/v",
            ".pdf",
            "/d",
            PROG_ID,
            "/f",
        ])?;
        run_reg(&[
            "add",
            r"HKCU\Software\RegisteredApplications",
            "/v",
            "RustPDF",
            "/d",
            r"Software\RustPDF\Capabilities",
            "/f",
        ])?;

        notify_assoc_changed();
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = exe_path;
        bail!("default PDF viewer registration is only supported on Windows")
    }
}

#[cfg(windows)]
fn notify_assoc_changed() {
    use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
    // SAFETY: SHCNE_ASSOCCHANGED with SHCNF_IDLIST takes null pointers per Win32 docs.
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
}

/// Remove RustPDF's per-user `.pdf` handler registration cleanly.
pub fn unregister_pdf_viewer() -> Result<()> {
    #[cfg(windows)]
    {
        let _ = run_reg(&["delete", &format!(r"HKCU\Software\Classes\{PROG_ID}"), "/f"]);
        let _ = run_reg(&[
            "delete",
            r"HKCU\Software\Classes\.pdf\OpenWithProgids",
            "/v",
            PROG_ID,
            "/f",
        ]);
        let _ = run_reg(&[
            "delete",
            r"HKCU\Software\Classes\Applications\rustpdf.exe",
            "/f",
        ]);
        let _ = run_reg(&["delete", r"HKCU\Software\RustPDF\Capabilities", "/f"]);
        let _ = run_reg(&[
            "delete",
            r"HKCU\Software\RegisteredApplications",
            "/v",
            "RustPDF",
            "/f",
        ]);
        notify_assoc_changed();
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

/// Open Windows' official Default Apps settings page so the user can choose RustPDF
/// for `.pdf` files without bypassing OS file-association protections.
pub fn open_windows_default_apps() -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd.exe")
            .args(["/C", "start", "", "ms-settings:defaultapps"])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .context("failed to open Windows Default Apps settings")?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        bail!("default apps settings are only supported on Windows")
    }
}

/// Handle to a background Win32 global hotkey listener thread.
/// Automatically unregisters the hotkey and exits the thread on drop.
pub struct GlobalHotkeyGuard {
    #[cfg(windows)]
    thread_id: u32,
    #[cfg(windows)]
    join: Option<std::thread::JoinHandle<()>>,
    #[allow(dead_code)]
    pub hotkey: QuickOpenHotkey,
}

impl GlobalHotkeyGuard {
    /// Start listening for `hotkey` system-wide while RustPDF is running.
    /// Sends `()` on the returned receiver each time the user presses it.
    pub fn start(
        hotkey: QuickOpenHotkey,
        ctx: egui::Context,
    ) -> Result<(Self, mpsc::Receiver<()>)> {
        #[cfg(windows)]
        {
            use windows::Win32::System::Threading::GetCurrentThreadId;
            use windows::Win32::UI::Input::KeyboardAndMouse::{
                RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL,
                MOD_NOREPEAT,
            };
            use windows::Win32::UI::WindowsAndMessaging::{
                GetMessageW, PeekMessageW, MSG, PM_NOREMOVE, WM_HOTKEY,
            };

            let (mods, vk): (HOT_KEY_MODIFIERS, u32) = match hotkey {
                QuickOpenHotkey::Off => bail!("hotkey is disabled"),
                QuickOpenHotkey::AltSpace => (MOD_ALT | MOD_NOREPEAT, 0x20), // VK_SPACE
                QuickOpenHotkey::CtrlAltP => (MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 0x50), // 'P'
            };

            let (tx, rx) = mpsc::channel();
            let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();

            let join = std::thread::Builder::new()
                .name("rustpdf-hotkey".to_string())
                .spawn(move || {
                    const HOTKEY_ID: i32 = 0x5250; // "RP"

                    // Force creation of this thread's Win32 message queue before sharing thread_id.
                    let mut init_msg = MSG::default();
                    // SAFETY: `init_msg` is a valid mutable stack struct and PM_NOREMOVE only peeks.
                    unsafe {
                        let _ = PeekMessageW(&mut init_msg, None, 0, 0, PM_NOREMOVE);
                    }

                    // SAFETY: Passing `None` registers a thread-local hotkey tied to this thread's queue.
                    let reg = unsafe { RegisterHotKey(None, HOTKEY_ID, mods, vk) };
                    if let Err(err) = reg {
                        let _ = ready_tx.send(Err(format!(
                            "Could not register {} (already used by another app: {err})",
                            hotkey.label()
                        )));
                        return;
                    }

                    // SAFETY: `GetCurrentThreadId` has no preconditions and returns the Win32 thread ID.
                    let tid = unsafe { GetCurrentThreadId() };
                    let _ = ready_tx.send(Ok(tid));

                    let mut msg = MSG::default();
                    loop {
                        // SAFETY: `msg` is valid and `None` listens for messages on the calling thread queue.
                        let ret = unsafe { GetMessageW(&mut msg, None, 0, 0) };
                        if ret.0 <= 0 {
                            break;
                        }
                        if msg.message == WM_HOTKEY && msg.wParam.0 == HOTKEY_ID as usize {
                            let _ = tx.send(());
                            ctx.request_repaint();
                        }
                    }

                    // SAFETY: Matches the successful `RegisterHotKey(None, HOTKEY_ID, ...)` on this thread.
                    unsafe {
                        let _ = UnregisterHotKey(None, HOTKEY_ID);
                    }
                })
                .context("failed to spawn hotkey listener thread")?;

            match ready_rx.recv() {
                Ok(Ok(thread_id)) => Ok((
                    Self {
                        thread_id,
                        join: Some(join),
                        hotkey,
                    },
                    rx,
                )),
                Ok(Err(msg)) => {
                    let _ = join.join();
                    bail!("{msg}");
                }
                Err(_) => {
                    let _ = join.join();
                    bail!("hotkey listener thread exited unexpectedly");
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (hotkey, ctx);
            bail!("global hotkeys are only supported on Windows")
        }
    }
}

impl Drop for GlobalHotkeyGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            use windows::Win32::Foundation::{LPARAM, WPARAM};
            use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};

            // SAFETY: `self.thread_id` belongs to our dedicated message-loop thread; WM_QUIT ends GetMessageW cleanly.
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
            if let Some(handle) = self.join.take() {
                let _ = handle.join();
            }
        }
    }
}
