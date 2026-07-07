//! Rotating diagnostic log writer for `~/.pdfreader/logs/`.
//!
//! Contract (`design.md:391`, `CLAUDE.md`): single active file capped at
//! `MAX_FILE_BYTES` (5 MB), at most `MAX_FILES` archived rotations, archived
//! files older than `RETENTION_DAYS` (14) are deleted. Per-line writes are
//! atomic (append + `flush`).

use std::fs::OpenOptions;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use crate::paths::StorePaths;

const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;
const MAX_FILES: usize = 5;
const RETENTION_DAYS: i64 = 14;
const ACTIVE_NAME: &str = "pdfreader.log";

/// Rotating log writer scoped to a [`StorePaths`] logs directory.
pub struct Logger {
    logs_dir: PathBuf,
    max_bytes: u64,
    max_files: usize,
    retention_days: i64,
}

/// Severity for a log line.
#[derive(Debug, Clone, Copy)]
pub enum Level {
    Info,
    Warn,
    Error,
}

impl Level {
    fn as_str(self) -> &'static str {
        match self {
            Level::Info => "INFO",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LogError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

impl Logger {
    /// Construct a logger bound to `paths.logs_dir()`. Defaults to the
    /// design-mandated limits (5 MB, 5 files, 14 days).
    pub fn new(paths: &StorePaths) -> Self {
        Self {
            logs_dir: paths.logs_dir(),
            max_bytes: MAX_FILE_BYTES,
            max_files: MAX_FILES,
            retention_days: RETENTION_DAYS,
        }
    }

    /// Override limits. Used by tests to exercise rotation without writing 5 MB.
    #[cfg(test)]
    fn with_limits(mut self, max_bytes: u64, max_files: usize, retention_days: i64) -> Self {
        self.max_bytes = max_bytes;
        self.max_files = max_files;
        self.retention_days = retention_days;
        self
    }

    /// Append one structured line. Rotates if the active file would exceed the
    /// cap; prunes archived files older than retention while iterating.
    pub fn log(&self, level: Level, message: &str) -> Result<(), LogError> {
        std::fs::create_dir_all(&self.logs_dir)?;
        let active = self.logs_dir.join(ACTIVE_NAME);
        let line = format!(
            "{} {} {}\n",
            chrono::Utc::now().to_rfc3339(),
            level.as_str(),
            message
        );
        let line_bytes = line.as_bytes();

        if let Ok(metadata) = std::fs::metadata(&active) {
            if metadata.len() + line_bytes.len() as u64 > self.max_bytes {
                self.rotate()?;
            }
        }
        self.purge_expired()?;

        let file = OpenOptions::new().create(true).append(true).open(&active)?;
        let mut writer = BufWriter::new(file);
        writer.write_all(line_bytes)?;
        writer.flush()?;
        Ok(())
    }

    /// Shift `pdfreader.log` → `.1`, `.1` → `.2`, ...; drop files beyond
    /// `max_files`. Best-effort: rotation errors propagate, individual stale
    /// file removals are tolerated.
    fn rotate(&self) -> Result<(), LogError> {
        let active = self.logs_dir.join(ACTIVE_NAME);
        // Drop the oldest slot so rename(target) doesn't overwrite.
        let oldest = self
            .logs_dir
            .join(format!("{}.{}", ACTIVE_NAME, self.max_files));
        if oldest.exists() {
            let _ = std::fs::remove_file(&oldest);
        }
        // Shift from max_files-1 down to 1.
        for slot in (1..self.max_files).rev() {
            let from = self.logs_dir.join(format!("{}.{}", ACTIVE_NAME, slot));
            let to = self.logs_dir.join(format!("{}.{}", ACTIVE_NAME, slot + 1));
            if from.exists() {
                std::fs::rename(&from, &to)?;
            }
        }
        // active -> .1
        if active.exists() {
            std::fs::rename(&active, self.logs_dir.join(format!("{}.1", ACTIVE_NAME)))?;
        }
        Ok(())
    }

    /// Delete archived rotations whose modified time is older than
    /// `retention_days` from now. The active file is never purged here.
    fn purge_expired(&self) -> Result<(), LogError> {
        let now = chrono::Utc::now();
        let cutoff = now - chrono::Duration::days(self.retention_days);
        let entries = match std::fs::read_dir(&self.logs_dir) {
            Ok(e) => e,
            Err(_) => return Ok(()),
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !is_archive(&path) {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                if let Ok(mtime) = meta.modified() {
                    let mtime_utc: chrono::DateTime<chrono::Utc> = mtime.into();
                    if mtime_utc < cutoff {
                        let _ = std::fs::remove_file(&path);
                    }
                }
            }
        }
        Ok(())
    }
}

fn is_archive(path: &Path) -> bool {
    let name = match path.file_name().and_then(|n| n.to_str()) {
        Some(n) => n,
        None => return false,
    };
    name.starts_with("pdfreader.log.") && name[ACTIVE_NAME.len() + 1..].parse::<usize>().is_ok()
}

#[cfg(test)]
mod tests {
    use std::fs::File;

    use super::*;
    use std::io::Read;

    fn scratch() -> (std::path::PathBuf, StorePaths) {
        let dir = std::env::temp_dir().join(format!(
            "pdfreader-log-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let paths = StorePaths::new(dir.clone());
        paths.ensure_dirs().unwrap();
        (dir, paths)
    }

    #[test]
    fn appends_lines_to_active_file() {
        let (dir, paths) = scratch();
        let logger = Logger::new(&paths);
        logger.log(Level::Info, "first").unwrap();
        logger.log(Level::Warn, "second").unwrap();
        let mut content = String::new();
        File::open(paths.logs_dir().join(ACTIVE_NAME))
            .unwrap()
            .read_to_string(&mut content)
            .unwrap();
        assert!(content.contains("INFO first"));
        assert!(content.contains("WARN second"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotates_when_capacity_exceeded() {
        let (dir, paths) = scratch();
        // 24-byte lines, 50-byte cap: each line overflows alone, force rotation.
        let logger = Logger::new(&paths).with_limits(50, 3, 14);
        for i in 0..8 {
            logger
                .log(Level::Error, &format!("line-number-{i}"))
                .unwrap();
        }
        assert!(
            paths.logs_dir().join(ACTIVE_NAME).exists(),
            "active recreated"
        );
        assert!(
            paths.logs_dir().join("pdfreader.log.1").exists(),
            "first archive present"
        );
        assert!(
            paths.logs_dir().join("pdfreader.log.2").exists(),
            "second archive present"
        );
        assert!(
            paths.logs_dir().join("pdfreader.log.3").exists(),
            "third archive present"
        );
        assert!(
            !paths.logs_dir().join("pdfreader.log.4").exists(),
            "max_files=3 drops the fourth slot"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn purges_archives_older_than_retention() {
        let (dir, paths) = scratch();
        let logger = Logger::new(&paths).with_limits(u64::MAX, 5, 14);
        // Plant an archived file with an old mtime (30 days ago).
        let old = paths.logs_dir().join("pdfreader.log.1");
        std::fs::write(&old, b"stale\n").unwrap();
        let stale = chrono::Utc::now() - chrono::Duration::days(30);
        let stale_time: std::time::SystemTime = stale.into();
        let file = std::fs::OpenOptions::new().write(true).open(&old).unwrap();
        let times = std::fs::FileTimes::new().set_modified(stale_time);
        file.set_times(times).unwrap();
        drop(file);
        logger.log(Level::Info, "trigger purge").unwrap();
        assert!(!old.exists(), "expired archive removed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn preserves_active_file_regardless_of_age() {
        let (dir, paths) = scratch();
        let logger = Logger::new(&paths).with_limits(u64::MAX, 5, 0);
        logger.log(Level::Info, "fresh").unwrap();
        // retention_days=0 should still never purge the active file.
        logger.log(Level::Info, "again").unwrap();
        let active = paths.logs_dir().join(ACTIVE_NAME);
        assert!(active.exists());
        let mut content = String::new();
        File::open(&active)
            .unwrap()
            .read_to_string(&mut content)
            .unwrap();
        assert!(content.contains("again"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn is_archive_recognizes_slots() {
        assert!(is_archive(Path::new("pdfreader.log.1")));
        assert!(is_archive(Path::new("pdfreader.log.9")));
        assert!(!is_archive(Path::new("pdfreader.log")));
        assert!(!is_archive(Path::new("pdfreader.log.tmp")));
        assert!(!is_archive(Path::new("other.log.1")));
    }
}
