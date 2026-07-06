//! Document identity strategies (`design.md:256-261`).
//!
//! - [`transient_id`]: `sha256(normalized_path + size + mtime)`, computed
//!   synchronously on open so the first page can render inside the 1.5 s
//!   budget.
//! - [`stable_id_from_file`] / [`stable_id_from_bytes`]:
//!   `sha256(file_content)`, computed in the background once the user is
//!   already reading. When the stable id lands, the store migrates the
//!   transient settings file to the stable id atomically.
//!
//! The string form is `sha256:<64 hex>` (matching the `document_id` example at
//! `design.md:369`).

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use pdfreader_core::types::DocumentId;
use sha2::{Digest, Sha256};

const PREFIX: &str = "sha256:";

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

fn finish(hasher: Sha256) -> DocumentId {
    let digest = hasher.finalize();
    DocumentId::new(format!("{PREFIX}{}", hex(&digest)))
}

/// Produce a stable, canonical-ish absolute path for identity purposes.
///
/// Prefers `canonicalize` (resolves symlinks and relative segments). Falls
/// back to a lexical absolute path when the file is not present yet, so the
/// function stays usable in test/migration paths.
pub fn normalize_path(path: &Path) -> PathBuf {
    if let Ok(canon) = path.canonicalize() {
        return canon;
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        match std::env::current_dir() {
            Ok(cwd) => cwd.join(path),
            Err(_) => path.to_path_buf(),
        }
    };
    lexical_normalize(&absolute)
}

/// Collapse `.`/`..` components lexically without touching the filesystem.
fn lexical_normalize(path: &Path) -> PathBuf {
    let mut stack: Vec<std::path::Component<'_>> = Vec::new();
    for component in path.components() {
        match component {
            std::path::Component::ParentDir => {
                if matches!(stack.last(), Some(std::path::Component::Normal(_))) {
                    stack.pop();
                } else {
                    stack.push(component);
                }
            }
            std::path::Component::CurDir => {}
            other => stack.push(other),
        }
    }
    let mut out = PathBuf::new();
    for component in stack {
        out.push(component.as_os_str());
    }
    out
}

/// `sha256(normalized_path + size + mtime)`.
pub fn transient_id(path: &Path, size: u64, mtime: SystemTime) -> DocumentId {
    let normalized = normalize_path(path);
    let mut hasher = Sha256::new();
    hasher.update(normalized.to_string_lossy().as_bytes());
    hasher.update(b"|size=");
    hasher.update(size.to_le_bytes());
    hasher.update(b"|mtime=");
    let nanos = mtime
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    hasher.update(nanos.to_le_bytes());
    finish(hasher)
}

/// Convenience: compute a transient id directly from a file's metadata.
pub fn transient_id_for_path(path: &Path) -> io::Result<DocumentId> {
    let meta = fs::metadata(path)?;
    let size = meta.len();
    let mtime = meta.modified().unwrap_or(UNIX_EPOCH);
    Ok(transient_id(path, size, mtime))
}

/// `sha256(content)` for an in-memory byte slice.
pub fn stable_id_from_bytes(bytes: &[u8]) -> DocumentId {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    finish(hasher)
}

/// `sha256(file_content)`, streamed so large PDFs do not need to be fully in
/// memory.
pub fn stable_id_from_file(path: &Path) -> io::Result<DocumentId> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65_536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(finish(hasher))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn id_matches_format(id: &DocumentId) -> bool {
        let s = id.to_string();
        s.starts_with(PREFIX)
            && s.len() == PREFIX.len() + 64
            && s[PREFIX.len()..].chars().all(|c| c.is_ascii_hexdigit())
    }

    #[test]
    fn transient_id_is_deterministic_for_same_inputs() {
        let path = Path::new("/tmp/fixture.pdf");
        let mtime = UNIX_EPOCH + std::time::Duration::from_secs(1000);
        let a = transient_id(path, 1234, mtime);
        let b = transient_id(path, 1234, mtime);
        assert_eq!(a, b);
        assert!(id_matches_format(&a));
    }

    #[test]
    fn transient_id_differs_across_inputs() {
        let path = Path::new("/tmp/fixture.pdf");
        let mtime = UNIX_EPOCH + std::time::Duration::from_secs(1000);
        let base = transient_id(path, 1234, mtime);
        assert_ne!(base, transient_id(path, 1235, mtime));
        assert_ne!(base, transient_id(path, 1234, UNIX_EPOCH));
        assert_ne!(base, transient_id(Path::new("/tmp/other.pdf"), 1234, mtime));
    }

    #[test]
    fn stable_id_from_bytes_is_deterministic_and_content_addressed() {
        let a = stable_id_from_bytes(b"hello");
        let b = stable_id_from_bytes(b"hello");
        let c = stable_id_from_bytes(b"world");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(id_matches_format(&a));
    }

    #[test]
    fn stable_id_from_file_matches_bytes() {
        let dir = tempfile_dir();
        let path = dir.join("sample.pdf");
        let content = b"some pdf bytes";
        let mut f = File::create(&path).unwrap();
        f.write_all(content).unwrap();
        drop(f);

        let from_file = stable_id_from_file(&path).unwrap();
        let from_bytes = stable_id_from_bytes(content);
        assert_eq!(from_file, from_bytes);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lexical_normalize_collapses_dots() {
        let p = lexical_normalize(Path::new("/a/b/../c/./d"));
        assert_eq!(p, PathBuf::from("/a/c/d"));
    }

    fn tempfile_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pdfreader-id-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }
}
