//! Per-document settings persistence.
//!
//! `save` writes via temp-file + `fsync` + atomic rename so a crash mid-write
//! can never leave a truncated settings file (`design.md:387`). `load` reads
//! it back. The caller is responsible for creating the directories ahead of
//! time via [`crate::paths::StorePaths::ensure_dirs`].

use std::fs::File;
use std::path::Path;

use pdfreader_core::error::{Error, Result};
use pdfreader_core::types::DocumentId;
use serde_json::Value;

use crate::migrate;
use crate::paths::StorePaths;
use crate::schema::DocumentSettingsV1;

/// Load the settings file for `id`. Returns [`Error::SettingsReadFailed`] when
/// the file is missing or cannot be parsed.
pub fn load(paths: &StorePaths, id: &DocumentId) -> Result<DocumentSettingsV1> {
    let target = paths.document_path(id);
    let bytes = std::fs::read(&target).map_err(|err| Error::SettingsReadFailed {
        reason: format!("{}: {err}", target.display()),
    })?;
    let raw: Value = serde_json::from_slice(&bytes).map_err(|err| Error::SettingsReadFailed {
        reason: format!("{}: {err}", target.display()),
    })?;
    migrate::migrate(raw).map_err(|err| Error::SettingsReadFailed {
        reason: format!("{}: {err}", target.display()),
    })
}

/// Atomically persist `settings`.
///
/// Writes to a sibling temp file, fsyncs, then renames over the target. If any
/// step fails the temp file is removed and [`Error::SettingsWriteFailed`] is
/// returned; the existing settings file (if any) is left untouched.
pub fn save(paths: &StorePaths, settings: &DocumentSettingsV1) -> Result<()> {
    let target = paths.document_path(&settings.document_id);
    write_atomic(&target, |writer| {
        serde_json::to_writer_pretty(writer, settings).map_err(std::io::Error::other)
    })
}

