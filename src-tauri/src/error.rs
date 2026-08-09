//! Typed, actionable IPC errors (`design.md:249-254`).
//!
//! `CommandError` replaces the previous lossy `Result<T, String>` so the UI
//! can branch on `kind` instead of parsing human-readable strings, and so
//! encrypted / corrupt PDFs surface as first-class variants instead of being
//! flattened into a generic message.
//!
//! Serialization contract: each error serializes to a JSON object shaped like
//! `{ "kind": "<discriminator>", "message": "<Display>", ...variant_fields }`.
//! `message` is kept alongside the typed fields so any UI code that previously
//! stringified the error still has something readable; `kind` lets newer UI
//! code branch without re-parsing.

use pdfreader_core::error::Error as CoreError;
use pdfreader_pdf::document::PdfError;
use pdfreader_platform::{PlatformError, TranslationError};
use serde::ser::{SerializeStruct, Serializer};
use std::path::PathBuf;

/// Typed IPC error.
#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    /// Cannot open a non-PDF or missing file. Carries a suggested next action
    /// so the UI can offer a concrete recovery (`design.md:249`).
    #[error("cannot open '{path}': {reason}. {suggestion}")]
    FileOpen {
        path: PathBuf,
        reason: String,
        suggestion: String,
    },

    /// PDF is encrypted; user must remove encryption or supply a password
    /// (`design.md:250`).
    #[error("'{path}' is encrypted; open it with a password or remove encryption")]
    PdfEncrypted { path: PathBuf },

    /// PDF is damaged or truncated (`design.md:250`).
    #[error("'{path}' is damaged or not a valid PDF")]
    PdfCorrupt { path: PathBuf },

    /// Rendering a single page failed. Page-level failure must never close the
    /// whole document (`design.md:251`).
    #[error("render failed for page {page}: {reason}")]
    RenderFailed { page: usize, reason: String },

    /// Settings could not be persisted. Reading continues; the UI must surface
    /// a recoverable warning (`design.md:252,530`).
    #[error("settings write failed: {reason}. Reading continues, settings not saved.")]
    SettingsWriteFailed { reason: String },

    /// The global vocabulary could not be read or atomically persisted.
    #[error("vocabulary store failed: {reason}")]
    VocabularyStore { reason: String },

    /// The system translator cannot currently serve the requested language.
    #[error("system translation unavailable: {reason}. {suggestion}")]
    TranslationUnavailable { reason: String, suggestion: String },

    /// The installed system translator failed while translating this term.
    #[error("system translation failed: {reason}")]
    TranslationFailed { reason: String },

    /// The caller referenced a document id that is not currently open.
    #[error("document not open: {id}")]
    DocumentNotOpen { id: String },

    /// Catch-all for unexpected internal failures (poisoned locks, identity
    /// thread panics, store errors not covered above).
    #[error("internal error: {reason}")]
    Internal { reason: String },
}

impl CommandError {
    /// Discriminator string emitted as `kind` in the JSON payload and used by
    /// UI code to pick a recovery path.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::FileOpen { .. } => "file_open",
            Self::PdfEncrypted { .. } => "pdf_encrypted",
            Self::PdfCorrupt { .. } => "pdf_corrupt",
            Self::RenderFailed { .. } => "render_failed",
            Self::SettingsWriteFailed { .. } => "settings_write_failed",
            Self::VocabularyStore { .. } => "vocabulary_store",
            Self::TranslationUnavailable { .. } => "translation_unavailable",
            Self::TranslationFailed { .. } => "translation_failed",
            Self::DocumentNotOpen { .. } => "document_not_open",
            Self::Internal { .. } => "internal",
        }
    }

    /// Build an `Internal` variant from anything displayable.
    pub fn internal(reason: impl Into<String>) -> Self {
        Self::Internal {
            reason: reason.into(),
        }
    }

    /// Build a `DocumentNotOpen` variant.
    pub fn not_open(id: impl ToString) -> Self {
        Self::DocumentNotOpen { id: id.to_string() }
    }
}

impl serde::Serialize for CommandError {
    fn serialize<S: Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        let mut st = ser.serialize_struct("CommandError", 4)?;
        st.serialize_field("kind", self.kind())?;
        st.serialize_field("message", &self.to_string())?;
        match self {
            Self::FileOpen {
                path,
                reason,
                suggestion,
            } => {
                st.serialize_field("path", &path.to_string_lossy())?;
                st.serialize_field("reason", reason)?;
                st.serialize_field("suggestion", suggestion)?;
            }
            Self::PdfEncrypted { path } | Self::PdfCorrupt { path } => {
                st.serialize_field("path", &path.to_string_lossy())?;
            }
            Self::RenderFailed { page, reason } => {
                st.serialize_field("page", page)?;
                st.serialize_field("reason", reason)?;
            }
            Self::SettingsWriteFailed { reason } => {
                st.serialize_field("reason", reason)?;
            }
            Self::VocabularyStore { reason } | Self::TranslationFailed { reason } => {
                st.serialize_field("reason", reason)?;
            }
            Self::TranslationUnavailable { reason, suggestion } => {
                st.serialize_field("reason", reason)?;
                st.serialize_field("suggestion", suggestion)?;
            }
            Self::DocumentNotOpen { id } => {
                st.serialize_field("id", id)?;
            }
            Self::Internal { reason } => {
                st.serialize_field("reason", reason)?;
            }
        }
        st.end()
    }
}

