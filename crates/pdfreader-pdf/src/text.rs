use pdfreader_core::types::PageNumber;
use serde::{Deserialize, Serialize};
use std::fmt;

/// A contiguous run of text on a single page, with a PDF-space bounding box
/// and the half-open character index range it occupies within the page's full
/// character array. Used both for displaying the text layer and for resolving
/// selections (`design.md:248-254, 287-298`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextRun {
    pub text: String,
    pub page: PageNumber,
    /// Left edge in PDF points (origin at page bottom-left).
    pub left: f64,
    /// Bottom edge in PDF points.
    pub bottom: f64,
    /// Right edge in PDF points.
    pub right: f64,
    /// Top edge in PDF points.
    pub top: f64,
    /// Index of the first character of this run within the page's full
    /// character array.
    pub char_start: usize,
    /// One past the last character of this run within the page's full
    /// character array.
    pub char_end: usize,
}

impl fmt::Display for TextRun {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.text.fmt(f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TextPosition {
    pub page: PageNumber,
    pub char_index: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SelectionRange {
    pub anchor: TextPosition,
    pub focus: TextPosition,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_run_display_outputs_text() {
        let run = TextRun {
            text: "Hello".to_string(),
            page: PageNumber::new(1),
            left: 10.0,
            bottom: 20.0,
            right: 40.0,
            top: 32.0,
            char_start: 0,
            char_end: 5,
        };
        assert_eq!(run.to_string(), "Hello");
    }
}
