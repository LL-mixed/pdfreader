//! `pdfreader-android-picker`: a Tauri mobile plugin that bridges a SAF
//! `content://` URI (the result of `@tauri-apps/plugin-dialog` `open()` on
//! Android) to a real filesystem path the pdfium-backed `Document::open` can
//! read. The Kotlin side streams the URI's bytes into a persistent cache file
//! and returns its path; the rest of the open pipeline is unchanged.
//!
//! Desktop is a no-op: there the dialog plugin already returns a filesystem
//! path directly, so the plugin registers nothing and `resolve_pdf_uri` passes
//! the path through unchanged.

#[cfg(target_os = "android")]
use tauri::Manager;
use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};

#[cfg(target_os = "android")]
pub use crate::error::Error;
#[cfg(target_os = "android")]
pub use mobile::Picker;

mod error;

/// Native picker result. A missing path means the user cancelled the picker.
#[cfg(any(target_os = "android", test))]
#[derive(Debug, serde::Deserialize)]
struct PickPdfResponse {
    path: Option<String>,
}

#[cfg(target_os = "android")]
mod mobile;

/// Initialise the plugin. Must be added via `.plugin(pdfreader_android_picker::init())`
/// in the Tauri builder.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("pdfreader-android-picker")
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            {
                let picker = mobile::init(app, api)?;
                app.manage(picker);
            }
            #[cfg(not(target_os = "android"))]
            {
                let _ = (app, api);
            }
            Ok(())
        })
        .build()
}

/// Convenience accessor: resolve the managed [`Picker`] from an [`AppHandle`].
/// Returns `None` on desktop (the plugin is a no-op there).
#[cfg(target_os = "android")]
pub fn picker<R: Runtime>(app: &tauri::AppHandle<R>) -> Option<Picker<R>> {
    let state = app.try_state::<Picker<R>>()?;
    Some((*state.inner()).clone())
}

/// Show the SAF file picker (Android) and return a cache file path for the
/// chosen PDF. On desktop this is unavailable; callers must gate on platform.
#[cfg(target_os = "android")]
pub async fn pick_pdf<R: Runtime>(
    app: &tauri::AppHandle<R>,
) -> Option<crate::error::Result<Option<String>>> {
    Some(picker(app)?.pick_pdf().await)
}

#[cfg(test)]
mod tests {
    use super::PickPdfResponse;

    #[test]
    fn native_picker_returns_the_imported_file_path() {
        let response: PickPdfResponse = serde_json::from_value(serde_json::json!({
            "path": "/data/user/0/com.pdfreader/cache/pdfreader-imports/sample.pdf"
        }))
        .unwrap();
        assert_eq!(
            response.path.as_deref(),
            Some("/data/user/0/com.pdfreader/cache/pdfreader-imports/sample.pdf")
        );
    }

    #[test]
    fn native_picker_cancellation_has_no_file_path() {
        for value in [serde_json::json!({}), serde_json::json!({ "path": null })] {
            let response: PickPdfResponse = serde_json::from_value(value).unwrap();
            assert!(response.path.is_none());
        }
    }
}