impl From<PdfError> for CommandError {
    fn from(err: PdfError) -> Self {
        match err {
            PdfError::Encrypted { path } => Self::PdfEncrypted { path },
            PdfError::Corrupt { path } => Self::PdfCorrupt { path },
            PdfError::OpenFailed { path, reason } => Self::FileOpen {
                path,
                reason,
                suggestion: "check the file exists and is readable".to_string(),
            },
            PdfError::LibraryUnavailable(reason) => Self::Internal { reason },
            PdfError::InvalidPage { page, pages } => Self::Internal {
                reason: format!("invalid page {page}; document has {pages} pages"),
            },
            PdfError::RenderFailed { page, reason } => Self::RenderFailed { page, reason },
        }
    }
}

impl From<CoreError> for CommandError {
    fn from(err: CoreError) -> Self {
        match err {
            CoreError::FileOpenFailed {
                path,
                reason,
                suggestion,
            } => Self::FileOpen {
                path: PathBuf::from(path),
                reason,
                suggestion,
            },
            CoreError::PdfDamagedOrEncrypted { path, reason } => {
                let lower = reason.to_lowercase();
                if lower.contains("encrypted") || lower.contains("password") {
                    Self::PdfEncrypted {
                        path: PathBuf::from(path),
                    }
                } else {
                    Self::PdfCorrupt {
                        path: PathBuf::from(path),
                    }
                }
            }
            CoreError::RenderFailed { page, reason } => Self::RenderFailed { page, reason },
            CoreError::SettingsWriteFailed { reason } => Self::SettingsWriteFailed { reason },
            CoreError::SettingsReadFailed { reason } => Self::Internal { reason },
            other => Self::Internal {
                reason: other.to_string(),
            },
        }
    }
}

impl From<PlatformError> for CommandError {
    fn from(err: PlatformError) -> Self {
        Self::Internal {
            reason: err.to_string(),
        }
    }
}

impl From<TranslationError> for CommandError {
    fn from(err: TranslationError) -> Self {
        match err {
            TranslationError::Unavailable { reason, suggestion } => {
                Self::TranslationUnavailable { reason, suggestion }
            }
            other => Self::TranslationFailed {
                reason: other.to_string(),
            },
        }
    }
}

impl From<std::io::Error> for CommandError {
    fn from(err: std::io::Error) -> Self {
        Self::Internal {
            reason: err.to_string(),
        }
    }
}

impl From<String> for CommandError {
    fn from(reason: String) -> Self {
        Self::Internal { reason }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_encrypted_classifies_into_typed_variant() {
        let err = CommandError::from(PdfError::Encrypted {
            path: PathBuf::from("/tmp/secret.pdf"),
        });
        assert_eq!(err.kind(), "pdf_encrypted");
    }

    #[test]
    fn pdf_corrupt_classifies_into_typed_variant() {
        let err = CommandError::from(PdfError::Corrupt {
            path: PathBuf::from("/tmp/broken.pdf"),
        });
        assert_eq!(err.kind(), "pdf_corrupt");
    }

    #[test]
    fn serialize_emits_kind_and_message() {
        let err = CommandError::PdfEncrypted {
            path: PathBuf::from("/tmp/secret.pdf"),
        };
        let json = serde_json::to_value(&err).unwrap();
        let obj = json.as_object().unwrap();
        assert_eq!(
            obj.get("kind").and_then(|v| v.as_str()),
            Some("pdf_encrypted")
        );
        assert!(obj
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap()
            .contains("encrypted"));
        assert_eq!(
            obj.get("path").and_then(|v| v.as_str()),
            Some("/tmp/secret.pdf")
        );
    }

    #[test]
    fn file_open_carries_suggestion() {
        let err = CommandError::from(PdfError::OpenFailed {
            path: PathBuf::from("/tmp/missing.pdf"),
            reason: "file not found".to_string(),
        });
        match err {
            CommandError::FileOpen { suggestion, .. } => assert!(!suggestion.is_empty()),
            other => panic!("expected FileOpen, got {other:?}"),
        }
    }

    #[test]
    fn translation_unavailable_serializes_actionable_suggestion() {
        let err = CommandError::from(TranslationError::Unavailable {
            reason: "language pack missing".to_string(),
            suggestion: "install the language pack".to_string(),
        });
        let json = serde_json::to_value(&err).unwrap();
        assert_eq!(json["kind"], "translation_unavailable");
        assert_eq!(json["suggestion"], "install the language pack");
    }
}
