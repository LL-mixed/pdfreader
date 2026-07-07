//! Text selection state machine.
//!
//! Models the selection lifecycle (`design.md:290-298`):
//! `Idle → Anchored → Extending → Committed`, with `Cancelled` reached from
//! any state on Esc / blank-click / document switch. Cross-page ranges are
//! normalized so reverse drags do not affect the final copied text order.

use crate::types::PageNumber;
use serde::{Deserialize, Serialize};

/// A character address inside a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TextPosition {
    pub page: PageNumber,
    pub char_index: usize,
}

/// An anchor-to-focus selection range. Anchor and focus are stored as-authored
/// (which end was pressed first); use [`normalized_range`] to get them in
/// document order for copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectionRange {
    pub anchor: TextPosition,
    pub focus: TextPosition,
}

/// Selection lifecycle states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelectionState {
    #[default]
    Idle,
    Anchored,
    Extending,
    Committed,
    Cancelled,
}

/// State machine for an in-progress selection.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SelectionMachine {
    state: SelectionState,
    range: Option<SelectionRange>,
}

/// Return `(start, end)` for `range` in document order (page number, then
/// character index), regardless of which end was the anchor. Reverse drags
/// therefore yield the same normalized range (`design.md:298`).
pub fn normalized_range(range: &SelectionRange) -> (TextPosition, TextPosition) {
    let (anchor, focus) = (range.anchor, range.focus);
    let anchor_key = (anchor.page.get(), anchor.char_index);
    let focus_key = (focus.page.get(), focus.char_index);
    if anchor_key <= focus_key {
        (anchor, focus)
    } else {
        (focus, anchor)
    }
}

impl SelectionMachine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn state(&self) -> SelectionState {
        self.state
    }

    pub fn range(&self) -> Option<&SelectionRange> {
        self.range.as_ref()
    }

    /// Begin a selection at `anchor`. Valid from `Idle`, `Cancelled` or
    /// `Committed` (starting a new selection replaces the committed one).
    pub fn start(&mut self, anchor: TextPosition) {
        self.state = SelectionState::Anchored;
        self.range = Some(SelectionRange {
            anchor,
            focus: anchor,
        });
    }

    /// Extend the in-progress selection to `focus`. No-op unless currently
    /// `Anchored` or `Extending`.
    pub fn extend(&mut self, focus: TextPosition) {
        if matches!(
            self.state,
            SelectionState::Anchored | SelectionState::Extending
        ) {
            if let Some(range) = self.range.as_mut() {
                range.focus = focus;
            }
            self.state = SelectionState::Extending;
        }
    }

    /// Commit the in-progress selection on pointer release.
    pub fn commit(&mut self) {
        if matches!(
            self.state,
            SelectionState::Anchored | SelectionState::Extending
        ) {
            self.state = SelectionState::Committed;
        }
    }

    /// Cancel any selection (Esc, blank click, document switch).
    pub fn cancel(&mut self) {
        self.state = SelectionState::Cancelled;
        self.range = None;
    }

    /// Return to `Idle`, ready for a new selection.
    pub fn reset(&mut self) {
        self.state = SelectionState::Idle;
        self.range = None;
    }

    /// Extract the text covered by `range` from the supplied `page_texts`.
    /// `page_texts[i]` is the full extracted text of page `i + 1` (1-based
    /// page numbers in [`TextPosition`] index into this slice with a 1-based
    /// to 0-based conversion). The range is normalised first, so reverse
    /// drags produce the same text as forward drags.
    ///
    /// Cross-page selections join pages with `\n` so paragraph breaks survive
    /// (`design.md:313-319,329`). Single-page selections slice
    /// `[start.char_index .. end.char_index]` on that page's text.
    pub fn extract_text(range: &SelectionRange, page_texts: &[&str]) -> String {
        let (start, end) = normalized_range(range);
        let start_idx = start.page.get().saturating_sub(1);
        let end_idx = end.page.get().saturating_sub(1);

        if start_idx == end_idx {
            let Some(text) = page_texts.get(start_idx) else {
                return String::new();
            };
            let chars: Vec<char> = text.chars().collect();
            let s = start.char_index.min(chars.len());
            let e = end.char_index.max(s).min(chars.len());
            return chars[s..e].iter().collect();
        }

        let mut parts: Vec<String> = Vec::new();
        if let Some(text) = page_texts.get(start_idx) {
            let chars: Vec<char> = text.chars().collect();
            let s = start.char_index.min(chars.len());
            parts.push(chars[s..].iter().collect());
        }
        for i in (start_idx + 1)..end_idx {
            if let Some(text) = page_texts.get(i) {
                parts.push(text.to_string());
            }
        }
        if let Some(text) = page_texts.get(end_idx) {
            let chars: Vec<char> = text.chars().collect();
            let e = end.char_index.min(chars.len());
            parts.push(chars[..e].iter().collect());
        }
        parts.join("\n").trim().to_string()
    }
}

/// Default header/footer exclusion threshold: 6% of the page height at the
/// top and bottom edges (`design.md:329` — "不能插入页面页眉、页脚或不可见文
/// 本"). Tunable for fixtures that need a different band.
pub const HEADER_FOOTER_THRESHOLD: f64 = 0.06;

