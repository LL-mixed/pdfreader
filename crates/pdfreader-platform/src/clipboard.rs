use std::cell::RefCell;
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

pub trait Clipboard {
    fn set_text(&self, text: &str) -> Result<(), PlatformError>;
}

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
}
