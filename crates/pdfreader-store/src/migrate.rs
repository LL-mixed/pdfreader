//! Settings and config schema migrations.
//!
//! Future schema changes must provide a migration step and test fixture
//! (`design.md:488`). This module detects the schema version in a raw JSON
//! value and upgrades it to the current shape for both document settings and
//! global config.

use serde_json::Value;

use crate::config::GlobalConfig;
use crate::schema::DocumentSettingsV1;

/// Errors raised by migration functions.
#[derive(Debug, thiserror::Error)]
pub enum MigrationError {
    /// The document carries a `schema_version` from the future.
    #[error("unsupported schema version {0}; this build understands up to {1}")]
    UnknownSchemaVersion(u32, u32),

    /// The JSON does not match any known settings shape.
    #[error("settings JSON has an invalid shape: {0}")]
    InvalidShape(String),
}

/// Migrate raw document settings JSON to the current [`DocumentSettingsV1`].
///
/// - No `schema_version` field: treated as legacy (pre-versioned) and upgraded
///   by injecting the current version constant.
/// - `schema_version == 1`: parsed and returned as-is.
/// - `schema_version > 1`: returns [`MigrationError::UnknownSchemaVersion`].
pub fn migrate(raw: Value) -> Result<DocumentSettingsV1, MigrationError> {
    let version = raw
        .get("schema_version")
        .and_then(Value::as_u64)
        .map(|v| v as u32);

    match version {
        None => upgrade_legacy(raw),
        Some(DocumentSettingsV1::SCHEMA_VERSION) => {
            serde_json::from_value::<DocumentSettingsV1>(raw)
                .map_err(|err| MigrationError::InvalidShape(err.to_string()))
        }
        Some(other) => Err(MigrationError::UnknownSchemaVersion(
            other,
            DocumentSettingsV1::SCHEMA_VERSION,
        )),
    }
}

/// Legacy shape: identical to v1 but with no `schema_version` field. Injects
/// the current version and re-parses.
fn upgrade_legacy(mut raw: Value) -> Result<DocumentSettingsV1, MigrationError> {
    if raw.get("schema_version").is_none() {
        raw["schema_version"] = Value::from(DocumentSettingsV1::SCHEMA_VERSION);
    }
    serde_json::from_value::<DocumentSettingsV1>(raw)
        .map_err(|err| MigrationError::InvalidShape(err.to_string()))
}

/// Migrate raw global config JSON to the current [`GlobalConfig`].
///
/// - No `schema_version` field: treated as legacy and upgraded by injecting
///   the current version constant.
/// - `schema_version == 1`: parsed and returned as-is.
/// - `schema_version > 1`: returns [`MigrationError::UnknownSchemaVersion`].
pub fn migrate_config(raw: Value) -> Result<GlobalConfig, MigrationError> {
    let current_version = GlobalConfig::default().schema_version;

    let version = raw
        .get("schema_version")
        .and_then(Value::as_u64)
        .map(|v| v as u32);

    match version {
        None => {
            let mut raw = raw;
            if raw.get("schema_version").is_none() {
                raw["schema_version"] = Value::from(current_version);
            }
            serde_json::from_value::<GlobalConfig>(raw)
                .map_err(|err| MigrationError::InvalidShape(err.to_string()))
        }
        Some(v) if v == current_version => serde_json::from_value::<GlobalConfig>(raw)
            .map_err(|err| MigrationError::InvalidShape(err.to_string())),
        Some(other) => Err(MigrationError::UnknownSchemaVersion(other, current_version)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn current_schema_passes_through() {
        let raw = json!({
            "schema_version": 1,
            "document_id": "abc",
            "path_hint": "/tmp/x.pdf",
            "reading": {
                "page": 1,
                "zoom": 1.0,
                "theme": "system",
                "background": "#FFFFFF",
                "font_family": null,
                "ui_font_scale": 1.0
            },
            "updated_at": "2026-07-06T00:00:00Z"
        });
        let settings = migrate(raw).unwrap();
        assert_eq!(settings.schema_version, 1);
        assert_eq!(settings.document_id.to_string(), "abc");
    }

    #[test]
    fn legacy_without_version_is_upgraded() {
        let raw = json!({
            "document_id": "legacy",
            "path_hint": null,
            "reading": {
                "page": 5,
                "zoom": 1.25,
                "theme": "dark",
                "background": "#101010",
                "font_family": "Inter",
                "ui_font_scale": 1.1
            },
            "updated_at": "2026-07-06T00:00:00Z"
        });
        let settings = migrate(raw).unwrap();
        assert_eq!(settings.schema_version, 1);
        assert_eq!(settings.document_id.to_string(), "legacy");
    }

    #[test]
    fn unknown_future_version_is_rejected() {
        let raw = json!({ "schema_version": 99 });
        match migrate(raw) {
            Err(MigrationError::UnknownSchemaVersion(99, _)) => {}
            other => panic!("expected UnknownSchemaVersion, got {other:?}"),
        }
    }

    #[test]
    fn broken_shape_is_invalid() {
        let raw = json!({ "schema_version": 1, "document_id": "x" });
        match migrate(raw) {
            Err(MigrationError::InvalidShape(_)) => {}
            other => panic!("expected InvalidShape, got {other:?}"),
        }
    }

    #[test]
    fn config_current_schema_passes_through() {
        let raw = json!({
            "schema_version": 1,
            "defaults": {
                "zoom": 1.25,
                "theme": "dark",
                "background": "#000000",
                "ui_font_scale": 1.1
            },
            "recent": []
        });
        let cfg = migrate_config(raw).unwrap();
        assert_eq!(cfg.schema_version, 1);
        assert_eq!(cfg.defaults.zoom, 1.25);
    }

    #[test]
    fn config_legacy_without_version_is_upgraded() {
        let raw = json!({
            "defaults": {
                "zoom": 1.5,
                "theme": "light",
                "background": "#FFFFFF",
                "ui_font_scale": 1.0
            },
            "recent": []
        });
        let cfg = migrate_config(raw).unwrap();
        assert_eq!(cfg.schema_version, 1);
        assert_eq!(cfg.defaults.zoom, 1.5);
    }
}
