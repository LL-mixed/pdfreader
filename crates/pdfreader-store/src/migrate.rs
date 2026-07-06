//! Settings schema migrations.
//!
//! Future schema changes must provide a migration step and test fixture
//! (`design.md:488`). This module is the migration entry point: it detects the
//! schema version in a raw JSON value and upgrades it to the current
//! [`DocumentSettingsV1`] shape. Today only v1 and a legacy (pre-versioned)
//! shape exist; the `UnknownSchemaVersion` arm reserves the path forward.

use serde_json::Value;

use crate::schema::DocumentSettingsV1;

/// Errors raised by [`migrate`].
#[derive(Debug, thiserror::Error)]
pub enum MigrationError {
    /// The document carries a `schema_version` from the future.
    #[error("unsupported schema version {0}; this build understands up to {1}")]
    UnknownSchemaVersion(u32, u32),

    /// The JSON does not match any known settings shape.
    #[error("settings JSON has an invalid shape: {0}")]
    InvalidShape(String),
}

/// Migrate raw settings JSON to the current [`DocumentSettingsV1`].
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
}
