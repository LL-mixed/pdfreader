//! Registers this crate's Android library module with the Tauri mobile build.
//! The mobile command names must be listed so the generated JS/IPC bridge knows
//! about them; the Kotlin `@Command`-annotated functions live under `android/`.
const COMMANDS: &[&str] = &["pick_pdf", "copy_uri_to_cache"];

fn main() {
    let result = tauri_plugin::Builder::new(COMMANDS)
        .android_path("android")
        .try_build();

    // When building documentation for Android the plugin build result is always
    // Err() and is irrelevant to the crate documentation build.
    if !(cfg!(docsrs) && std::env::var("TARGET").unwrap().contains("android")) {
        result.unwrap();
    }
}
