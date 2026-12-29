use super::{Version, REPO};
use sha2::{Digest, Sha256};
use std::{fs, io::Read, os::windows::fs::OpenOptionsExt, time::Duration};

pub(super) fn installed() -> bool {
    cfg!(target_arch = "x86_64")
        && std::env::current_exe().is_ok_and(|p| {
            p.with_file_name("unins000.dat").is_file() && p.with_file_name("unins000.exe").is_file()
        })
}

pub(super) struct Setup {
    dir: tempfile::TempDir,
    name: String,
    digest: String,
}

fn asset(r: &serde_json::Value, v: &Version) -> Option<(String, u64, String)> {
    if r["draft"] != false
        || r["prerelease"] != false
        || super::windows_release(r).as_ref() != Some(v)
        || !v.build.is_empty()
    {
        return None;
    }
    let name = format!("RustPDF-{v}-Setup-x64.exe");
    let a = r["assets"]
        .as_array()?
        .iter()
        .find(|a| a["name"] == name && a["state"] == "uploaded")?;
    let size = a["size"].as_u64()?;
    let hash = a["digest"].as_str()?.strip_prefix("sha256:")?;
    ((1..=256 * 1024 * 1024).contains(&size)
        && hash.len() == 64
        && hash.bytes().all(|b| b.is_ascii_hexdigit()))
    .then(|| (name, size, hash.to_ascii_lowercase()))
}

fn get(url: &str) -> anyhow::Result<ureq::Body> {
    Ok(ureq::get(url)
        .header("User-Agent", "RustPDF")
        .config()
        .timeout_global(Some(Duration::from_secs(180)))
        .build()
        .call()?
        .into_body())
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    for b in bytes {
        write!(s, "{b:02x}").unwrap();
    }
    s
}
impl Setup {
    pub(super) fn download(v: Version) -> anyhow::Result<Self> {
        let mut body = get(&format!(
            "https://api.github.com/repos/badgujarkunal93-blip/rustpdf/releases/tags/v{v}"
        ))?;
        let release = serde_json::from_str(&body.read_to_string()?)?;
        let (name, size, digest) =
            asset(&release, &v).ok_or_else(|| anyhow::anyhow!("Missing verified setup"))?;
        let dir = tempfile::Builder::new().prefix("RustPDF-").tempdir()?;
        let mut body = get(&format!("{REPO}/releases/download/v{v}/{name}"))?;
        let mut file = fs::File::create_new(dir.path().join(&name))?;
        anyhow::ensure!(std::io::copy(&mut body.as_reader().take(size + 1), &mut file)? == size);
        drop(file);
        let setup = Self { dir, name, digest };
        setup.verify()?;
        Ok(setup)
    }

    fn verify(&self) -> anyhow::Result<fs::File> {
        let mut file = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(self.dir.path().join(&self.name))?;
        let mut hash = Sha256::new();
        let mut buf = [0; 65536];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
        }
        anyhow::ensure!(hex(&hash.finalize()) == self.digest);
        Ok(file)
    }

    pub(super) fn launch(self) -> anyhow::Result<()> {
        use windows::{
            core::{w, HSTRING},
            Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        };
        let _lock = self.verify()?;
        let path = HSTRING::from(self.dir.path().join(&self.name).as_os_str());
        let result = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                &path,
                w!("/VERYSILENT /NORESTART /NOCLOSEAPPLICATIONS"),
                None,
                SW_SHOWNORMAL,
            )
        };
        anyhow::ensure!((result.0 as isize) > 32);
        let _ = self.dir.keep();
        Ok(())
    }
}

#[test]
fn rejects_modified_download() {
    let setup = Setup {
        dir: tempfile::tempdir().unwrap(),
        name: "test.exe".into(),
        digest: hex(&Sha256::digest(b"expected")),
    };
    let path = setup.dir.path().join(&setup.name);
    fs::write(&path, b"expected").unwrap();
    setup.verify().unwrap();
    fs::write(path, b"modified").unwrap();
    assert!(setup.verify().is_err());
}

#[test]
#[ignore = "Downloads an official Windows installer without running it"]
fn verify_published_setup() {
    Setup::download(Version::new(0, 3, 3)).unwrap();
}
