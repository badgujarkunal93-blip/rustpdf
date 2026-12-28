use super::*;
use std::fs::File;
use std::io::BufWriter;
struct TempFileGuard {
    path: Option<PathBuf>,
}

impl TempFileGuard {
    fn new(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    fn disarm(&mut self) -> Option<PathBuf> {
        self.path.take()
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if let Some(ref p) = self.path {
            let _ = fs::remove_file(p);
        }
    }
}

fn create_temp_path_for(target: &Path) -> Result<PathBuf> {
    let parent = match target.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent)
        .with_context(|| format!("Failed to create output directory {}", parent.display()))?;

    let seq = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let stem = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("output.pdf");
    Ok(parent.join(format!(".{}.{}.{}.{}.tmp", stem, pid, seq, nanos)))
}

pub(super) fn save_with_writer<F>(
    output: &Path,
    cancel: Option<&AtomicBool>,
    writer: F,
) -> Result<()>
where
    F: FnOnce(&mut BufWriter<File>) -> Result<()>,
{
    check_cancel(cancel)?;
    let tmp_path = create_temp_path_for(output)?;
    let file = File::options()
        .write(true)
        .create_new(true)
        .open(&tmp_path)
        .with_context(|| format!("Failed to create temporary file {}", tmp_path.display()))?;
    let mut guard = TempFileGuard::new(tmp_path.clone());
    {
        let mut buf = BufWriter::new(file);
        writer(&mut buf)?;
        use std::io::Write;
        buf.flush()?;
        let inner = buf
            .into_inner()
            .map_err(|e| anyhow!("Failed to flush output buffer: {}", e))?;
        inner
            .sync_all()
            .context("Failed to sync temporary output to disk")?;
    }

    check_cancel(cancel)?;
    fs::rename(&tmp_path, output)
        .with_context(|| format!("Failed to save output to {}", output.display()))?;
    guard.disarm();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn failures_after_writing_preserve_destination_and_clean_up() {
        let dir = crate::tests::TempDirGuard::new("atomic_failure");
        let output = dir.join("original.pdf");
        fs::write(&output, b"original").unwrap();
        for cancel in [true, false] {
            let flag = AtomicBool::new(false);
            let result = save_with_writer(&output, Some(&flag), |writer| {
                writer.write_all(b"unfinished")?;
                writer.flush()?;
                if !cancel {
                    bail!("simulated write failure");
                }
                flag.store(true, Ordering::SeqCst);
                Ok(())
            });
            assert!(result.is_err());
            assert_eq!(fs::read(&output).unwrap(), b"original");
            assert_eq!(fs::read_dir(output.parent().unwrap()).unwrap().count(), 1);
        }
    }
}
