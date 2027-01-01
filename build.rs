use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(output) = Command::new("where.exe").arg("rc.exe").output() {
        if output.status.success() {
            if let Some(line) = String::from_utf8_lossy(&output.stdout).lines().next() {
                let p = PathBuf::from(line.trim());
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = fs::read_dir(kits) {
        let mut versions: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        versions.sort();
        versions.reverse();
        for v in versions {
            let candidate = v.join("x64").join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn find_windres() -> Option<PathBuf> {
    if let Ok(output) = Command::new("where.exe").arg("windres.exe").output() {
        if output.status.success() {
            if let Some(line) = String::from_utf8_lossy(&output.stdout).lines().next() {
                let p = PathBuf::from(line.trim());
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    let msys = PathBuf::from(r"C:\msys64\ucrt64\bin\windres.exe");
    if msys.is_file() {
        return Some(msys);
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/pdf_preview/quartz.c");
        cc::Build::new()
            .file("src/pdf_preview/quartz.c")
            .compile("quartz_pdf");
        println!("cargo:rustc-link-lib=framework=CoreGraphics");
        println!("cargo:rustc-link-lib=framework=CoreFoundation");
        return;
    }
    println!("cargo:rerun-if-changed=assets/rustpdf.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = match env::var("CARGO_MANIFEST_DIR") {
        Ok(d) => PathBuf::from(d),
        Err(_) => return,
    };
    let out_dir = match env::var("OUT_DIR") {
        Ok(d) => PathBuf::from(d),
        Err(_) => return,
    };
    let ico_path = manifest_dir.join("assets").join("rustpdf.ico");
    if !ico_path.is_file() {
        println!("cargo:warning=assets/rustpdf.ico not found; skipping Windows icon embedding");
        return;
    }

    let ico_escaped = ico_path.to_string_lossy().replace('\\', "/");
    let version = env!("CARGO_PKG_VERSION");
    let numeric = format!(
        "{},{},{},0",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH")
    );
    let rc_content = format!(
        r#"1 ICON "{ico_escaped}"
1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "CompanyName", "RustPDF"
            VALUE "FileDescription", "RustPDF - Offline PDF Studio"
            VALUE "FileVersion", "{version}"
            VALUE "InternalName", "rustpdf"
            VALUE "OriginalFilename", "rustpdf.exe"
            VALUE "ProductName", "RustPDF"
            VALUE "ProductVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#
    );

    let rc_path = out_dir.join("rustpdf.rc");
    if fs::write(&rc_path, rc_content).is_err() {
        println!("cargo:warning=failed to write rustpdf.rc");
        return;
    }

    if let Some(rc) = find_rc_exe() {
        let res_path = out_dir.join("rustpdf.res");
        let status = Command::new(rc)
            .args(["/nologo", "/fo"])
            .arg(&res_path)
            .arg(&rc_path)
            .status();
        if matches!(status, Ok(s) if s.success()) && res_path.is_file() {
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
            return;
        }
    }

    if let Some(windres) = find_windres() {
        let obj_path = out_dir.join("rustpdf_res.o");
        let status = Command::new(windres)
            .args(["-O", "coff", "-F", "pe-x86-64", "-i"])
            .arg(&rc_path)
            .arg("-o")
            .arg(&obj_path)
            .status();
        if matches!(status, Ok(s) if s.success()) && obj_path.is_file() {
            println!("cargo:rustc-link-arg-bins={}", obj_path.display());
            return;
        }
    }

    println!("cargo:warning=neither rc.exe nor windres.exe found; exe icon not embedded");
}
