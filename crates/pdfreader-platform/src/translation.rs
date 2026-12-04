//! System translation bridge.
//!
//! On macOS the reader invokes a bundled Swift helper that owns the Apple
//! Translation framework call. The selected text travels through stdin JSON,
//! never through process arguments, so it is not exposed in process listings.

use std::path::PathBuf;
#[cfg(target_os = "macos")]
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[cfg(target_os = "macos")]
const HELPER_NAME: &str = "pdfreader-translation-helper";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranslationResult {
    pub translation: String,
    pub source_language: String,
    pub target_language: String,
}

#[derive(Debug, Error)]
pub enum TranslationError {
    #[error("system translation unavailable: {reason}. {suggestion}")]
    Unavailable { reason: String, suggestion: String },

    #[error("system translation failed: {reason}")]
    Failed { reason: String },

    #[error("translation helper returned invalid data: {0}")]
    InvalidResponse(String),

    #[error("translation helper I/O failed: {0}")]
    Io(#[from] std::io::Error),
}

#[cfg(target_os = "macos")]
#[derive(Debug, Serialize)]
struct HelperRequest<'a> {
    text: &'a str,
    target_language: &'a str,
}

#[cfg(any(test, target_os = "macos"))]
#[derive(Debug, Deserialize)]
struct HelperEnvelope {
    #[serde(flatten)]
    result: Option<TranslationResult>,
    error: Option<HelperError>,
}

#[cfg(any(test, target_os = "macos"))]
#[derive(Debug, Deserialize)]
struct HelperError {
    kind: String,
    message: String,
    suggestion: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct SystemTranslator {
    #[cfg(target_os = "macos")]
    helper_path: Option<PathBuf>,
}

impl SystemTranslator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Override the helper path. Primarily useful for integration tests and
    /// embedders that place native helpers outside the application bundle.
    pub fn with_helper_path(path: PathBuf) -> Self {
        #[cfg(not(target_os = "macos"))]
        let _ = path;
        Self {
            #[cfg(target_os = "macos")]
            helper_path: Some(path),
        }
    }

    pub fn translate(
        &self,
        text: &str,
        target_language: &str,
    ) -> Result<TranslationResult, TranslationError> {
        if text.trim().is_empty() {
            return Err(TranslationError::Failed {
                reason: "selected text is empty".to_string(),
            });
        }

        #[cfg(not(target_os = "macos"))]
        {
            let _ = target_language;
            Err(TranslationError::Unavailable {
                reason: "the Apple Translation framework is only available on macOS".to_string(),
                suggestion: "provide a translation manually".to_string(),
            })
        }

        #[cfg(target_os = "macos")]
        {
            if macos_major_version().is_some_and(|major| major < 26) {
                return Err(TranslationError::Unavailable {
                    reason: "direct system translation requires macOS 26 or later".to_string(),
                    suggestion: "provide a translation manually".to_string(),
                });
            }
            let helper = self.resolve_helper()?;
            invoke_helper(&helper, text, target_language)
        }
    }

    #[cfg(target_os = "macos")]
    fn resolve_helper(&self) -> Result<PathBuf, TranslationError> {
        if let Some(path) = &self.helper_path {
            return ensure_helper_exists(path);
        }
        if let Some(path) = std::env::var_os("PDFREADER_TRANSLATION_HELPER") {
            return ensure_helper_exists(&PathBuf::from(path));
        }
        for candidate in helper_candidates() {
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
        Err(TranslationError::Unavailable {
            reason: "the native translation helper is not installed".to_string(),
            suggestion: "run `cargo xtask build-translation-helper` or reinstall pdfreader"
                .to_string(),
        })
    }
}

#[cfg(target_os = "macos")]
fn ensure_helper_exists(path: &Path) -> Result<PathBuf, TranslationError> {
    if path.is_file() {
        Ok(path.to_path_buf())
    } else {
        Err(TranslationError::Unavailable {
            reason: format!("translation helper not found at {}", path.display()),
            suggestion: "run `cargo xtask build-translation-helper` or reinstall pdfreader"
                .to_string(),
        })
    }
}

#[cfg(target_os = "macos")]
fn helper_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(executable) = std::env::current_exe() {
        if let Some(parent) = executable.parent() {
            candidates.push(parent.join(HELPER_NAME));
        }
    }
    candidates.push(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("target/translation-helper")
            .join(HELPER_NAME),
    );
    candidates
}

