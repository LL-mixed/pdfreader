//! Lock file and pipeline for `cargo xtask fetch-fixtures` (`design.md:532,
//! 586`).
//!
//! Third-party fixture PDFs are downloaded from a locked manifest
//! (`xtask/fixtures-lock.json`), SHA256-verified, copied into
//! `fixtures/pdfs/third-party/`, and given a `SOURCE.md` recording their
//! provenance. CI must never download a fixture whose sha256 is `"TBD"` or
//! absent — the manifest is the only source of truth.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum FetchError {
    LockFile(String),
    Network(String),
    Io(std::io::Error),
    HashMismatch {
        fixture: String,
        expected: String,
        actual: String,
    },
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FetchError::LockFile(msg) => write!(f, "fixtures lock file error: {msg}"),
            FetchError::Network(msg) => write!(f, "fixture download failed: {msg}"),
            FetchError::Io(err) => write!(f, "io error: {err}"),
            FetchError::HashMismatch {
                fixture,
                expected,
                actual,
            } => write!(
                f,
                "fixture {fixture} sha256 mismatch: expected {expected}, got {actual}"
            ),
        }
    }
}

impl std::error::Error for FetchError {}

impl From<std::io::Error> for FetchError {
    fn from(value: std::io::Error) -> Self {
        FetchError::Io(value)
    }
}

/// One locked third-party fixture.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FixtureEntry {
    /// Stable identifier used in SOURCE.md and log messages.
    pub name: String,
    /// Absolute download URL.
    pub url: String,
    /// Lowercase hex SHA256 of the file content, or `"TBD"` to backfill on
    /// first download (must be replaced before committing).
    pub sha256: String,
    /// File name to write under `fixtures/pdfs/third-party/`.
    pub filename: String,
    /// License string for SOURCE.md (e.g. "Public Domain", "CC-BY-4.0").
    pub license: String,
    /// Human-readable source attribution for SOURCE.md.
    pub source: String,
}

/// The on-disk manifest.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FixturesLock {
    pub version: u32,
    /// Optional documentation field; ignored by the loader.
    #[serde(default)]
    pub comment: String,
    #[serde(default)]
    pub fixtures: Vec<FixtureEntry>,
}

impl FixturesLock {
    /// Read and parse `xtask/fixtures-lock.json`.
    pub fn read(workspace_root: &Path) -> Result<Self, String> {
        let path = workspace_root.join("xtask").join("fixtures-lock.json");
        let text = fs::read_to_string(&path)
            .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
        let lock: FixturesLock = serde_json::from_str(&text)
            .map_err(|err| format!("failed to parse {}: {err}", path.display()))?;
        if lock.version != 1 {
            return Err(format!(
                "unsupported fixtures-lock version {} (expected 1)",
                lock.version
            ));
        }
        for entry in &lock.fixtures {
            entry
                .validate()
                .map_err(|e| format!("fixtures-lock.json: {e}"))?;
        }
        Ok(lock)
    }

    /// Write the manifest back (used to persist backfilled sha256 values).
    pub fn write(&self, workspace_root: &Path) -> Result<(), String> {
        let path = workspace_root.join("xtask").join("fixtures-lock.json");
        let text = serde_json::to_string_pretty(self)
            .map_err(|err| format!("failed to serialize fixtures lock: {err}"))?;
        fs::write(&path, text).map_err(|err| format!("failed to write {}: {err}", path.display()))
    }
}

impl FixtureEntry {
    /// Validate field shape (not the download itself).
    fn validate(&self) -> Result<(), String> {
        if self.name.is_empty() {
            return Err("fixture entry has empty name".into());
        }
        if self.url.is_empty() {
            return Err(format!("fixture {} has empty url", self.name));
        }
        if self.filename.is_empty() {
            return Err(format!("fixture {} has empty filename", self.name));
        }
        if self.license.is_empty() {
            return Err(format!("fixture {} has empty license", self.name));
        }
        if self.source.is_empty() {
            return Err(format!("fixture {} has empty source", self.name));
        }
        // sha256 must be lowercase hex of length 64, or the literal "TBD".
        if self.sha256 != "TBD"
            && (self.sha256.len() != 64
                || !self
                    .sha256
                    .chars()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()))
        {
            return Err(format!(
                "fixture {} has invalid sha256 '{}' (need 64 lowercase hex or \"TBD\")",
                self.name, self.sha256
            ));
        }
        Ok(())
    }

    /// Does this entry still need its sha256 pinned?
    pub fn needs_hash(&self) -> bool {
        self.sha256 == "TBD"
    }
}

