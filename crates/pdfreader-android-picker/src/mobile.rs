//! Mobile (Android) implementation: bridges to the Kotlin plugin that copies a
//! `content://` URI into a cache file and returns the path.

use serde::{de::DeserializeOwned, Deserialize};
use tauri::{
    plugin::{PluginApi, PluginHandle},
    AppHandle, Runtime,
};

/// Kotlin package + class registered via `register_android_plugin`.
#[cfg(target_os = "android")]
const PLUGIN_IDENTIFIER: &str = "com.pdfreader.picker";

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_pdfreader_android_picker);

/// Initialise the mobile plugin handle.
pub fn init<R: Runtime, C: DeserializeOwned>(
    _app: &AppHandle<R>,
    api: PluginApi<R, C>,
) -> crate::error::Result<Picker<R>> {
    #[cfg(target_os = "android")]
    let handle = api.register_android_plugin(PLUGIN_IDENTIFIER, "PdfPickerPlugin")?;
    #[cfg(target_os = "ios")]
    let handle = api.register_ios_plugin(init_plugin_pdfreader_android_picker)?;
    Ok(Picker(handle))
}

/// Handle to the mobile plugin.
#[derive(Debug)]
pub struct Picker<R: Runtime>(PluginHandle<R>);

impl<R: Runtime> Clone for Picker<R> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

/// Response from the Kotlin commands: the absolute filesystem path of the
/// copied file.
#[derive(Debug, Deserialize)]
struct CopyUriResponse {
    path: String,
}

impl<R: Runtime> Picker<R> {
    /// Show the SAF picker and, once the user selects a PDF, copy its bytes
    /// into a persistent cache file and return its path. One-shot: picker +
    /// copy happen in a single Kotlin command (`pickPdf`), avoiding the
    /// `tauri-plugin-dialog` lazy-launcher bug (tauri#15506).
    pub async fn pick_pdf(&self) -> crate::error::Result<Option<String>> {
        let res = self
            .0
            .run_mobile_plugin_async::<crate::PickPdfResponse>("pickPdf", serde_json::json!({}))
            .await;
        res.map(|r| r.path).map_err(Into::into)
    }

    /// Copy the bytes reachable at `uri` (a `content://` URI already in hand)
    /// into a persistent cache file and return its path.
    pub async fn copy_uri_to_cache(&self, uri: &str) -> crate::error::Result<String> {
        let res = self
            .0
            .run_mobile_plugin_async::<CopyUriResponse>(
                "copyUriToCache",
                serde_json::json!({ "uri": uri }),
            )
            .await;
        res.map(|r| r.path).map_err(Into::into)
    }
}