/// Return `true` if a text run sitting in the PDF user-space vertical band
/// `[bottom, top]` on a page of height `page_height` should be excluded from
/// the copied text. A run is excluded when its vertical centre falls inside
/// the header band (top `threshold` fraction of the page), the footer band
/// (bottom `threshold` fraction), or when the run text is empty / whitespace
/// only (`design.md:329`).
///
/// `bottom`/`top` use PDF user space: origin at the page's lower-left corner,
/// `page_height` is the page's height in the same unit. The vertical centre
/// is used so a run straddling the threshold line is classified consistently.
pub fn is_header_or_footer(
    bottom: f64,
    top: f64,
    page_height: f64,
    threshold: f64,
    text: &str,
) -> bool {
    if text.trim().is_empty() {
        return true;
    }
    let band = page_height * threshold;
    let centre = 0.5 * (bottom + top);
    centre >= page_height - band || centre <= band
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(page: usize, idx: usize) -> TextPosition {
        TextPosition {
            page: PageNumber::new(page),
            char_index: idx,
        }
    }

    #[test]
    fn lifecycle_idle_to_committed() {
        let mut m = SelectionMachine::new();
        assert_eq!(m.state(), SelectionState::Idle);
        assert!(m.range().is_none());

        m.start(pos(1, 5));
        assert_eq!(m.state(), SelectionState::Anchored);
        assert_eq!(m.range().unwrap().anchor, pos(1, 5));

        m.extend(pos(1, 12));
        assert_eq!(m.state(), SelectionState::Extending);
        assert_eq!(m.range().unwrap().focus, pos(1, 12));

        m.commit();
        assert_eq!(m.state(), SelectionState::Committed);
    }

    #[test]
    fn extend_when_idle_is_noop() {
        let mut m = SelectionMachine::new();
        m.extend(pos(1, 10));
        assert_eq!(m.state(), SelectionState::Idle);
        assert!(m.range().is_none());
    }

    #[test]
    fn cancel_clears_range_and_state() {
        let mut m = SelectionMachine::new();
        m.start(pos(1, 0));
        m.cancel();
        assert_eq!(m.state(), SelectionState::Cancelled);
        assert!(m.range().is_none());
    }

    #[test]
    fn reset_returns_to_idle() {
        let mut m = SelectionMachine::new();
        m.start(pos(1, 0));
        m.commit();
        m.reset();
        assert_eq!(m.state(), SelectionState::Idle);
        assert!(m.range().is_none());
    }

    #[test]
    fn normalized_range_orders_forward_drag() {
        let range = SelectionRange {
            anchor: pos(1, 3),
            focus: pos(1, 9),
        };
        let (start, end) = normalized_range(&range);
        assert_eq!((start, end), (pos(1, 3), pos(1, 9)));
    }

    #[test]
    fn normalized_range_orders_reverse_drag() {
        let range = SelectionRange {
            anchor: pos(1, 9),
            focus: pos(1, 3),
        };
        let (start, end) = normalized_range(&range);
        assert_eq!((start, end), (pos(1, 3), pos(1, 9)));
    }

    #[test]
    fn normalized_range_orders_across_pages() {
        let range = SelectionRange {
            anchor: pos(2, 0),
            focus: pos(1, 40),
        };
        let (start, end) = normalized_range(&range);
        assert_eq!((start, end), (pos(1, 40), pos(2, 0)));
    }

    #[test]
    fn header_filter_excludes_top_band() {
        // A4 height 842, threshold 0.06 -> band = ~50.5pt.
        assert!(is_header_or_footer(
            800.0,
            815.0,
            842.0,
            HEADER_FOOTER_THRESHOLD,
            "hdr"
        ));
    }

    #[test]
    fn header_filter_excludes_bottom_band() {
        assert!(is_header_or_footer(
            20.0,
            35.0,
            842.0,
            HEADER_FOOTER_THRESHOLD,
            "ftr"
        ));
    }

    #[test]
    fn header_filter_keeps_body() {
        assert!(!is_header_or_footer(
            400.0,
            420.0,
            842.0,
            HEADER_FOOTER_THRESHOLD,
            "body"
        ));
    }

    #[test]
    fn header_filter_excludes_empty_runs() {
        assert!(is_header_or_footer(
            400.0,
            420.0,
            842.0,
            HEADER_FOOTER_THRESHOLD,
            "   \n\t "
        ));
        assert!(!is_header_or_footer(
            400.0,
            420.0,
            842.0,
            HEADER_FOOTER_THRESHOLD,
            "body"
        ));
    }

    #[test]
    fn extract_text_single_page_partial_slice() {
        let text = "Hello, world!";
        let range = SelectionRange {
            anchor: pos(1, 7),
            focus: pos(1, 12),
        };
        assert_eq!(SelectionMachine::extract_text(&range, &[text]), "world");
    }

    #[test]
    fn extract_text_cross_page_joins_with_newline() {
        let pages = ["Page one body", "Page two body", "Page three body"];
        // Anchor partway into page 1 (at 'b' of "body"), focus partway into page 3.
        let range = SelectionRange {
            anchor: pos(1, 9),
            focus: pos(3, 4),
        };
        let extracted = SelectionMachine::extract_text(&range, &pages);
        assert_eq!(extracted, "body\nPage two body\nPage");
    }

    #[test]
    fn extract_text_normalizes_reverse_drag_to_forward_text() {
        let pages = ["Alpha", "Beta"];
        let forward = SelectionRange {
            anchor: pos(1, 0),
            focus: pos(2, 2),
        };
        let reverse = SelectionRange {
            anchor: pos(2, 2),
            focus: pos(1, 0),
        };
        assert_eq!(
            SelectionMachine::extract_text(&forward, &pages),
            SelectionMachine::extract_text(&reverse, &pages),
        );
    }

    #[test]
    fn extract_text_clamps_out_of_range_indices() {
        let text = "short";
        let range = SelectionRange {
            anchor: pos(1, 2),
            focus: pos(1, 100),
        };
        assert_eq!(SelectionMachine::extract_text(&range, &[text]), "ort");
    }
}