fn write_atomic<F>(target: &Path, write_fn: F) -> Result<()>
where
    F: FnOnce(&mut File) -> std::io::Result<()>,
{
    let dir = target.parent().ok_or_else(|| Error::SettingsWriteFailed {
        reason: format!("{}: target has no parent dir", target.display()),
    })?;
    let tmp = dir.join(format!(
        "{}.{}.tmp",
        target
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        std::process::id()
    ));

    let result = perform_atomic_write(&tmp, target, write_fn);
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

fn perform_atomic_write<F>(tmp: &Path, target: &Path, write_fn: F) -> Result<()>
where
    F: FnOnce(&mut File) -> std::io::Result<()>,
{
    let mut file = File::create(tmp).map_err(|err| SettingsWriteFailed::with_path(tmp, err))?;
    write_fn(&mut file).map_err(|err| SettingsWriteFailed::with_path(tmp, err))?;
    file.sync_all()
        .map_err(|err| SettingsWriteFailed::with_path(tmp, err))?;
    drop(file);
    std::fs::rename(tmp, target).map_err(|err| SettingsWriteFailed::with_path(target, err))
}

/// Convenience for building an [`Error::SettingsWriteFailed`].
struct SettingsWriteFailed;

impl SettingsWriteFailed {
    fn with_path(path: &Path, err: std::io::Error) -> Error {
        Error::SettingsWriteFailed {
            reason: format!("{}: {err}", path.display()),
        }
    }
}

/// Atomically migrate a settings file from one document id to another.
///
/// If `src` exists and `dst` does not, the file is loaded, its
/// `document_id` updated to `to`, and atomically written to the new path;
/// the old file is then removed. This is used when the stable content hash
/// becomes available and the transient id-based settings file must move to
/// the stable id (`design.md:260`).
///
/// If both `src` and `dst` exist, the settings with the newer `updated_at`
/// wins and the other is discarded (`design.md:349`). The winning content is
/// written with the destination document id and the current time, then the
/// source file is removed.
pub fn migrate_document_id(paths: &StorePaths, from: &DocumentId, to: &DocumentId) -> Result<()> {
    let src = paths.document_path(from);
    let dst = paths.document_path(to);
    if !src.exists() {
        return Ok(());
    }
    if !dst.exists() {
        let mut settings: DocumentSettingsV1 = load(paths, from)?;
        settings.document_id = to.clone();
        settings.updated_at = chrono::Utc::now();
        save(paths, &settings)?;
        std::fs::remove_file(&src).map_err(|err| Error::SettingsWriteFailed {
            reason: format!("{}: {err}", src.display()),
        })?;
        return Ok(());
    }
    // Both exist: keep the newer settings (design.md:349).
    let src_settings = load(paths, from)?;
    let dst_settings = load(paths, to)?;
    if src_settings.updated_at > dst_settings.updated_at {
        let mut settings = src_settings;
        settings.document_id = to.clone();
        settings.updated_at = chrono::Utc::now();
        save(paths, &settings)?;
    }
    std::fs::remove_file(&src).map_err(|err| Error::SettingsWriteFailed {
        reason: format!("{}: {err}", src.display()),
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::ReadingSettings;
    use chrono::Utc;
    use pdfreader_core::types::{Color, DocumentId, FontScale, PageNumber, Theme, ZoomLevel};
    use std::path::PathBuf;

    fn sample_settings(id: &str, page: usize) -> DocumentSettingsV1 {
        DocumentSettingsV1 {
            schema_version: DocumentSettingsV1::SCHEMA_VERSION,
            document_id: DocumentId::new(id.to_string()),
            path_hint: Some(PathBuf::from("/tmp/sample.pdf")),
            reading: ReadingSettings {
                page: PageNumber::new(page),
                zoom: ZoomLevel::new(1.5),
                theme: Theme::Dark,
                background: Color::new("#101010".to_string()),
                font_family: Some("Inter".to_string()),
                pdf_font_family: None,
                foreground: None,
                ui_font_scale: FontScale::new(1.1),
            },
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn migrate_document_id_moves_settings_file() {
        let tmp = std::env::temp_dir().join(format!(
            "pdfreader-settings-migrate-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let paths = StorePaths::new(tmp.clone());
        paths.ensure_dirs().unwrap();

        let from = DocumentId::new("from".to_string());
        let to = DocumentId::new("to".to_string());
        let settings = sample_settings("from", 1);
        save(&paths, &settings).unwrap();
        assert!(paths.document_path(&from).exists());

        migrate_document_id(&paths, &from, &to).unwrap();
        assert!(!paths.document_path(&from).exists());
        assert!(paths.document_path(&to).exists());

        let loaded = load(&paths, &to).unwrap();
        assert_eq!(loaded.document_id.to_string(), "to");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn migrate_document_id_keeps_destination_when_source_is_older() {
        let tmp = std::env::temp_dir().join(format!(
            "pdfreader-settings-migrate-older-{}-{}-",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let paths = StorePaths::new(tmp.clone());
        paths.ensure_dirs().unwrap();

        let from = DocumentId::new("from".to_string());
        let to = DocumentId::new("to".to_string());

        let mut older = sample_settings("from", 1);
        older.updated_at = Utc::now() - chrono::Duration::days(1);
        save(&paths, &older).unwrap();

        let mut newer = sample_settings("to", 2);
        newer.updated_at = Utc::now();
        save(&paths, &newer).unwrap();

        migrate_document_id(&paths, &from, &to).unwrap();
        let loaded = load(&paths, &to).unwrap();
        assert_eq!(loaded.reading.page, PageNumber::new(2));
        assert!(!paths.document_path(&from).exists());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn migrate_document_id_overwrites_destination_when_source_is_newer() {
        let tmp = std::env::temp_dir().join(format!(
            "pdfreader-settings-migrate-newer-{}-{}-",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let paths = StorePaths::new(tmp.clone());
        paths.ensure_dirs().unwrap();

        let from = DocumentId::new("from".to_string());
        let to = DocumentId::new("to".to_string());

        let mut older = sample_settings("to", 2);
        older.updated_at = Utc::now() - chrono::Duration::days(1);
        save(&paths, &older).unwrap();

        let mut newer = sample_settings("from", 1);
        newer.updated_at = Utc::now();
        save(&paths, &newer).unwrap();

        migrate_document_id(&paths, &from, &to).unwrap();
        let loaded = load(&paths, &to).unwrap();
        assert_eq!(loaded.reading.page, PageNumber::new(1));
        assert_eq!(loaded.document_id.to_string(), "to");
        assert!(!paths.document_path(&from).exists());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn save_then_load_roundtrips() {
        let tmp = std::env::temp_dir().join(format!(
            "pdfreader-settings-rt-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let paths = StorePaths::new(tmp.clone());
        paths.ensure_dirs().unwrap();

        let settings = sample_settings("doc-rt", 42);
        save(&paths, &settings).unwrap();

        let loaded = load(&paths, &DocumentId::new("doc-rt".to_string())).unwrap();
        assert_eq!(loaded.document_id, settings.document_id);
        assert_eq!(loaded.reading.page, PageNumber::new(42));
        assert_eq!(loaded.reading.zoom, ZoomLevel::new(1.5));
        assert_eq!(loaded.reading.theme, Theme::Dark);
        assert_eq!(loaded.schema_version, 1);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn load_missing_file_returns_settings_read_failed() {
        let tmp = std::env::temp_dir().join(format!(
            "pdfreader-settings-missing-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let paths = StorePaths::new(tmp.clone());
        // Note: directories intentionally NOT created.
        match load(&paths, &DocumentId::new("nope".to_string())) {
            Err(Error::SettingsReadFailed { .. }) => {}
            other => panic!("expected SettingsReadFailed, got {other:?}"),
        }
    }

    #[test]
    fn save_without_target_directory_returns_write_failed() {
        let tmp = std::env::temp_dir().join(format!(
            "pdfreader-settings-nodir-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let paths = StorePaths::new(tmp.clone());
        // Directories intentionally NOT created, so the temp file cannot be
        // created in the documents dir.
        let settings = sample_settings("doc-nodir", 1);
        match save(&paths, &settings) {
            Err(Error::SettingsWriteFailed { .. }) => {}
            other => panic!("expected SettingsWriteFailed, got {other:?}"),
        }
    }

    #[test]
    fn load_migrates_legacy_settings_without_schema_version() {
        let tmp = std::env::temp_dir().join(format!(
            "pdfreader-settings-legacy-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let paths = StorePaths::new(tmp.clone());
        paths.ensure_dirs().unwrap();

        let id = DocumentId::new("legacy".to_string());
        let legacy = serde_json::json!({
            "document_id": "legacy",
            "path_hint": null,
            "reading": {
                "page": 7,
                "zoom": 1.25,
                "theme": "dark",
                "background": "#101010",
                "font_family": "Inter",
                "ui_font_scale": 1.1
            },
            "updated_at": "2026-07-06T00:00:00Z"
        });
        std::fs::write(paths.document_path(&id), legacy.to_string()).unwrap();

        let loaded = load(&paths, &id).unwrap();
        assert_eq!(loaded.schema_version, DocumentSettingsV1::SCHEMA_VERSION);
        assert_eq!(loaded.reading.page, PageNumber::new(7));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
