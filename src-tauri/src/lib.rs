pub mod cache_protocol;
pub mod commands;
pub mod error;
pub mod session;

use pdfreader_store::StorePaths;
use std::sync::Mutex;
use tauri::{Emitter, Manager};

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
        .setup(|app| {
            // On macOS, register the app bundle with Launch Services so it
            // appears as a candidate in Finder's "Open With" menu for PDFs.
            // This is idempotent — lsregister just updates the database — and
            // cheap, so running it on every launch is fine. It ensures the app
            // shows up even if it was just copied to ~/Applications without an
            // installer.
            #[cfg(target_os = "macos")]
            {
                register_with_launch_services();
            }
            let _ = app;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app_handle, event| {
        // macOS: the user opened a PDF via Finder "Open With" or double-click.
        // Forward the file paths to the frontend so it can call open_document.
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Opened { urls } = &event {
            let paths: Vec<String> = urls
                .iter()
                .filter_map(|u| {
                    if u.scheme() == "file" {
                        u.to_file_path()
                            .ok()
                            .map(|p| p.to_string_lossy().into_owned())
                    } else {
                        None
                    }
                })
                .collect();
            if !paths.is_empty() {
                let _ = app_handle.emit("open-files", paths);
            }
        }
        if let tauri::RunEvent::ExitRequested { .. } = event {
            if let Some(registry) = app_handle.try_state::<commands::Registry>() {
                if let Ok(mut reg) = registry.lock() {
                    let _ = reg.flush_all();
                }
            }
        }
    });
}

/// Register the running app bundle with macOS Launch Services so it appears in
/// Finder's "Open With" → PDF candidates. Runs `/System/Library/Frameworks/
/// CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister`
/// against the current `.app` bundle. Idempotent and safe to call on every
/// launch.
#[cfg(target_os = "macos")]
fn register_with_launch_services() {
    // Resolve the .app bundle path from the running executable.
    // Exe is at <bundle>.app/Contents/MacOS/<binary>; the bundle root is 3
    // levels up.
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(_) => return,
    };
    // Walk up to find the .app directory.
    let mut bundle: Option<&std::path::Path> = None;
    let mut ancestor = exe.as_path();
    for _ in 0..5 {
        if ancestor.extension().and_then(|e| e.to_str()) == Some("app") {
            bundle = Some(ancestor);
            break;
        }
        ancestor = match ancestor.parent() {
            Some(p) => p,
            None => break,
        };
    }
    let Some(bundle) = bundle else {
        // Running outside a .app (e.g. `cargo run`); nothing to register.
        return;
    };

    let lsregister = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";
    let _ = std::process::Command::new(lsregister)
        .arg(bundle)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}
