//! Scoped `cache://` URI protocol resolver (`design.md:130-138,769`).
//!
//! Rendered page bitmaps are served to the webview via an opaque
//! `cache://localhost/<relative-path>` URL instead of a `file://` absolute path,
//! so the frontend never learns the real filesystem location and a
//! compromised/replayable URL can never reach outside the cache root. The
//! resolver joins the URL path onto
//! [`StorePaths::cache_dir`] and rejects anything that escapes via `..` or an
//! absolute path.
//!
//! The pure [`resolve`] function is unit-testable without a Tauri runtime;
//! [`run`] (in `lib.rs`) wires it into the Tauri URI scheme protocol.

use std::path::Path;

/// Outcome of resolving a `cache://` request.
#[derive(Debug)]
pub enum CacheResolution {
    /// The file bytes, ready to be served as `image/png`.
    Bytes(Vec<u8>),
    /// The path did not map to a readable file under the cache root.
    NotFound,
}

/// Resolve a `cache://` URI against `cache_root`, returning the file bytes on
/// success. Any traversal outside the root, missing file, or malformed URI
/// yields [`CacheResolution::NotFound`]; partial paths are never leaked.
pub fn resolve(cache_root: &Path, uri: &str) -> CacheResolution {
    let relative = match extract_relative_path(uri) {
        Some(p) => p,
        None => return CacheResolution::NotFound,
    };
    let target = cache_root.join(&relative);
    let canon_root = match cache_root.canonicalize() {
        Ok(p) => p,
        Err(_) => return CacheResolution::NotFound,
    };
    let canon_target = match target.canonicalize() {
        Ok(p) => p,
        Err(_) => return CacheResolution::NotFound,
    };
    if !canon_target.starts_with(&canon_root) {
        return CacheResolution::NotFound;
    }
    match std::fs::read(&canon_target) {
        Ok(bytes) => CacheResolution::Bytes(bytes),
        Err(_) => CacheResolution::NotFound,
    }
}

/// Extract the path relative to the cache root from a `cache://` URI.
///
/// Tauri custom protocols are expected as `cache://localhost/<rel>` on macOS
/// and Linux. The resolver also accepts other authorities and no-authority
/// forms so the pure parser stays tolerant while the URL generator owns the
/// canonical shape.
fn extract_relative_path(uri: &str) -> Option<String> {
    let after_scheme = uri.split("://").nth(1)?;
    let slash_idx = after_scheme.find('/')?;
    let path = &after_scheme[slash_idx..];
    let trimmed = path.trim_start_matches('/');
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;

    fn seeded_root() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let doc_dir = dir.path().join("sha256:abc");
        fs::create_dir_all(&doc_dir).unwrap();
        let mut f = fs::File::create(doc_dir.join("page-1-scale-1.0.png")).unwrap();
        f.write_all(b"PNG-BYTES").unwrap();
        dir
    }

    #[test]
    fn resolve_serves_file_under_document_id() {
        let root = seeded_root();
        let res = resolve(
            root.path(),
            "cache://localhost/sha256:abc/page-1-scale-1.0.png",
        );
        match res {
            CacheResolution::Bytes(b) => assert_eq!(b, b"PNG-BYTES"),
            CacheResolution::NotFound => panic!("expected bytes"),
        }
    }

    #[test]
    fn resolve_handles_no_authority_form() {
        let root = seeded_root();
        let res = resolve(root.path(), "cache:///sha256:abc/page-1-scale-1.0.png");
        assert!(matches!(res, CacheResolution::Bytes(_)));
    }

    #[test]
    fn resolve_rejects_traversal() {
        let root = seeded_root();
        // Seed a secret outside the cache root.
        let outside = root.path().parent().unwrap().join("secret.txt");
        fs::write(&outside, "TOPSECRET").unwrap();
        let uri = format!(
            "cache://localhost/sha256:abc/../../../{}",
            outside.file_name().unwrap().to_string_lossy()
        );
        let res = resolve(root.path(), &uri);
        assert!(
            matches!(res, CacheResolution::NotFound),
            "traversal must not escape the cache root"
        );
        let _ = fs::remove_file(&outside);
    }

    #[test]
    fn resolve_rejects_missing_file() {
        let root = seeded_root();
        let res = resolve(root.path(), "cache://localhost/sha256:abc/missing.png");
        assert!(matches!(res, CacheResolution::NotFound));
    }

    #[test]
    fn resolve_rejects_malformed_uri() {
        let root = seeded_root();
        assert!(matches!(
            resolve(root.path(), "not-a-uri"),
            CacheResolution::NotFound
        ));
        assert!(matches!(
            resolve(root.path(), "cache://localhost"),
            CacheResolution::NotFound
        ));
    }

    #[test]
    fn extract_relative_path_strips_authority() {
        assert_eq!(
            extract_relative_path("cache://localhost/a/b.png").as_deref(),
            Some("a/b.png")
        );
        assert_eq!(
            extract_relative_path("cache://host/a/b.png").as_deref(),
            Some("a/b.png")
        );
        assert_eq!(
            extract_relative_path("cache:///a/b.png").as_deref(),
            Some("a/b.png")
        );
        assert_eq!(
            extract_relative_path("http://cache.localhost/a/b.png").as_deref(),
            Some("a/b.png")
        );
        assert!(extract_relative_path("cache://host").is_none());
        assert!(extract_relative_path("garbage").is_none());
    }
}
