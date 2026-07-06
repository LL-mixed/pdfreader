use std::cell::RefCell;
use std::sync::Mutex;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("clipboard error: {0}")]
    Clipboard(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("platform error: {0}")]
    Other(String),
}

/// Write-side clipboard abstraction. The GUI's copy flow and the CLI's
/// `copy` command both go through this trait so tests can substitute a
/// [`StubClipboard`] (`design.md:53, 121`).
pub trait Clipboard {
    fn set_text(&self, text: &str) -> Result<(), PlatformError>;
}

/// In-process clipboard used by tests and any environment without a real OS
/// clipboard.
pub struct StubClipboard {
    content: RefCell<String>,
}

impl Default for StubClipboard {
    fn default() -> Self {
        Self::new()
    }
}

impl StubClipboard {
    pub fn new() -> Self {
        Self {
            content: RefCell::new(String::new()),
        }
    }

    pub fn get_text(&self) -> String {
        self.content.borrow().clone()
    }
}

impl Clipboard for StubClipboard {
    fn set_text(&self, text: &str) -> Result<(), PlatformError> {
        *self.content.borrow_mut() = text.to_string();
        Ok(())
    }
}

/// Real OS clipboard backed by `arboard`. Held behind a `Mutex` because
/// `arboard::Clipboard::set_text` takes `&mut self`; the mutex also makes the
/// backend safe to share across threads (e.g. as Tauri managed state).
///
/// Construction can fail on headless systems (no display server); callers
/// should handle the error and fall back to [`StubClipboard`] or surface an
/// actionable message.
pub struct OsClipboard {
    inner: Mutex<arboard::Clipboard>,
}

impl OsClipboard {
    /// Connect to the system clipboard.
    pub fn new() -> Result<Self, PlatformError> {
        let clipboard =
            arboard::Clipboard::new().map_err(|err| PlatformError::Clipboard(err.to_string()))?;
        Ok(Self {
            inner: Mutex::new(clipboard),
        })
    }
}

impl Clipboard for OsClipboard {
    fn set_text(&self, text: &str) -> Result<(), PlatformError> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| PlatformError::Clipboard("clipboard mutex poisoned".to_string()))?;
        guard
            .set_text(text.to_string())
            .map_err(|err| PlatformError::Clipboard(err.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_clipboard_stores_text() {
        let cb = StubClipboard::new();
        cb.set_text("hello clipboard").unwrap();
        assert_eq!(cb.get_text(), "hello clipboard");
    }

    #[test]
    fn platform_error_display_is_reasonable() {
        let err = PlatformError::Clipboard("test".to_string());
        assert_eq!(err.to_string(), "clipboard error: test");
    }

    #[test]
    fn clipboard_trait_is_object_safe() {
        // Ensures `dyn Clipboard` works so the GUI can swap backends.
        let cb: Box<dyn Clipboard> = Box::new(StubClipboard::new());
        cb.set_text("dyn").unwrap();
    }
}
