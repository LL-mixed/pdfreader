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
}
