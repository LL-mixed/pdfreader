use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DocumentId(String);

impl DocumentId {
    pub fn new(id: String) -> Self {
        Self(id)
    }
}

impl From<String> for DocumentId {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

impl fmt::Display for DocumentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PageNumber(usize);

impl PageNumber {
    pub fn new(n: usize) -> Self {
        Self(n)
    }

    pub fn get(&self) -> usize {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ZoomLevel(f64);

impl ZoomLevel {
    pub fn new(value: f64) -> Self {
        assert!(
            value.is_finite() && value > 0.0,
            "zoom level must be positive and finite"
        );
        Self(value)
    }

    pub fn get(&self) -> f64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FontScale(f64);

impl FontScale {
    pub const MIN: f64 = 0.85;
    pub const MAX: f64 = 1.30;

    pub fn new(value: f64) -> Self {
        assert!(
            (Self::MIN..=Self::MAX).contains(&value),
            "font scale must be between {} and {}",
            Self::MIN,
            Self::MAX
        );
        Self(value)
    }

    pub fn get(&self) -> f64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Light,
    Dark,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Color(String);

impl Color {
    pub fn new(value: String) -> Self {
        assert!(Self::is_valid(&value), "color must be #RRGGBB hex");
        Self(value)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_valid(value: &str) -> bool {
        let bytes = value.as_bytes();
        bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(|b| b.is_ascii_hexdigit())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Location {
    pub page: PageNumber,
    pub x: f64,
    pub y: f64,
}

impl Location {
    pub fn new(page: PageNumber, x: f64, y: f64) -> Self {
        assert!(
            (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y),
            "normalized coordinates must be in [0,1]"
        );
        Self { page, x, y }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "zoom level must be positive and finite")]
    fn zoom_level_rejects_zero() {
        ZoomLevel::new(0.0);
    }

    #[test]
    #[should_panic(expected = "font scale must be between")]
    fn font_scale_rejects_out_of_range() {
        FontScale::new(2.0);
    }

    #[test]
    #[should_panic(expected = "color must be #RRGGBB hex")]
    fn color_rejects_invalid_hex() {
        Color::new("not-hex".to_string());
    }

    #[test]
    fn color_accepts_lowercase_hex() {
        let color = Color::new("#abcdef".to_string());
        assert_eq!(color.as_str(), "#abcdef");
    }

    #[test]
    fn theme_system_serializes_to_lowercase() {
        let json = serde_json::to_string(&Theme::System).unwrap();
        assert_eq!(json, "\"system\"");
    }
}
