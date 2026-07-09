//! Per-document session state.
//!
//! A [`DocumentSession`] is the in-memory truth for one open tab: identity,
//! file path, reading position, per-PDF settings and the navigation back-stack
//! (`design.md:319-341, 439-451`). Settings flows keep the session as the
//! single source of truth and persist from it, rather than letting callers
//! mutate settings ad-hoc.

use crate::navigation::NavigationStack;
use crate::types::{Color, DocumentId, FontScale, Location, PageNumber, Theme, ZoomLevel};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Defaults applied to newly opened documents (`design.md:366-380, 391-398`).
pub const DEFAULT_ZOOM: f64 = 1.0;
pub const DEFAULT_UI_FONT_SCALE: f64 = 1.0;
pub const DEFAULT_BACKGROUND: &str = "#FFFFFF";

/// One open document's full read state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentSession {
    pub document_id: DocumentId,
    pub path: PathBuf,
    pub current_page: PageNumber,
    pub zoom: ZoomLevel,
    pub theme: Theme,
    pub background: Color,
    pub font_family: Option<String>,
    pub pdf_font_family: Option<String>,
    /// Foreground (ink) colour for the rendered page; `None` keeps native black.
    pub foreground: Option<Color>,
    pub ui_font_scale: FontScale,
    pub navigation: NavigationStack,
}

impl DocumentSession {
    /// Create a new session at `current_page` with default settings and a
    /// navigation stack rooted at the page origin.
    pub fn new(document_id: DocumentId, path: PathBuf, current_page: PageNumber) -> Self {
        let origin = Location::new(current_page, 0.0, 0.0);
        Self {
            document_id,
            path,
            current_page,
            zoom: ZoomLevel::new(DEFAULT_ZOOM),
            theme: Theme::System,
            background: Color::new(DEFAULT_BACKGROUND.to_string()),
            font_family: None,
            pdf_font_family: None,
            foreground: None,
            ui_font_scale: FontScale::new(DEFAULT_UI_FONT_SCALE),
            navigation: NavigationStack::new(origin),
        }
    }

    /// Jump to `location`, recording current position in the back stack.
    pub fn navigate(&mut self, location: Location) -> &Location {
        self.current_page = location.page;
        self.navigation.navigate(location)
    }

    /// Update current position WITHOUT recording history (continuous scroll).
    /// The caller constructs a validated [`Location`].
    pub fn scroll_to(&mut self, location: Location) {
        self.current_page = location.page;
        self.navigation.set_current(location);
    }

    /// Pop the navigation back-stack and restore the previous page.
    pub fn back(&mut self) -> crate::Result<Location> {
        let restored = self.navigation.back()?;
        self.current_page = restored.page;
        Ok(restored)
    }

    pub fn set_zoom(&mut self, zoom: ZoomLevel) {
        self.zoom = zoom;
    }

    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    pub fn set_background(&mut self, background: Color) {
        self.background = background;
    }

    pub fn set_font_family(&mut self, font_family: Option<String>) {
        self.font_family = font_family;
    }

    pub fn set_pdf_font_family(&mut self, pdf_font_family: Option<String>) {
        self.pdf_font_family = pdf_font_family;
    }

    pub fn set_foreground(&mut self, foreground: Option<Color>) {
        self.foreground = foreground;
    }

    pub fn set_ui_font_scale(&mut self, scale: FontScale) {
        self.ui_font_scale = scale;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(page: usize) -> DocumentSession {
        DocumentSession::new(
            DocumentId::new("doc1".to_string()),
            PathBuf::from("/tmp/x.pdf"),
            PageNumber::new(page),
        )
    }

    #[test]
    fn new_session_uses_defaults() {
        let s = session(1);
        assert_eq!(s.current_page, PageNumber::new(1));
        assert_eq!(s.zoom, ZoomLevel::new(1.0));
        assert_eq!(s.theme, Theme::System);
        assert_eq!(s.background.as_str(), "#FFFFFF");
        assert_eq!(s.ui_font_scale, FontScale::new(1.0));
        assert!(s.font_family.is_none());
        assert!(s.pdf_font_family.is_none());
        assert!(!s.navigation.can_back());
    }

    #[test]
    fn set_zoom_updates_value() {
        let mut s = session(1);
        s.set_zoom(ZoomLevel::new(2.0));
        assert_eq!(s.zoom, ZoomLevel::new(2.0));
    }

    #[test]
    fn navigate_records_history_and_updates_page() {
        let mut s = session(1);
        s.navigate(Location::new(PageNumber::new(5), 0.5, 0.5));
        assert_eq!(s.current_page, PageNumber::new(5));
        assert!(s.navigation.can_back());
    }

    #[test]
    fn back_restores_previous_page() {
        let mut s = session(1);
        s.navigate(Location::new(PageNumber::new(5), 0.0, 0.0));
        let restored = s.back().unwrap();
        assert_eq!(restored.page, PageNumber::new(1));
        assert_eq!(s.current_page, PageNumber::new(1));
    }

    #[test]
    fn scroll_to_does_not_record_history() {
        let mut s = session(1);
        s.navigate(Location::new(PageNumber::new(3), 0.0, 0.0));
        s.scroll_to(Location::new(PageNumber::new(4), 0.0, 0.0));
        s.scroll_to(Location::new(PageNumber::new(5), 0.0, 0.0));
        assert_eq!(s.navigation.back_len(), 1);
        s.back().unwrap();
        assert_eq!(s.current_page, PageNumber::new(1));
    }
}
