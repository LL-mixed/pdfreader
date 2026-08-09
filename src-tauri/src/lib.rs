pub mod cache_protocol;
pub mod commands;
pub mod error;
pub mod session;

use pdfreader_store::StorePaths;
use std::sync::Mutex;
#[cfg(target_os = "macos")]
use tauri::{
    menu::{Menu, MenuItem, MenuItemKind},
    AppHandle, Emitter,
};
use tauri::{Manager, State};

#[cfg(target_os = "macos")]
const COPY_MENU_ID: &str = "copy-active-selection";
#[cfg(target_os = "macos")]
const COPY_SHORTCUT_EVENT: &str = "copy-shortcut";
#[cfg(target_os = "macos")]
const VOCABULARY_MENU_ID: &str = "add-active-selection-to-vocabulary";
#[cfg(target_os = "macos")]
const VOCABULARY_SHORTCUT_EVENT: &str = "vocabulary-add-shortcut";

/// File paths received via `RunEvent::Opened` before the frontend webview had
/// finished loading and could register its `open-files` listener (the macOS
/// cold-start race). The frontend drains this once its listener is up via the
/// `get_pending_open_files` command. Guarded by a mutex; one-shot consumption
/// (drain) so a path is never opened twice.
pub type PendingOpenFiles = Mutex<Vec<String>>;

/// Build the [`session::SessionRegistry`] backing the Tauri commands. Reads
/// `PDFREADER_HOME` (falling back to `~/.pdfreader/`), as the CLI does.
pub fn build_registry() -> session::SessionRegistry {
    let paths = StorePaths::new(StorePaths::default_root());
    let _ = paths.ensure_dirs();
    session::SessionRegistry::new(paths)
}

/// Frontend drain for [`PendingOpenFiles`]: returns the file paths that arrived
/// via `RunEvent::Opened` before the webview had registered its listener, then
/// clears the cache so they are opened exactly once. Outside macOS (or when no
/// file was opened) it returns an empty vec.
#[tauri::command]
fn get_pending_open_files(state: State<'_, PendingOpenFiles>) -> Vec<String> {
    state
        .lock()
        .map(|mut guard| std::mem::take(&mut *guard))
        .unwrap_or_default()
}

#[cfg(target_os = "macos")]
fn is_copy_menu_label(label: &str) -> bool {
    label == "Copy" || label == "&Copy"
}

#[cfg(target_os = "macos")]
fn macos_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::default(app)?;
    let edit_menu = menu
        .items()?
        .into_iter()
        .find_map(|item| match item {
            MenuItemKind::Submenu(submenu) if submenu.text().ok().as_deref() == Some("Edit") => {
                Some(submenu)
            }
            _ => None,
        })
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "Edit menu missing"))?;
    let copy_index = edit_menu
        .items()?
        .iter()
        .position(|item| match item {
            MenuItemKind::Predefined(predefined) => predefined
                .text()
                .is_ok_and(|label| is_copy_menu_label(&label)),
            _ => false,
        })
        .ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "Copy menu item missing")
        })?;

    edit_menu.remove_at(copy_index)?;
    let copy_item = MenuItem::with_id(app, COPY_MENU_ID, "Copy", true, Some("CmdOrCtrl+C"))?;
    edit_menu.insert(&copy_item, copy_index)?;
    let vocabulary_item = MenuItem::with_id(
        app,
        VOCABULARY_MENU_ID,
        "Add to Vocabulary",
        true,
        Some("CmdOrCtrl+Alt+V"),
    )?;
    edit_menu.insert(&vocabulary_item, copy_index + 1)?;
    Ok(menu)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(pdfreader_android_picker::init())
        .manage::<commands::Registry>(Mutex::new(build_registry()))
        .manage(commands::VocabularyState::new(StorePaths::new(
            StorePaths::default_root(),
        )))
        .manage::<PendingOpenFiles>(Mutex::new(Vec::new()))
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
            commands::vocabulary_list,
            commands::vocabulary_lookup,
            commands::vocabulary_add,
            commands::vocabulary_remove,
            commands::resolve_pdf_uri,
            commands::pick_pdf,
            get_pending_open_files,
        ]);
    #[cfg(target_os = "macos")]
    let builder = builder.menu(macos_menu).on_menu_event(|app, event| {
        if event.id() == COPY_MENU_ID {
            let _ = app.emit(COPY_SHORTCUT_EVENT, ());
        } else if event.id() == VOCABULARY_MENU_ID {
            let _ = app.emit(VOCABULARY_SHORTCUT_EVENT, ());
        }
    });
    let app = builder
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
                // Two delivery paths guard the macOS cold-start race:
                //  - emit here covers the warm case (app already running, the
                //    webview has its `open-files` listener registered).
                //  - caching into `PendingOpenFiles` covers the cold case, where
                //    `RunEvent::Opened` fires before the webview finishes loading
                //    and the emit above is lost (no listener yet). The frontend
                //    drains this cache once via `get_pending_open_files`.
                let _ = app_handle.emit("open-files", paths.clone());
                if let Some(pending) = app_handle.try_state::<PendingOpenFiles>() {
                    if let Ok(mut guard) = pending.lock() {
                        guard.extend(paths);
                    }
                }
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

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::is_copy_menu_label;

    #[test]
    fn copy_menu_label_matches_native_and_mnemonic_forms() {
        assert!(is_copy_menu_label("Copy"));
        assert!(is_copy_menu_label("&Copy"));
        assert!(!is_copy_menu_label("Cut"));
    }
}
