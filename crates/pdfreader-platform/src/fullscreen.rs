//! Platform fullscreen abstraction (`design.md:230,374-380,444`).
//!
//! The desktop shell currently drives fullscreen via the Tauri window API on
//! the JavaScript side (`useFullscreen` hook). This module provides the
//! Rust-side contract for fullscreen control so future code paths — CLI
//! launch flags, Android immersive mode, native menu items — can drive the
//! same abstraction without each call site re-implementing platform checks.
//!
//! The first iteration ships a `NoopFullscreenDriver` used by tests and any
//! environment without a real window system. Desktop and mobile drivers are
//! added when the corresponding shell needs them; until then the trait is
//! intentionally narrow: `set_fullscreen(bool)`, `is_fullscreen()`, and
//! `toggle()`.

use std::cell::RefCell;

/// Error returned by [`FullscreenDriver`] implementations.
#[derive(Debug, thiserror::Error)]
pub enum FullscreenError {
    /// The platform does not expose a controllable window system (headless,
    /// test, embedded). The driver is a stub and the caller should fall back
    /// to the previous state rather than propagating an error.
    #[error("fullscreen unavailable on this platform: {0}")]
    Unavailable(String),
}

/// Result type for fullscreen operations.
pub type FullscreenResult<T> = std::result::Result<T, FullscreenError>;

/// Abstracts platform fullscreen control.
///
/// Implementations:
/// - [`NoopFullscreenDriver`]: in-process stub used by tests and any
///   environment without a real window system. Tracks state without touching
///   the OS, so unit tests can assert state transitions.
/// - (future) `TauriFullscreenDriver`: wires through the Tauri window API.
/// - (future) `AndroidImmersiveDriver`: maps fullscreen to immersive mode.
pub trait FullscreenDriver {
    /// Enter fullscreen when `true`, exit when `false`.
    fn set_fullscreen(&self, enabled: bool) -> FullscreenResult<()>;

    /// Whether the window is currently in fullscreen.
    fn is_fullscreen(&self) -> FullscreenResult<bool>;

    /// Flip the current state.
    fn toggle(&self) -> FullscreenResult<()> {
        let next = !self.is_fullscreen()?;
        self.set_fullscreen(next)
    }
}

/// In-process fullscreen driver used by tests and headless environments.
///
/// Tracks the current fullscreen flag without touching the OS so unit tests
/// can assert state transitions deterministically.
#[derive(Debug, Default)]
pub struct NoopFullscreenDriver {
    state: RefCell<bool>,
}

impl NoopFullscreenDriver {
    pub fn new() -> Self {
        Self::default()
    }
}

impl FullscreenDriver for NoopFullscreenDriver {
    fn set_fullscreen(&self, enabled: bool) -> FullscreenResult<()> {
        *self.state.borrow_mut() = enabled;
        Ok(())
    }

    fn is_fullscreen(&self) -> FullscreenResult<bool> {
        Ok(*self.state.borrow())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noop_driver_round_trips_state() {
        let driver = NoopFullscreenDriver::new();
        assert!(!driver.is_fullscreen().unwrap());
        driver.set_fullscreen(true).unwrap();
        assert!(driver.is_fullscreen().unwrap());
        driver.set_fullscreen(false).unwrap();
        assert!(!driver.is_fullscreen().unwrap());
    }

    #[test]
    fn noop_driver_toggle_flips_state() {
        let driver = NoopFullscreenDriver::new();
        driver.toggle().unwrap();
        assert!(driver.is_fullscreen().unwrap());
        driver.toggle().unwrap();
        assert!(!driver.is_fullscreen().unwrap());
    }
}
