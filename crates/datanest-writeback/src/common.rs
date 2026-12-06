use datanest_core::model::*;
use datanest_core::{DataNestError, Result};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub fn hash_file(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn modified_iso(path: &Path) -> Option<String> {
    std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .map(|t| {
            let dt: chrono::DateTime<chrono::Utc> = t.into();
            dt.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
        })
}

pub fn is_writable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if meta.permissions().readonly() {
        return false;
    }
    // Probe with a non-destructive open for writing on Unix; on Windows the
    // readonly flag above is the reliable signal and this open is harmless.
    std::fs::OpenOptions::new().write(true).open(path).is_ok()
}

pub fn source_check(
    path: &Path,
    stored_hash: Option<&str>,
    can_write_back: bool,
    read_only_reason: Option<String>,
) -> SourceCheck {
    let exists = path.exists();
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let current_hash = if exists { hash_file(path).ok() } else { None };
    let changed = match (stored_hash, current_hash.as_deref()) {
        (Some(stored), Some(current)) => stored != current,
        _ => false,
    };
    SourceCheck {
        exists,
        writable: exists && is_writable(path),
        can_write_back: can_write_back && exists,
        reason: if !exists {
            Some("source file is missing".into())
        } else if !can_write_back {
            read_only_reason
        } else if changed {
            Some("source file changed on disk since import".into())
        } else {
            None
        },
        current_hash,
        stored_hash: stored_hash.map(str::to_string),
        changed_externally: changed,
        modified_at: modified_iso(path),
        size_bytes: size,
    }
}

/// An in-flight transactional write. On success `commit` atomically replaces
/// the original; on drop without commit the temp file is removed and the
/// original is untouched.
pub struct WriteSession {
    source: PathBuf,
    tmp: tempfile::NamedTempFile,
    backup: Option<PathBuf>,
    committed: bool,
}

impl WriteSession {
    pub fn begin(source: &Path, expected_hash: Option<&str>, backup_dir: &Path) -> Result<Self> {
        if !source.exists() {
            return Err(DataNestError::NotFound(
                source.to_string_lossy().to_string(),
            ));
        }
        if !is_writable(source) {
            return Err(DataNestError::PermissionDenied(
                source.to_string_lossy().to_string(),
            ));
        }
        if let Some(expected) = expected_hash {
            let current = hash_file(source)?;
            if current != expected {
                return Err(DataNestError::SourceConflict(format!(
                    "expected hash {expected}, found {current}"
                )));
            }
        }
        std::fs::create_dir_all(backup_dir)?;
        let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S-%3f");
        let stem = source
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("source");
        let ext = source.extension().and_then(|s| s.to_str()).unwrap_or("");
        let backup_name = if ext.is_empty() {
            format!("{stem}-{stamp}.bak")
        } else {
            format!("{stem}-{stamp}.{ext}.bak")
        };
        let backup = backup_dir.join(backup_name);
        std::fs::copy(source, &backup)?;

        let parent = source.parent().unwrap_or_else(|| Path::new("."));
        let mut tmp = tempfile::Builder::new()
            .prefix(".datanest-")
            .suffix(&format!(".{ext}"))
            .tempfile_in(parent)?;
        // Start from a copy of the original so writers can rewrite in place.
        std::io::copy(&mut std::fs::File::open(source)?, &mut tmp)?;
        Ok(Self {
            source: source.to_path_buf(),
            tmp,
            backup: Some(backup),
            committed: false,
        })
    }

    pub fn tmp_path(&self) -> &Path {
        self.tmp.path()
    }

    pub fn backup_path(&self) -> Option<&Path> {
        self.backup.as_deref()
    }

    /// Validate by re-reading the temp file, then replace the original.
    pub fn commit(mut self, validate: &dyn Fn(&Path) -> Result<()>) -> Result<WriteOutcome> {
        validate(self.tmp.path())?;
        let tmp_path = self.tmp.path().to_path_buf();
        // Flush + close before replacing.
        let _ = self.tmp.flush();
        replace_file(&tmp_path, &self.source)?;
        self.committed = true;
        // Keep the temp file from being deleted by preventing drop cleanup:
        drop(self.tmp);
        let _ = std::fs::remove_file(&tmp_path);
        Ok(WriteOutcome {
            source_path: self.source.to_string_lossy().to_string(),
            backup_path: self.backup.clone().map(|p| p.to_string_lossy().to_string()),
            new_hash: hash_file(&self.source).ok(),
            new_modified_at: modified_iso(&self.source),
            changed_rows: 1,
        })
    }
}

// No Drop impl: the NamedTempFile inside removes the temp file when the
// session is dropped without committing, and the original is never touched.

fn replace_file(tmp: &Path, dest: &Path) -> Result<()> {
    // fs::rename cannot overwrite an existing destination on Windows, so move
    // the destination aside first (a backup copy already exists), then rename.
    let aside = dest.with_extension("datanest-aside");
    if dest.exists() {
        let _ = std::fs::remove_file(&aside);
        std::fs::rename(dest, &aside)?;
    }
    match std::fs::rename(tmp, dest) {
        Ok(()) => {
            let _ = std::fs::remove_file(&aside);
            Ok(())
        }
        Err(e) => {
            // Restore the original before reporting failure.
            let _ = std::fs::remove_file(dest);
            let _ = std::fs::rename(&aside, dest);
            Err(DataNestError::Io(e))
        }
    }
}

/// Decode bytes honouring common labels used at import time.
pub fn decode(bytes: &[u8], label: Option<&str>) -> String {
    let label = label.unwrap_or("");
    let enc = match label {
        "utf-16le" | "utf-16" => encoding_rs::UTF_16LE,
        "utf-16be" => encoding_rs::UTF_16BE,
        "windows-1256" | "cp1256" => {
            encoding_rs::Encoding::for_label(b"windows-1256").unwrap_or(encoding_rs::WINDOWS_1252)
        }
        "windows-1252" => encoding_rs::WINDOWS_1252,
        _ => {
            if bytes.starts_with(&[0xFF, 0xFE]) {
                encoding_rs::UTF_16LE
            } else if bytes.starts_with(&[0xFE, 0xFF]) {
                encoding_rs::UTF_16BE
            } else {
                encoding_rs::UTF_8
            }
        }
    };
    enc.decode(bytes).0.into_owned()
}

pub fn encode(text: &str, label: Option<&str>) -> Vec<u8> {
    match label.unwrap_or("utf-8") {
        "utf-8-bom" => {
            let mut v = vec![0xEF, 0xBB, 0xBF];
            v.extend_from_slice(text.as_bytes());
            v
        }
        "windows-1256" => {
            let enc = encoding_rs::Encoding::for_label(b"windows-1256")
                .unwrap_or(encoding_rs::WINDOWS_1252);
            enc.encode(text).0.into_owned()
        }
        "windows-1252" => encoding_rs::WINDOWS_1252.encode(text).0.into_owned(),
        "utf-16le" => text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect(),
        "utf-16be" => text.encode_utf16().flat_map(|u| u.to_be_bytes()).collect(),
        _ => text.as_bytes().to_vec(),
    }
}

pub fn delimiter_byte(label: Option<&str>) -> u8 {
    match label {
        Some(",") | Some("comma") => b',',
        Some(";") | Some("semicolon") => b';',
        Some("\t") | Some("tab") => b'\t',
        Some("|") => b'|',
        Some(other) if other.len() == 1 => other.as_bytes()[0],
        _ => b',',
    }
}
