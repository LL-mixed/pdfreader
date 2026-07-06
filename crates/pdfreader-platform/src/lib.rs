//! PDF reader platform: clipboard, paths, fullscreen, file open abstractions.

pub mod clipboard;

pub use clipboard::{Clipboard, OsClipboard, PlatformError, StubClipboard};
