pub mod cache_protocol;
pub mod commands;
pub mod error;
pub mod session;

use pdfreader_store::StorePaths;
use std::sync::Mutex;
use tauri::Manager;

/// Build the [`session::SessionRegistry`] backing the Tauri commands. Reads
/// `PDFREADER_HOME` (falling back to `~/.pdfreader/`), as the CLI does.
pub fn build_registry() -> session::SessionRegistry {
    let paths = StorePaths::new(StorePaths::default_root());
    let _ = paths.ensure_dirs();
    session::SessionRegistry::new(paths)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage::<commands::Registry>(Mutex::new(build_registry()))
        .register_uri_scheme_protocol("cache", |_app, request| -> tauri::http::Response<Vec<u8>> {
            // design.md:130-138,769 — serve rendered page bitmaps via an
            // opaque scoped protocol so the frontend never holds a real
            // filesystem path and traversal can't escape the cache root.
            let root = StorePaths::new(StorePaths::default_root())
                .cache_dir()
                .to_path_buf();
            match cache_protocol::resolve(&root, request.uri().to_string().as_str()) {
                cache_protocol::CacheResolution::Bytes(bytes) => tauri::http::Response::builder()
                    .status(200)
                    .header("content-type", "image/png")
                    .header("cache-control", "no-cache")
                    .body(bytes)
                    .unwrap(),
                cache_protocol::CacheResolution::NotFound => tauri::http::Response::builder()
                    .status(404)
                    .body(Vec::new())
                    .unwrap(),
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::open_document,
            commands::close_document,
            commands::get_outline,
            commands::get_links,
            commands::get_page_geometry,
            commands::render_page,
            commands::get_text_layer,
            commands::hit_test_selection,
            commands::navigate_to,
            commands::navigation_back,
            commands::settings_get,
            commands::settings_set,
            commands::copy_text,
            commands::open_external_url,
            commands::list_recent,
            commands::list_fonts,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app_handle, event| {
        if let tauri::RunEvent::ExitRequested { .. } = event {
            if let Some(registry) = app_handle.try_state::<commands::Registry>() {
                if let Ok(mut reg) = registry.lock() {
                    let _ = reg.flush_all();
                }
            }
        }
    });
}
