//! Document outline (bookmarks) model.
//!
//! `OutlineNode` is the serializable tree returned by [`crate::Document::outline`].
//! `page` is 1-based to match the rest of the public API; it is `None` when a
//! bookmark has no resolvable in-document destination.

use serde::{Deserialize, Serialize};

/// A single node in the document outline (bookmark) tree.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OutlineNode {
    /// Bookmark title as authored in the PDF.
    pub title: String,
    /// 1-based target page, or `None` if the destination cannot be resolved.
    pub page: Option<u32>,
    /// Nested children, in document order.
    pub children: Vec<OutlineNode>,
}
