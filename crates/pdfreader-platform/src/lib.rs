//! PDF reader platform: clipboard, paths, fullscreen, file open abstractions.

pub mod clipboard;
pub mod opener;

pub use clipboard::{Clipboard, OsClipboard, PlatformError, StubClipboard};
pub use opener::{is_safe_url, open_url};
