//! PDF link annotation model.
//!
//! [`crate::Document::links`] returns [`LinkAnnotation`]s for a page. Rectangles
//! are in PDF user-space coordinates (origin at the bottom-left of the page,
//! units of PDF points). Only the link flavours the reader acts on are exposed:
//! in-document `GoTo` jumps and external `Uri` links (`design.md:312-315`).

use serde::{Deserialize, Serialize};

/// Where a link annotation goes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum LinkTarget {
    /// Jump to a 1-based page within the same document.
    GoTo { page: u32 },
    /// Open an external URI (e.g. https URL).
    Uri(String),
}

/// A clickable link annotation on a page.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkAnnotation {
    /// 1-based page the link lives on.
    pub page: u32,
    /// Left edge in PDF points.
    pub left: f64,
    /// Bottom edge in PDF points.
    pub bottom: f64,
    /// Right edge in PDF points.
    pub right: f64,
    /// Top edge in PDF points.
    pub top: f64,
    /// Where the link goes.
    pub target: LinkTarget,
}
