//! Global `config.json`: schema version, default settings and the recent
//! document list (`design.md:357`). Used by the App Shell's start view
//! ("open recent") and as the fallback when a document has no per-PDF
//! settings yet.

use std::path::{Path, PathBuf};
use std::{collections::BTreeMap, fs};

use chrono::{DateTime, Utc};
use pdfreader_core::types::{Color, DocumentId, Theme};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::paths::StorePaths;

/// Maximum number of recent documents retained (`design.md:357` implies a
/// bounded list).
pub const MAX_RECENT: usize = 10;

/// Settings applied to a freshly opened document that has no per-PDF file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DefaultSettings {
    pub zoom: f64,
    pub theme: Theme,
    pub background: Color,
    #[serde(default)]
    pub foreground: Option<Color>,
    pub ui_font_scale: f64,
}

impl Default for DefaultSettings {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            theme: Theme::System,
            background: Color::new("#FFFFFF".to_string()),
            foreground: None,
            ui_font_scale: 1.0,
        }
    }
}

/// A recent-document entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentDocument {
    pub path: PathBuf,
    pub opened_at: DateTime<Utc>,
}

/// The full contents of `config.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GlobalConfig {
    pub schema_version: u32,
    #[serde(default)]
    pub defaults: DefaultSettings,
    #[serde(default)]
    pub recent: Vec<RecentDocument>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub document_ids: BTreeMap<String, DocumentId>,
}

impl Default for GlobalConfig {
    fn default() -> Self {
        Self {
            schema_version: 1,
            defaults: DefaultSettings::default(),
            recent: Vec::new(),
            document_ids: BTreeMap::new(),
        }
    }
}

impl GlobalConfig {
    /// Record (or re-record) `path` as the most recently opened document.
    /// Deduplicates by canonical path string and caps the list at
    /// [`MAX_RECENT`].
    pub fn touch_recent(&mut self, path: PathBuf, opened_at: DateTime<Utc>) {
        let key = path.to_string_lossy().into_owned();
        self.recent.retain(|r| r.path.to_string_lossy() != key);
        self.recent.insert(0, RecentDocument { path, opened_at });
        self.cap_recent();
    }

    fn cap_recent(&mut self) {
        if self.recent.len() > MAX_RECENT {
            self.recent.truncate(MAX_RECENT);
        }
    }
}

