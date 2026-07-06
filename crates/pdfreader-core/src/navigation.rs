//! Navigation back-stack.
//!
//! Holds the user's jump history so outline clicks, internal-link jumps and
//! page-number jumps can be undone (`design.md:304-318, 454-466`). Continuous
//! scrolling must NOT push entries, otherwise the back stack fills with
//! noise; callers use [`NavigationStack::navigate`] for explicit jumps and
//! [`NavigationStack::set_current`] for scroll-driven position updates.

use crate::error::{Error, Result};
use crate::types::Location;
use serde::{Deserialize, Serialize};

/// A back-stack of visited locations with a current position.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavigationStack {
    back: Vec<Location>,
    current: Location,
}

impl NavigationStack {
    /// Create a new stack rooted at `current` with no history.
    pub fn new(current: Location) -> Self {
        Self {
            back: Vec::new(),
            current,
        }
    }

    /// The current location.
    pub fn current(&self) -> &Location {
        &self.current
    }

    /// Whether there is somewhere to go back to.
    pub fn can_back(&self) -> bool {
        !self.back.is_empty()
    }

    /// Number of entries the user can undo.
    pub fn back_len(&self) -> usize {
        self.back.len()
    }

    /// Record the current location as history and move to `target`.
    ///
    /// Use this for explicit, user-initiated jumps (outline, link, page
    /// number). For scroll-driven position changes that should not create
    /// history, use [`Self::set_current`].
    pub fn navigate(&mut self, target: Location) -> &Location {
        self.back.push(self.current);
        self.current = target;
        &self.current
    }

    /// Replace the current location WITHOUT recording history.
    ///
    /// Use for continuous scrolling so the back stack stays clean
    /// (`design.md:464`).
    pub fn set_current(&mut self, location: Location) {
        self.current = location;
    }

    /// Pop the last recorded location and make it current.
    ///
    /// Returns [`Error::NavigationStackEmpty`] when there is nowhere to go.
    pub fn back(&mut self) -> Result<Location> {
        if let Some(prev) = self.back.pop() {
            self.current = prev;
            Ok(self.current)
        } else {
            Err(Error::NavigationStackEmpty)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::PageNumber;

    fn loc(page: usize) -> Location {
        Location::new(PageNumber::new(page), 0.0, 0.0)
    }

    #[test]
    fn new_stack_has_no_history() {
        let stack = NavigationStack::new(loc(1));
        assert!(!stack.can_back());
        assert_eq!(stack.current(), &loc(1));
        assert_eq!(stack.back_len(), 0);
    }

    #[test]
    fn navigate_records_history_and_moves_current() {
        let mut stack = NavigationStack::new(loc(1));
        stack.navigate(loc(3));
        assert!(stack.can_back());
        assert_eq!(stack.current(), &loc(3));
        assert_eq!(stack.back_len(), 1);
    }

    #[test]
    fn back_restores_previous_location() {
        let mut stack = NavigationStack::new(loc(1));
        stack.navigate(loc(3));
        let restored = stack.back().unwrap();
        assert_eq!(restored, loc(1));
        assert_eq!(stack.current(), &loc(1));
        assert!(!stack.can_back());
    }

    #[test]
    fn back_on_empty_returns_error() {
        let mut stack = NavigationStack::new(loc(1));
        match stack.back() {
            Err(Error::NavigationStackEmpty) => {}
            other => panic!("expected NavigationStackEmpty, got {other:?}"),
        }
    }

    #[test]
    fn set_current_does_not_pollute_history() {
        let mut stack = NavigationStack::new(loc(1));
        stack.navigate(loc(3));
        // Continuous scroll moves through several positions.
        stack.set_current(loc(4));
        stack.set_current(loc(5));
        assert_eq!(stack.back_len(), 1, "scroll must not add history entries");
        // Back returns to the position before the explicit jump, not the
        // last scrolled position.
        let restored = stack.back().unwrap();
        assert_eq!(restored, loc(1));
    }
}