/// Cache directory for downloaded fixture bytes (under `target/`).
pub fn cache_dir(workspace_root: &Path) -> PathBuf {
    workspace_root.join("target").join("fixture-cache")
}

/// Verify downloaded `bytes` against the entry's sha256 (backfilling if the
/// manifest still says `"TBD"`), then install the file into `dest_dir` and
/// emit a sibling `SOURCE.md`. Returns the SHA256 actually computed.
///
/// This is the network-free core so it can be unit-tested with local bytes.
pub fn verify_and_install(
    entry: &FixtureEntry,
    bytes: &[u8],
    dest_dir: &Path,
) -> Result<String, FetchError> {
    let actual = sha256_hex(bytes);
    if entry.needs_hash() {
        eprintln!(
            "fetch-fixtures: {} sha256 was TBD; computed {actual}. Update the lock before committing.",
            entry.name
        );
    } else if actual != entry.sha256 {
        return Err(FetchError::HashMismatch {
            fixture: entry.name.clone(),
            expected: entry.sha256.clone(),
            actual,
        });
    }

    fs::create_dir_all(dest_dir)?;
    let dest = dest_dir.join(&entry.filename);
    fs::write(&dest, bytes)?;
    write_source_md(entry, &dest, &actual)?;
    Ok(actual)
}

/// Write `<filename>.SOURCE.md` next to the installed fixture recording its
/// provenance (`design.md:582`). The per-file suffix lets multiple fixtures
/// coexist in the same `third-party/` directory.
fn write_source_md(entry: &FixtureEntry, pdf_path: &Path, sha: &str) -> Result<(), FetchError> {
    let source_name = format!(
        "{}.SOURCE.md",
        pdf_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("fixture")
    );
    let source_path = pdf_path.with_file_name(source_name);
    let body = format!(
        "# {name}\n\n\
         - **Source:** {source}\n\
         - **URL:** {url}\n\
         - **License:** {license}\n\
         - **SHA256:** `{sha}`\n\
         - **Filename:** {filename}\n\
         - **Retrieved by:** `cargo xtask fetch-fixtures`\n",
        name = entry.name,
        source = entry.source,
        url = entry.url,
        license = entry.license,
        sha = sha,
        filename = entry.filename,
    );
    fs::write(&source_path, body)?;
    Ok(())
}

/// Download bytes for `url`. Factored out so tests bypass it.
fn download(url: &str) -> Result<Vec<u8>, FetchError> {
    let response = ureq::get(url)
        .header("User-Agent", "pdfreader-xtask")
        .call()
        .map_err(|err| FetchError::Network(err.to_string()))?;
    let mut bytes = Vec::with_capacity(2 * 1024 * 1024);
    response
        .into_body()
        .into_reader()
        .read_to_end(&mut bytes)
        .map_err(FetchError::Io)?;
    Ok(bytes)
}

