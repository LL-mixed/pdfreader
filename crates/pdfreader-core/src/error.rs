//! Actionable error model for the PDF reader backend.
//!
//! Errors carry enough context for the UI to surface a next action instead of
//! a raw failure. See `docs/design.md` (错误模型必须面向行动).

use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("document not found: {path}")]
    DocumentNotFound { path: String },

    #[error("cannot open file '{path}': {reason}. {suggestion}")]
    FileOpenFailed {
        path: String,
        reason: String,
        suggestion: String,
    },

    #[error("PDF is damaged or encrypted: {path} ({reason})")]
    PdfDamagedOrEncrypted { path: String, reason: String },

    #[error("render failed for page {page}: {reason}")]
    RenderFailed { page: usize, reason: String },

    #[error("invalid page number: {0}")]
    InvalidPageNumber(usize),

    #[error("settings write failed: {reason}. Reading continues, settings not saved.")]
    SettingsWriteFailed { reason: String },

    #[error("settings read failed: {reason}")]
    SettingsReadFailed { reason: String },

    #[error("navigation stack is empty")]
    NavigationStackEmpty,

    #[error("outline not available for this document")]
    OutlineUnavailable,
}

pub type Result<T> = std::result::Result<T, Error>;

/// Non-fatal issues observed while closing a document.
#[derive(Debug)]
pub enum CloseWarning {
    SettingsNotFlushed { reason: String },
    CacheCleanupFailed { reason: String },
}
