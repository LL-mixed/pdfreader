pub mod commands;
pub mod session;

use pdfreader_store::StorePaths;
use std::sync::Mutex;

/// Build the [`session::SessionRegistry`] backing the Tauri commands. Reads
/// `PDFREADER_HOME` (falling back to `~/.pdfreader/`), as the CLI does.
pub fn build_registry() -> session::SessionRegistry {
    let paths = StorePaths::new(StorePaths::default_root());
    let _ = paths.ensure_dirs();
    session::SessionRegistry::new(paths)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage::<commands::Registry>(Mutex::new(build_registry()))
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