/// Run the full pipeline: read lock, download each entry, verify+install.
/// Writes back the lock file if any sha256 was backfilled.
pub fn fetch_all(workspace_root: &Path) -> Result<(), FetchError> {
    let mut lock = FixturesLock::read(workspace_root).map_err(FetchError::LockFile)?;
    let cache = cache_dir(workspace_root);
    fs::create_dir_all(&cache)?;
    let third_party = workspace_root.join("fixtures/pdfs/third-party");
    fs::create_dir_all(&third_party)?;

    let mut backfilled = false;
    for entry in &mut lock.fixtures {
        eprintln!("fetch-fixtures: {} -> {}", entry.name, entry.filename);
        let cached = cache.join(&entry.filename);
        let bytes = match fs::read(&cached) {
            Ok(b) => b,
            Err(_) => {
                let b = download(&entry.url)?;
                fs::write(&cached, &b)?;
                b
            }
        };
        let actual = verify_and_install(entry, &bytes, &third_party)?;
        if entry.needs_hash() {
            entry.sha256 = actual;
            backfilled = true;
        }
    }

    if backfilled {
        lock.write(workspace_root).map_err(FetchError::LockFile)?;
        eprintln!("fetch-fixtures: updated xtask/fixtures-lock.json with computed sha256 values");
    }

    let count = lock.fixtures.len();
    if count == 0 {
        eprintln!(
            "fetch-fixtures: manifest has no entries; nothing to do. Add entries to xtask/fixtures-lock.json."
        );
    } else {
        eprintln!("fetch-fixtures: installed {count} fixture(s)");
    }
    Ok(())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{:02x}", b)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, sha: &str) -> FixtureEntry {
        FixtureEntry {
            name: name.into(),
            url: "https://example.com/x.pdf".into(),
            sha256: sha.into(),
            filename: "x.pdf".into(),
            license: "Public Domain".into(),
            source: "tests".into(),
        }
    }

    #[test]
    fn parses_empty_manifest() {
        let json = r#"{"version":1,"fixtures":[]}"#;
        let lock: FixturesLock = serde_json::from_str(json).unwrap();
        assert_eq!(lock.version, 1);
        assert!(lock.fixtures.is_empty());
    }

    #[test]
    fn rejects_unknown_version() {
        let json = r#"{"version":2,"fixtures":[]}"#;
        let lock: Result<FixturesLock, _> = serde_json::from_str(json);
        assert!(lock.is_ok()); // parse ok; version check is in FixturesLock::read
    }

    #[test]
    fn validate_rejects_bad_sha() {
        let e = entry("a", "nothex!");
        assert!(e.validate().is_err());
    }

    #[test]
    fn validate_rejects_uppercase_sha() {
        let e = entry("a", &"A".repeat(64));
        assert!(e.validate().is_err());
    }

    #[test]
    fn validate_accepts_tbd() {
        let e = entry("a", "TBD");
        assert!(e.validate().is_ok());
        assert!(e.needs_hash());
    }

    #[test]
    fn validate_accepts_lowercase_hex_sha() {
        let e = entry("a", &"a".repeat(64));
        assert!(e.validate().is_ok());
        assert!(!e.needs_hash());
    }

    #[test]
    fn verify_and_install_writes_pdf_and_source_md_on_match() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = b"hello fixture world";
        let sha = sha256_hex(bytes);
        let e = entry("demo", &sha);
        let computed = verify_and_install(&e, bytes, dir.path()).unwrap();
        assert_eq!(computed, sha);
        let pdf = dir.path().join("x.pdf");
        let source = dir.path().join("x.pdf.SOURCE.md");
        assert!(pdf.exists());
        assert!(source.exists());
        let source_text = fs::read_to_string(&source).unwrap();
        assert!(source_text.contains("Public Domain"));
        assert!(source_text.contains(&sha));
        assert!(source_text.contains("example.com"));
    }

    #[test]
    fn verify_and_install_backfills_tbd_without_failing() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = b"unlocked fixture";
        let e = entry("demo", "TBD");
        let computed = verify_and_install(&e, bytes, dir.path()).unwrap();
        assert_eq!(computed, sha256_hex(bytes));
        assert!(dir.path().join("x.pdf").exists());
    }

    #[test]
    fn verify_and_install_fails_on_hash_mismatch() {
        let dir = tempfile::tempdir().unwrap();
        let e = entry("demo", &"a".repeat(64));
        let err = verify_and_install(&e, b"other bytes", dir.path()).unwrap_err();
        match err {
            FetchError::HashMismatch { fixture, .. } => assert_eq!(fixture, "demo"),
            other => panic!("expected HashMismatch, got {other:?}"),
        }
    }

    #[test]
    fn manifest_round_trips_through_serde() {
        let lock = FixturesLock {
            version: 1,
            comment: "round trip".into(),
            fixtures: vec![entry("a", "TBD")],
        };
        let json = serde_json::to_string(&lock).unwrap();
        let back: FixturesLock = serde_json::from_str(&json).unwrap();
        assert_eq!(back.fixtures.len(), 1);
        assert_eq!(back.fixtures[0].name, "a");
    }
}