/// Load `config.json`, or return a fresh default if it is missing.
pub fn load(paths: &StorePaths) -> std::io::Result<GlobalConfig> {
    match fs::read(paths.config_path()) {
        Ok(bytes) => {
            let raw: Value = serde_json::from_slice(&bytes).map_err(io_err)?;
            crate::migrate::migrate_config(raw)
                .map_err(|err| std::io::Error::other(err.to_string()))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(GlobalConfig::default()),
        Err(err) => Err(err),
    }
}

/// Atomically persist `config` to `config.json` (temp file + rename).
pub fn save(paths: &StorePaths, config: &GlobalConfig) -> std::io::Result<()> {
    let target = paths.config_path();
    let dir = target
        .parent()
        .ok_or_else(|| std::io::Error::other(format!("{}: no parent dir", target.display())))?;
    let bytes = serde_json::to_vec_pretty(config).map_err(std::io::Error::other)?;
    atomic_write(&dir.join(".config.json.tmp"), &target, &bytes)
}

fn atomic_write(tmp: &Path, target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let result = (|| {
        fs::write(tmp, bytes)?;
        atomic_sync_and_rename(tmp, target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

fn atomic_sync_and_rename(tmp: &Path, target: &Path) -> std::io::Result<()> {
    use std::fs::OpenOptions;
    let file = OpenOptions::new().write(true).open(tmp)?;
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, target)
}

fn io_err(err: serde_json::Error) -> std::io::Error {
    std::io::Error::other(err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use std::collections::HashSet;

    fn unique_path_count(recent: &[RecentDocument]) -> usize {
        let mut set = HashSet::new();
        for r in recent {
            set.insert(r.path.to_string_lossy().into_owned());
        }
        set.len()
    }

    fn paths(tmp: &Path) -> StorePaths {
        StorePaths::new(tmp.to_path_buf())
    }

    #[test]
    fn defaults_roundtrip() {
        let mut cfg = GlobalConfig::default();
        assert!(cfg.recent.is_empty());
        cfg.defaults.theme = Theme::Dark;
        let json = serde_json::to_string(&cfg).unwrap();
        let back: GlobalConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.defaults.theme, Theme::Dark);
    }

    #[test]
    fn touch_recent_moves_to_front_and_deduplicates() {
        let mut cfg = GlobalConfig::default();
        let t0 = Utc.with_ymd_and_hms(2026, 7, 6, 0, 0, 0).unwrap();
        let t1 = Utc.with_ymd_and_hms(2026, 7, 6, 1, 0, 0).unwrap();
        cfg.touch_recent(PathBuf::from("/a.pdf"), t0);
        cfg.touch_recent(PathBuf::from("/b.pdf"), t0);
        cfg.touch_recent(PathBuf::from("/a.pdf"), t1);
        assert_eq!(cfg.recent.len(), 2);
        assert_eq!(unique_path_count(&cfg.recent), 2);
        assert_eq!(cfg.recent[0].path, PathBuf::from("/a.pdf"));
        assert_eq!(cfg.recent[1].path, PathBuf::from("/b.pdf"));
        assert_eq!(cfg.recent[0].opened_at, t1);
    }

    #[test]
    fn touch_recent_caps_at_max() {
        let mut cfg = GlobalConfig::default();
        let t = Utc.with_ymd_and_hms(2026, 7, 6, 0, 0, 0).unwrap();
        for i in 0..(MAX_RECENT + 5) {
            cfg.touch_recent(PathBuf::from(format!("/{i}.pdf")), t);
        }
        assert_eq!(cfg.recent.len(), MAX_RECENT);
        // Most recent first.
        assert_eq!(
            cfg.recent[0].path,
            PathBuf::from(format!("/{}.pdf", MAX_RECENT + 4))
        );
    }

    #[test]
    fn load_missing_returns_default() {
        let tmp = std::env::temp_dir().join(format!(
            "pdfreader-cfg-missing-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let p = paths(&tmp);
        let cfg = load(&p).unwrap();
        assert_eq!(cfg.schema_version, 1);
        assert!(cfg.recent.is_empty());
    }

    #[test]
    fn save_then_load_roundtrips() {
        let tmp = std::env::temp_dir().join(format!(
            "pdfreader-cfg-rt-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&tmp);
        let p = paths(&tmp);
        p.ensure_dirs().unwrap();

        let mut cfg = GlobalConfig::default();
        cfg.touch_recent(PathBuf::from("/tmp/x.pdf"), Utc::now());
        save(&p, &cfg).unwrap();
        let back = load(&p).unwrap();
        assert_eq!(back.recent.len(), 1);
        assert_eq!(back.recent[0].path, PathBuf::from("/tmp/x.pdf"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn load_migrates_legacy_config_without_schema_version() {
        let tmp = std::env::temp_dir().join(format!(
            "pdfreader-cfg-legacy-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&tmp);
        let p = paths(&tmp);
        p.ensure_dirs().unwrap();

        let legacy = serde_json::json!({
            "defaults": {
                "zoom": 1.5,
                "theme": "light",
                "background": "#FFFFFF",
                "ui_font_scale": 1.0
            },
            "recent": []
        });
        fs::write(p.config_path(), legacy.to_string()).unwrap();

        let cfg = load(&p).unwrap();
        assert_eq!(cfg.schema_version, 1);
        assert_eq!(cfg.defaults.zoom, 1.5);

        let _ = fs::remove_dir_all(&tmp);
    }
}
