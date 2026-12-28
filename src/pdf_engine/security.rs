use super::*;

fn generate_unique_file_id(input: &Path) -> [u8; 16] {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed) as u128;
    let pid = std::process::id() as u128;
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in input.to_string_lossy().as_bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    let lo = (nanos as u64) ^ hash ^ ((seq as u64).wrapping_mul(0x9e3779b97f4a7c15));
    let hi = ((nanos >> 64) as u64) ^ (pid as u64).rotate_left(17) ^ hash.rotate_right(13);
    let mut out = [0u8; 16];
    out[..8].copy_from_slice(&lo.to_be_bytes());
    out[8..].copy_from_slice(&hi.to_be_bytes());
    out
}

/// Encrypt a PDF with a password (128-bit RC4/V2).
#[allow(dead_code)]
pub fn protect_pdf(
    input: &Path,
    output: &Path,
    user_password: &str,
    owner_password: &str,
) -> Result<()> {
    protect_pdf_cancellable(input, output, user_password, owner_password, None)
}

pub fn protect_pdf_cancellable(
    input: &Path,
    output: &Path,
    user_password: &str,
    owner_password: &str,
    cancel: Option<&AtomicBool>,
) -> Result<()> {
    if user_password.is_empty() && owner_password.is_empty() {
        bail!("Provide at least a user or owner password.");
    }
    check_cancel(cancel)?;
    let mut doc =
        Document::load(input).with_context(|| format!("Failed to load {}", input.display()))?;
    if doc.is_encrypted() || doc.was_encrypted() {
        bail!("PDF is already encrypted. Unlock it first before re-encrypting.");
    }

    let owner = if owner_password.is_empty() {
        user_password
    } else {
        owner_password
    };

    // PDF encryption requires a trailer /ID array of two byte strings
    if doc.trailer.get(b"ID").is_err() {
        let id = generate_unique_file_id(input);
        let id_obj = Object::String(id.to_vec(), StringFormat::Hexadecimal);
        doc.trailer.set("ID", vec![id_obj.clone(), id_obj]);
    }
    if doc.version.as_str() < "1.4" {
        doc.version = "1.4".to_string();
    }

    // Remove unreferenced ObjStm/XRef/Linearized objects and compress plain streams
    // WITHOUT calling decompress() (avoiding ~50x file bloat!)
    doc.prune_objects();
    doc.compress();

    let state =
        lopdf::encryption::EncryptionState::try_from(lopdf::encryption::EncryptionVersion::V2 {
            document: &doc,
            owner_password: owner,
            user_password,
            key_length: 128,
            permissions: lopdf::Permissions::all(),
        })?;
    doc.encrypt(&state)?;
    save_doc_atomic(&mut doc, output, cancel)?;
    Ok(())
}

/// Unlock (decrypt) a password-protected PDF.
#[allow(dead_code)]
pub fn unlock_pdf(input: &Path, output: &Path, password: &str) -> Result<()> {
    unlock_pdf_cancellable(input, output, password, None)
}

pub fn unlock_pdf_cancellable(
    input: &Path,
    output: &Path,
    password: &str,
    cancel: Option<&AtomicBool>,
) -> Result<()> {
    check_cancel(cancel)?;
    let mut doc = Document::load_with_password(input, password).map_err(|e| {
        anyhow!(
            "Failed to unlock {} — incorrect password or unsupported encryption ({}).",
            input.display(),
            e
        )
    })?;
    if doc.is_encrypted() {
        doc.decrypt(password)
            .context("Incorrect password or unsupported encryption.")?;
    }
    doc.encryption_state = None;
    doc.trailer.remove(b"Encrypt");
    doc.compress();
    save_doc_atomic(&mut doc, output, cancel)?;
    Ok(())
}

// Protect PDF (AES-256 + Permissions)

#[derive(Debug, Clone, Copy)]
pub struct PdfPermissions {
    pub allow_print: bool,
    pub allow_copy: bool,
    pub allow_edit: bool,
}

impl Default for PdfPermissions {
    fn default() -> Self {
        Self {
            allow_print: true,
            allow_copy: true,
            allow_edit: false,
        }
    }
}

/// Encrypt a PDF with AES-256 (PDF 2.0 / V5 / R6) and explicit permission flags.
pub fn protect_pdf_aes256_cancellable(
    input: &Path,
    output: &Path,
    user_password: &str,
    owner_password: &str,
    perms: PdfPermissions,
    cancel: Option<&AtomicBool>,
) -> Result<()> {
    if user_password.is_empty() && owner_password.is_empty() {
        bail!("Provide at least a user or owner password.");
    }
    check_cancel(cancel)?;
    let mut doc =
        Document::load(input).with_context(|| format!("Failed to load {}", input.display()))?;
    if doc.is_encrypted() || doc.was_encrypted() {
        bail!("PDF is already encrypted. Unlock it first before re-encrypting.");
    }

    let owner = if owner_password.is_empty() {
        user_password
    } else {
        owner_password
    };

    if doc.trailer.get(b"ID").is_err() {
        let id = generate_unique_file_id(input);
        let id_obj = Object::String(id.to_vec(), StringFormat::Hexadecimal);
        doc.trailer.set("ID", vec![id_obj.clone(), id_obj]);
    }
    if doc.version.as_str() < "2.0" {
        doc.version = "2.0".to_string();
    }

    doc.prune_objects();
    doc.compress();

    let mut flags = lopdf::Permissions::empty();
    if perms.allow_print {
        flags |= lopdf::Permissions::PRINTABLE | lopdf::Permissions::PRINTABLE_IN_HIGH_QUALITY;
    }
    if perms.allow_copy {
        flags |= lopdf::Permissions::COPYABLE | lopdf::Permissions::COPYABLE_FOR_ACCESSIBILITY;
    }
    if perms.allow_edit {
        flags |= lopdf::Permissions::MODIFIABLE
            | lopdf::Permissions::ANNOTABLE
            | lopdf::Permissions::FILLABLE
            | lopdf::Permissions::ASSEMBLABLE;
    }

    let mut crypt_filters = std::collections::BTreeMap::new();
    crypt_filters.insert(
        b"StdCF".to_vec(),
        Arc::new(lopdf::encryption::crypt_filters::Aes256CryptFilter)
            as Arc<dyn lopdf::encryption::crypt_filters::CryptFilter>,
    );
    #[cfg(not(target_os = "android"))]
    let file_key = {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes)
            .map_err(|e| anyhow!("Cannot generate a secure file key: {e}"))?;
        bytes
    };
    #[cfg(target_os = "android")]
    let file_key = {
        use std::io::Read;
        let mut bytes = [0u8; 32];
        File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        bytes
    };

    let state =
        lopdf::encryption::EncryptionState::try_from(lopdf::encryption::EncryptionVersion::V5 {
            encrypt_metadata: true,
            crypt_filters,
            file_encryption_key: &file_key,
            stream_filter: b"StdCF".to_vec(),
            string_filter: b"StdCF".to_vec(),
            owner_password: owner,
            user_password,
            permissions: flags,
        })?;
    doc.encrypt(&state)?;
    save_doc_atomic(&mut doc, output, cancel)?;
    Ok(())
}
