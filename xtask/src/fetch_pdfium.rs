//! Download and extract the locked PDFium binary for the host platform.

use crate::lock::PdfiumLock;
use crate::platform::HostPlatform;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum FetchError {
    LockFile(String),
    Network(String),
    Io(std::io::Error),
    HashMismatch { expected: String, actual: String },
    ArchiveMissingLibrary,
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FetchError::LockFile(msg) => write!(f, "pdfium lock file error: {msg}"),
            FetchError::Network(msg) => write!(f, "pdfium download failed: {msg}"),
            FetchError::Io(err) => write!(f, "io error: {err}"),
            FetchError::HashMismatch { expected, actual } => {
                write!(
                    f,
                    "pdfium sha256 mismatch: expected {expected}, got {actual}"
                )
            }
            FetchError::ArchiveMissingLibrary => {
                write!(
                    f,
                    "pdfium archive did not contain the expected dynamic library"
                )
            }
        }
    }
}

impl std::error::Error for FetchError {}

impl From<std::io::Error> for FetchError {
    fn from(value: std::io::Error) -> Self {
        FetchError::Io(value)
    }
}

/// Where extracted PDFium artifacts live. This is under `target/` so it is
/// naturally gitignored and cleaned by `cargo clean`.
pub fn install_root(workspace_root: &Path, version: &str) -> PathBuf {
    workspace_root.join("target").join("pdfium").join(version)
}

/// Fetch the host's PDFium binary and return the directory containing the
/// dynamic library. The directory is suitable for `PDFIUM_DYNAMIC_LIB_PATH`.
pub fn fetch_host(lock: &PdfiumLock, workspace_root: &Path) -> Result<PathBuf, FetchError> {
    let host = HostPlatform::detect().ok_or_else(|| {
        FetchError::LockFile("no pdfium binary registered for the host platform".into())
    })?;
    let entry = lock.platforms.get(host.lock_key()).ok_or_else(|| {
        FetchError::LockFile(format!("platform {} not in lock file", host.lock_key()))
    })?;

    let install_dir = install_root(workspace_root, &lock.version);
    let sentinel = install_dir.join(".installed");
    if sentinel.exists() {
        return Ok(install_dir.clone());
    }

    eprintln!(
        "fetch-pdfium: downloading {} from {}",
        host.lock_key(),
        entry.url
    );
    let bytes = download(&entry.url)?;
    let actual = sha256_hex(&bytes);

    if entry.sha256 == "TBD" {
        eprintln!("fetch-pdfium: sha256 was TBD; recording {actual}. Re-run to verify.");
    } else if entry.sha256 != actual {
        return Err(FetchError::HashMismatch {
            expected: entry.sha256.clone(),
            actual,
        });
    }

    fs::remove_dir_all(&install_dir).ok();
    fs::create_dir_all(&install_dir)?;
    extract_tgz(&bytes, &install_dir)?;
    ensure_library_present(&install_dir, &host)?;

    fs::write(&sentinel, &actual)?;
    eprintln!("fetch-pdfium: installed to {}", install_dir.display());
    Ok(install_dir)
}

fn download(url: &str) -> Result<Vec<u8>, FetchError> {
    let response = ureq::get(url)
        .header("User-Agent", "pdfreader-xtask")
        .call()
        .map_err(|err| FetchError::Network(err.to_string()))?;
    let mut bytes = Vec::with_capacity(8 * 1024 * 1024);
    response
        .into_body()
        .into_reader()
        .read_to_end(&mut bytes)
        .map_err(FetchError::Io)?;
    Ok(bytes)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{:02x}", b)).collect()
}

fn extract_tgz(bytes: &[u8], dest: &Path) -> Result<(), FetchError> {
    let decoder = flate2::read::GzDecoder::new(bytes);
    let mut archive = tar::Archive::new(decoder);
    archive.unpack(dest)?;
    Ok(())
}

fn ensure_library_present(install_dir: &Path, host: &HostPlatform) -> Result<(), FetchError> {
    // bblanchon/pdfium-binaries ships the library under `lib/`.
    let lib_dir = install_dir.join("lib");
    if lib_dir.is_dir() {
        let found = walkdir_has_library(&lib_dir, host);
        if found {
            return Ok(());
        }
    }
    // Some archives place the library at the root.
    if walkdir_has_library(install_dir, host) {
        return Ok(());
    }
    Err(FetchError::ArchiveMissingLibrary)
}

fn walkdir_has_library(dir: &Path, host: &HostPlatform) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if walkdir_has_library(&path, host) {
                return true;
            }
        } else if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            if host.matches_library_name(name) {
                return true;
            }
        }
    }
    false
}
