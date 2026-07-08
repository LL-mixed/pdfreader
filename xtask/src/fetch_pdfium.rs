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

/// Per-platform install dir. The host and a cross target (e.g. android) share
/// the same PDFium version but ship different binaries, so they must extract
/// into separate directories to avoid clobbering each other.
pub fn install_root_for(workspace_root: &Path, version: &str, lock_key: &str) -> PathBuf {
    install_root(workspace_root, version).join(lock_key)
}

/// Fetch the host's PDFium binary and return the directory containing the
/// dynamic library. The directory is suitable for `PDFIUM_DYNAMIC_LIB_PATH`.
pub fn fetch_host(lock: &mut PdfiumLock, workspace_root: &Path) -> Result<PathBuf, FetchError> {
    let host = HostPlatform::detect().ok_or_else(|| {
        FetchError::LockFile("no pdfium binary registered for the host platform".into())
    })?;
    let entry = lock
        .platforms
        .get_mut(host.lock_key())
        .ok_or_else(|| {
            FetchError::LockFile(format!("platform {} not in lock file", host.lock_key()))
        })?
        .clone();

    let install_dir = install_root_for(workspace_root, &lock.version, host.lock_key());
    fetch_into(lock, workspace_root, host, &entry, &install_dir)
}

/// Fetch PDFium for an explicit cross target identified by its lock key
/// (e.g. `"android-arm64"`), returning the directory containing the extracted
/// dynamic library. Used to stage `libpdfium.so` into the Android jniLibs
/// before `cargo tauri android build`. Unlike [`fetch_host`], the target is
/// specified rather than detected from the running host.
pub fn fetch_for_target(
    lock: &mut PdfiumLock,
    workspace_root: &Path,
    lock_key: &str,
) -> Result<PathBuf, FetchError> {
    let target = HostPlatform::from_lock_key(lock_key)
        .ok_or_else(|| FetchError::LockFile(format!("unknown pdfium target '{lock_key}'")))?;
    let entry = lock
        .platforms
        .get_mut(lock_key)
        .ok_or_else(|| FetchError::LockFile(format!("platform {lock_key} not in lock file")))?
        .clone();

    let install_dir = install_root_for(workspace_root, &lock.version, lock_key);
    fetch_into(lock, workspace_root, target, &entry, &install_dir)
}

/// Shared download + verify + extract logic for both host and cross targets.
fn fetch_into(
    lock: &mut PdfiumLock,
    workspace_root: &Path,
    platform: HostPlatform,
    entry: &crate::lock::PlatformEntry,
    install_dir: &Path,
) -> Result<PathBuf, FetchError> {
    let sentinel = install_dir.join(".installed");
    if sentinel.exists() {
        return find_library_dir(install_dir, &platform);
    }

    eprintln!(
        "fetch-pdfium: downloading {} from {}",
        platform.lock_key(),
        entry.url
    );
    let bytes = download(&entry.url)?;
    let actual = sha256_hex(&bytes);

    if entry.sha256 == "TBD" {
        eprintln!("fetch-pdfium: sha256 was TBD; recording {actual}. Re-run to verify.");
        // Re-fetch the live entry to mutate it (the caller passed a clone).
        if let Some(live) = lock.platforms.get_mut(platform.lock_key()) {
            live.sha256 = actual.clone();
        }
        lock.write(workspace_root).map_err(FetchError::LockFile)?;
    } else if entry.sha256 != actual {
        return Err(FetchError::HashMismatch {
            expected: entry.sha256.clone(),
            actual,
        });
    }

    fs::remove_dir_all(install_dir).ok();
    fs::create_dir_all(install_dir)?;
    extract_tgz(&bytes, install_dir)?;

    let lib_dir = find_library_dir(install_dir, &platform)?;
    fs::write(&sentinel, &actual)?;
    eprintln!("fetch-pdfium: installed to {}", lib_dir.display());
    Ok(lib_dir)
}

fn find_library_dir(install_dir: &Path, host: &HostPlatform) -> Result<PathBuf, FetchError> {
    if let Some(dir) = find_dir_with_library(install_dir, host) {
        return Ok(dir);
    }
    Err(FetchError::ArchiveMissingLibrary)
}

fn find_dir_with_library(dir: &Path, host: &HostPlatform) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_dir_with_library(&path, host) {
                return Some(found);
            }
        } else if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            if host.matches_library_name(name) {
                return path.parent().map(Path::to_path_buf);
            }
        }
    }
    None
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