#[cfg(target_os = "macos")]
fn macos_major_version() -> Option<u32> {
    let output = Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_macos_major_version(std::str::from_utf8(&output.stdout).ok()?)
}

#[cfg(any(test, target_os = "macos"))]
fn parse_macos_major_version(version: &str) -> Option<u32> {
    version.trim().split('.').next()?.parse().ok()
}

#[cfg(target_os = "macos")]
fn invoke_helper(
    helper: &Path,
    text: &str,
    target_language: &str,
) -> Result<TranslationResult, TranslationError> {
    let request = serde_json::to_vec(&HelperRequest {
        text,
        target_language,
    })
    .map_err(|err| TranslationError::InvalidResponse(err.to_string()))?;

    let mut child = Command::new(helper)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or_else(|| TranslationError::Failed {
            reason: "translation helper stdin is unavailable".to_string(),
        })?
        .write_all(&request)?;
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if child.try_wait()?.is_some() {
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(TranslationError::Failed {
                reason: "native translation timed out after 15 seconds".to_string(),
            });
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let output = child.wait_with_output()?;
    parse_helper_output(&output.stdout, output.status.success())
}

#[cfg(any(test, target_os = "macos"))]
fn parse_helper_output(
    stdout: &[u8],
    process_succeeded: bool,
) -> Result<TranslationResult, TranslationError> {
    let envelope: HelperEnvelope = serde_json::from_slice(stdout)
        .map_err(|err| TranslationError::InvalidResponse(err.to_string()))?;
    if let Some(error) = envelope.error {
        return match error.kind.as_str() {
            "unavailable" => Err(TranslationError::Unavailable {
                reason: error.message,
                suggestion: error
                    .suggestion
                    .unwrap_or_else(|| "provide a translation manually".to_string()),
            }),
            _ => Err(TranslationError::Failed {
                reason: error.message,
            }),
        };
    }
    if !process_succeeded {
        return Err(TranslationError::Failed {
            reason: "native helper exited without a structured error".to_string(),
        });
    }
    let result = envelope.result.ok_or_else(|| {
        TranslationError::InvalidResponse("missing translation result".to_string())
    })?;
    if result.translation.trim().is_empty() {
        return Err(TranslationError::InvalidResponse(
            "translation is empty".to_string(),
        ));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_successful_helper_response() {
        let payload =
            r#"{"translation":"几何缩放","source_language":"en","target_language":"zh-Hans"}"#;
        let result = parse_helper_output(payload.as_bytes(), true).unwrap();
        assert_eq!(result.translation, "几何缩放");
        assert_eq!(result.source_language, "en");
    }

    #[test]
    fn parses_actionable_unavailable_response() {
        let err = parse_helper_output(
            br#"{"error":{"kind":"unavailable","message":"language pack missing","suggestion":"install it"}}"#,
            false,
        )
        .unwrap_err();
        assert!(matches!(err, TranslationError::Unavailable { .. }));
        assert!(err.to_string().contains("install it"));
    }

    #[test]
    fn rejects_empty_translation() {
        let err = parse_helper_output(
            br#"{"translation":"","source_language":"en","target_language":"zh-Hans"}"#,
            true,
        )
        .unwrap_err();
        assert!(matches!(err, TranslationError::InvalidResponse(_)));
    }

    #[test]
    fn parses_macos_major_versions() {
        assert_eq!(parse_macos_major_version("26.5.2\n"), Some(26));
        assert_eq!(parse_macos_major_version("15.0"), Some(15));
        assert_eq!(parse_macos_major_version("unknown"), None);
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn offers_manual_translation_when_the_system_provider_is_unavailable() {
        let error = SystemTranslator::new()
            .translate("example", "zh-Hans")
            .unwrap_err();
        assert!(
            matches!(error, TranslationError::Unavailable { suggestion, .. }
            if suggestion == "provide a translation manually")
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn development_candidate_points_to_registered_build_output() {
        assert!(helper_candidates()
            .iter()
            .any(|path| path.ends_with("target/translation-helper/pdfreader-translation-helper")));
    }
}
