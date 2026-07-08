//! Open paths or URLs in the system default handler (`design.md:317` —
//! external URI links are handed to the system default browser).
//!
//! The actual launch is delegated to the [`open`] crate, which calls the
//! platform's default application for a URL or path (`xdg-open` on Linux,
//! `open` on macOS, `cmd /C start` on Windows). Callers must validate that
//! the input is an URL/path they intended to launch before calling
//! [`open_url`]; the UI is responsible for the confirmation step
//! (`design.md:317`).

use crate::PlatformError;

/// Open `url` in the system default application. Only `http`/`https` URLs are
/// accepted so a malformed link annotation can never launch an arbitrary
/// scheme handler. Returns an error if the launch fails or the scheme is
/// rejected.
pub fn open_url(url: &str) -> Result<(), PlatformError> {
    if !is_safe_url(url) {
        return Err(PlatformError::Other(format!(
            "refused to open URL with disallowed scheme: {url}"
        )));
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        open::that(url).map_err(|e| PlatformError::Other(format!("failed to open URL: {e}")))
    }
    // The `open` crate has no Android/iOS backend. On mobile the URL launch
    // should go through an `ACTION_VIEW` intent (e.g. via a Tauri plugin); until
    // that is wired in we surface an explicit "unsupported" error rather than
    // failing to compile. The scheme allow-list above still runs first.
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = url;
        Err(PlatformError::Other(
            "opening URLs is not supported on mobile yet".to_string(),
        ))
    }
}

/// Return true only for `http`/`https` URLs. This is the allow-list gate that
/// prevents `file://`, `javascript:`, custom schemes and malformed input from
/// reaching the OS launcher.
pub fn is_safe_url(url: &str) -> bool {
    let stripped = url.trim_start();
    let lower = stripped.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_safe_url_accepts_http_and_https() {
        assert!(is_safe_url("https://example.com"));
        assert!(is_safe_url("http://example.com/path?q=1"));
        assert!(is_safe_url("  HTTPS://Example.COM  "));
    }

    #[test]
    fn is_safe_url_rejects_other_schemes() {
        assert!(!is_safe_url("file:///etc/passwd"));
        assert!(!is_safe_url("javascript:alert(1)"));
        assert!(!is_safe_url("mailto:foo@bar.com"));
        assert!(!is_safe_url("data:text/html,<script>"));
        assert!(!is_safe_url(""));
        assert!(!is_safe_url("example.com"));
    }

    #[test]
    fn open_url_rejects_unsafe_scheme_without_launching() {
        // We can't assert "did not launch" directly, but the function must
        // error before ever reaching the OS launcher for unsafe schemes.
        let err = open_url("javascript:alert(1)").unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("disallowed scheme"), "got: {msg}");
    }
}
