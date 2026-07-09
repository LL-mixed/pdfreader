use chrono::{DateTime, Utc};
use pdfreader_core::types::{Color, DocumentId, FontScale, PageNumber, Theme, ZoomLevel};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadingSettings {
    pub page: PageNumber,
    pub zoom: ZoomLevel,
    pub theme: Theme,
    pub background: Color,
    pub font_family: Option<String>,
    #[serde(default)]
    pub pdf_font_family: Option<String>,
    /// Foreground (ink) colour for the rendered page — when set, black-body
    /// text is remapped to this colour at render time (e.g. white text on a
    /// dark background). `None` keeps the native black ink. `#[serde(default)]`
    /// so legacy settings files missing the field parse to `None`.
    #[serde(default)]
    pub foreground: Option<Color>,
    pub ui_font_scale: FontScale,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentSettingsV1 {
    pub schema_version: u32,
    pub document_id: DocumentId,
    pub path_hint: Option<PathBuf>,
    pub reading: ReadingSettings,
    pub updated_at: DateTime<Utc>,
}

impl DocumentSettingsV1 {
    pub const SCHEMA_VERSION: u32 = 1;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_version_is_one() {
        assert_eq!(DocumentSettingsV1::SCHEMA_VERSION, 1);
    }

    #[test]
    fn reading_settings_roundtrips() {
        let settings = ReadingSettings {
            page: PageNumber::new(41),
            zoom: ZoomLevel::new(1.25),
            theme: Theme::Dark,
            background: Color::new("#111111".to_string()),
            font_family: Some("Inter".to_string()),
            pdf_font_family: None,
            foreground: Some(Color::new("#EEEEEE".to_string())),
            ui_font_scale: FontScale::new(1.0),
        };
        let json = serde_json::to_string(&settings).unwrap();
        let parsed: ReadingSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(settings, parsed);
    }

    #[test]
    fn reading_settings_pdf_font_family_roundtrips() {
        let settings = ReadingSettings {
            page: PageNumber::new(1),
            zoom: ZoomLevel::new(1.0),
            theme: Theme::Light,
            background: Color::new("#FFFFFF".to_string()),
            font_family: None,
            pdf_font_family: Some("Noto Sans".to_string()),
            foreground: None,
            ui_font_scale: FontScale::new(1.0),
        };
        let json = serde_json::to_string(&settings).unwrap();
        let parsed: ReadingSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.pdf_font_family.as_deref(), Some("Noto Sans"));
    }

    #[test]
    fn reading_settings_defaults_pdf_font_family_when_missing() {
        // Legacy JSON written before pdf_font_family existed must still parse,
        // yielding None (serde `default`).
        let json = r##"{
            "page": 1,
            "zoom": 1.0,
            "theme": "light",
            "background": "#FFFFFF",
            "font_family": null,
            "ui_font_scale": 1.0
        }"##;
        let parsed: ReadingSettings = serde_json::from_str(json).unwrap();
        assert!(parsed.pdf_font_family.is_none());
    }

    #[test]
    fn reading_settings_defaults_foreground_when_missing() {
        // Legacy JSON written before foreground existed must still parse,
        // yielding None (serde `default`).
        let json = r##"{
            "page": 1,
            "zoom": 1.0,
            "theme": "dark",
            "background": "#111111",
            "font_family": null,
            "pdf_font_family": null,
            "ui_font_scale": 1.0
        }"##;
        let parsed: ReadingSettings = serde_json::from_str(json).unwrap();
        assert!(parsed.foreground.is_none());
    }
}
