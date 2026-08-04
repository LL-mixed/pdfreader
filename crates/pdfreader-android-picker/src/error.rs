//! Error type for the picker plugin.

#[cfg(target_os = "android")]
use thiserror::Error;

#[cfg(target_os = "android")]
#[derive(Debug, Error)]
pub enum Error {
    #[error("mobile picker plugin not available on this platform")]
    Unavailable,
    #[error("failed to copy content URI to cache: {0}")]
    Copy(String),
    #[error(transparent)]
    PluginInvoke(#[from] tauri::plugin::mobile::PluginInvokeError),
    #[error(transparent)]
    Tauri(#[from] tauri::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

#[cfg(target_os = "android")]
pub type Result<T> = std::result::Result<T, Error>;
