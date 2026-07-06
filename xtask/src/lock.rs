//! Lock file types and reader for `xtask/pdfium-lock.json`.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfiumLock {
    pub version: String,
    pub source: String,
    pub license: String,
    pub notice_url: String,
    pub platforms: HashMap<String, PlatformEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformEntry {
    pub url: String,
    pub sha256: String,
}

impl PdfiumLock {
    pub fn read(workspace_root: &Path) -> Result<Self, String> {
        let path = workspace_root.join("xtask").join("pdfium-lock.json");
        let text = fs::read_to_string(&path)
            .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
        serde_json::from_str(&text)
            .map_err(|err| format!("failed to parse {}: {err}", path.display()))
    }

    pub fn write(&self, workspace_root: &Path) -> Result<(), String> {
        let path = workspace_root.join("xtask").join("pdfium-lock.json");
        let text = serde_json::to_string_pretty(self)
            .map_err(|err| format!("failed to serialize lock: {err}"))?;
        fs::write(&path, text).map_err(|err| format!("failed to write {}: {err}", path.display()))
    }
}
