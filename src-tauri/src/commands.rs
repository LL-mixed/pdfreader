//! Thin Tauri command wrappers over [`crate::session::SessionRegistry`].
//!
//! Each command locks the shared registry, delegates to a pure handler, and
//! emits the relevant IPC event (`design.md:156-165`). All domain logic lives
//! in the registry so it stays unit-testable without a Tauri runtime.

use std::sync::Mutex;

use tauri::{AppHandle, Emitter, State};

use pdfreader_core::types::{Location, PageNumber};

use crate::error::CommandError;
use crate::session::{
    CloseDocumentResult, CommandResult, DocumentSessionSnapshot, RenderResult, SelectionResult,
    SessionRegistry, SettingsPatch, ViewportPoint,
};

/// Shared state type managed by Tauri.
pub type Registry = Mutex<SessionRegistry>;

/// Global vocabulary state. Only mutations need serialization because reads
/// see either the old or new complete JSON file across an atomic rename.
pub struct VocabularyState {
    paths: pdfreader_store::StorePaths,
    writes: Mutex<()>,
}

impl VocabularyState {
    pub fn new(paths: pdfreader_store::StorePaths) -> Self {
        Self {
            paths,
            writes: Mutex::new(()),
        }
    }
}

fn lock<'a>(
    state: &'a State<'a, Registry>,
) -> CommandResult<std::sync::MutexGuard<'a, SessionRegistry>> {
    state
        .lock()
        .map_err(|_| CommandError::internal("session registry lock poisoned"))
}

fn poll_and_emit(app: &AppHandle, reg: &mut SessionRegistry) {
    if let Ok(changes) = reg.poll_identity_changes() {
        for (old, new) in changes {
            let _ = app.emit(
                "document:identity_changed",
                serde_json::json!({
                    "old_document_id": old.0.to_string(),
                    "new_document_id": new.0.to_string(),
                }),
            );
        }
    }
    for outcome in reg.poll_flush_outcomes() {
        match outcome {
            crate::session::FlushOutcome::Saved(id) => {
                let _ = app.emit(
                    "settings:saved",
                    serde_json::json!({ "document_id": id.to_string(), "background": true }),
                );
            }
            crate::session::FlushOutcome::Failed {
                id,
                reason,
                retries_exhausted,
            } => {
                let _ = app.emit(
                    "settings:save_failed",
                    serde_json::json!({
                        "document_id": id.to_string(),
                        "message": reason,
                        "retries_exhausted": retries_exhausted,
                        "background": true,
                    }),
                );
            }
        }
    }
}

#[tauri::command]
pub fn open_document(
    app: AppHandle,
    state: State<'_, Registry>,
    path: String,
    page: Option<usize>,
) -> CommandResult<DocumentSessionSnapshot> {
    let mut reg = lock(&state)?;
    let result = reg.open(std::path::Path::new(&path), page);
    poll_and_emit(&app, &mut reg);
    result
}

#[tauri::command]
pub fn close_document(
    app: AppHandle,
    state: State<'_, Registry>,
    document_id: String,
) -> CommandResult<CloseDocumentResult> {
    let mut reg = lock(&state)?;
    let id = pdfreader_core::types::DocumentId::new(document_id);
    let result = reg.close_document(&id)?;
    poll_and_emit(&app, &mut reg);
    if result.settings_flushed {
        let _ = app.emit("settings:saved", &result);
    } else if let Some(warning) = &result.warning {
        let _ = app.emit(
            "settings:save_failed",
            serde_json::json!({
                "kind": serde_json::to_value(warning).ok(),
                "message": warning.reason(),
            }),
        );
    }
    Ok(result)
}

#[tauri::command]
pub fn get_outline(
    state: State<'_, Registry>,
    document_id: String,
) -> CommandResult<Vec<pdfreader_pdf::OutlineNode>> {
    let reg = lock(&state)?;
    reg.outline(&pdfreader_core::types::DocumentId::new(document_id))
}

#[tauri::command]
pub fn get_links(
    state: State<'_, Registry>,
    document_id: String,
    page: usize,
) -> CommandResult<Vec<pdfreader_pdf::LinkAnnotation>> {
    let reg = lock(&state)?;
    reg.links(
        &pdfreader_core::types::DocumentId::new(document_id),
        PageNumber::new(page),
    )
}

#[tauri::command]
pub fn get_page_geometry(
    state: State<'_, Registry>,
    document_id: String,
    page: usize,
) -> CommandResult<pdfreader_pdf::PageGeometry> {
    let reg = lock(&state)?;
    reg.page_geometry(
        &pdfreader_core::types::DocumentId::new(document_id),
        PageNumber::new(page),
    )
}

#[tauri::command]
pub fn render_page(
    app: AppHandle,
    state: State<'_, Registry>,
    document_id: String,
    page: usize,
    scale: f64,
    background: Option<String>,
    foreground: Option<String>,
) -> CommandResult<RenderResult> {
    let mut reg = lock(&state)?;
    let result = reg.render_page(
        &pdfreader_core::types::DocumentId::new(document_id),
        PageNumber::new(page),
        scale,
        background.as_deref(),
        foreground.as_deref(),
    );
    poll_and_emit(&app, &mut reg);
    match result {
        Ok(result) => {
            let _ = app.emit("document:rendered", &result);
            Ok(result)
        }
        Err(err) => {
            let _ = app.emit(
                "document:render_failed",
                serde_json::json!({ "page": page, "kind": err.kind(), "message": err.to_string() }),
            );
            Err(err)
        }
    }
}

#[tauri::command]
pub fn get_text_layer(
    state: State<'_, Registry>,
    document_id: String,
    page: usize,
) -> CommandResult<Vec<pdfreader_pdf::TextRun>> {
    let reg = lock(&state)?;
    reg.text_layer(
        &pdfreader_core::types::DocumentId::new(document_id),
        PageNumber::new(page),
    )
}

#[tauri::command]
pub fn navigate_to(
    app: AppHandle,
    state: State<'_, Registry>,
    document_id: String,
    location: Location,
) -> CommandResult<DocumentSessionSnapshot> {
    let mut reg = lock(&state)?;
    let snap = reg.navigate_to(
        &pdfreader_core::types::DocumentId::new(document_id),
        location,
    )?;
    let _ = app.emit("document:navigation_changed", &snap);
    Ok(snap)
}

#[tauri::command]
pub fn navigation_back(
    app: AppHandle,
    state: State<'_, Registry>,
    document_id: String,
) -> CommandResult<DocumentSessionSnapshot> {
    let mut reg = lock(&state)?;
    let snap = reg.navigation_back(&pdfreader_core::types::DocumentId::new(document_id))?;
    let _ = app.emit("document:navigation_changed", &snap);
    Ok(snap)
}

#[tauri::command]
pub fn settings_get(
    state: State<'_, Registry>,
    document_id: String,
) -> CommandResult<pdfreader_store::schema::DocumentSettingsV1> {
    let reg = lock(&state)?;
    reg.settings_get(&pdfreader_core::types::DocumentId::new(document_id))
}

#[tauri::command]
pub fn settings_set(
    state: State<'_, Registry>,
    document_id: String,
    patch: SettingsPatch,
) -> CommandResult<pdfreader_store::schema::DocumentSettingsV1> {
    let mut reg = lock(&state)?;
    reg.settings_set(&pdfreader_core::types::DocumentId::new(document_id), patch)
}

#[tauri::command]
pub fn hit_test_selection(
    state: State<'_, Registry>,
    document_id: String,
    anchor: ViewportPoint,
    focus: ViewportPoint,
) -> CommandResult<SelectionResult> {
    let mut reg = lock(&state)?;
    reg.hit_test_selection(
        &pdfreader_core::types::DocumentId::new(document_id),
        anchor,
        focus,
    )
}

#[tauri::command]
pub fn copy_text(
    state: State<'_, Registry>,
    document_id: String,
    text: String,
) -> CommandResult<()> {
    let mut reg = lock(&state)?;
    reg.copy_text(&pdfreader_core::types::DocumentId::new(document_id), text)
}

/// Open an external URL in the system default browser
/// (`design.md:317` — URI link annotations hand off to the OS after the UI
/// has shown a confirmation). Only `http`/`https` URLs reach the launcher;
/// everything else is rejected by [`pdfreader_platform::is_safe_url`].
#[tauri::command]
pub fn open_external_url(url: String) -> CommandResult<()> {
    pdfreader_platform::open_url(&url).map_err(CommandError::from)
}

/// Return the recent-documents list (`design.md:182-186,359`) for the App
/// Shell's recent-documents entry point. Newest first.
#[tauri::command]
pub fn list_recent(
    state: State<'_, Registry>,
) -> CommandResult<Vec<pdfreader_store::RecentDocument>> {
    let reg = lock(&state)?;
    Ok(reg.recent())
}

/// Return a curated list of common cross-platform UI font families
/// (`design.md:243` — "字体选择优先列出系统字体"). First version ships a
/// hand-picked set guaranteed to exist on at least one target platform; a
/// later version can enumerate the actual system fonts via fontconfig /
/// Core Text. The list is deterministic so the test snapshot is stable.
#[tauri::command]
pub fn list_fonts() -> CommandResult<Vec<String>> {
    Ok(pdfreader_platform::curated_fonts()
        .iter()
        .map(|s| s.to_string())
        .collect())
}

/// Return every global vocabulary entry in deterministic normalized-term
/// order. This is also the API used by future vocabulary-management views.
#[tauri::command]
pub fn vocabulary_list(
    state: State<'_, VocabularyState>,
) -> CommandResult<Vec<pdfreader_store::VocabularyEntry>> {
    pdfreader_store::list_vocabulary(&state.paths).map_err(vocabulary_store_error)
}

/// Look up selected text using the store's canonical normalization rules.
#[tauri::command]
pub fn vocabulary_lookup(
    state: State<'_, VocabularyState>,
    text: String,
) -> CommandResult<Option<pdfreader_store::VocabularyEntry>> {
    pdfreader_store::lookup_vocabulary(&state.paths, &text).map_err(vocabulary_store_error)
}

/// Translate selected text with the native macOS helper and persist it. The
/// framework call runs off the Tauri command thread so PDF scrolling and text
/// selection remain responsive while the on-device model works.
#[tauri::command]
pub async fn vocabulary_add(
    state: State<'_, VocabularyState>,
    text: String,
) -> CommandResult<pdfreader_store::VocabularyEntry> {
    let text_for_translation = text.clone();
    let translated = tauri::async_runtime::spawn_blocking(move || {
        pdfreader_platform::SystemTranslator::new().translate(&text_for_translation, "zh-Hans")
    })
    .await
    .map_err(|err| CommandError::TranslationFailed {
        reason: format!("translation task failed: {err}"),
    })??;

    let _write = state
        .writes
        .lock()
        .map_err(|_| CommandError::internal("vocabulary write lock poisoned"))?;
    pdfreader_store::upsert_vocabulary(
        &state.paths,
        &text,
        &translated.translation,
        &translated.source_language,
        &translated.target_language,
    )
    .map_err(vocabulary_store_error)
}

#[tauri::command]
pub fn vocabulary_remove(
    state: State<'_, VocabularyState>,
    text: String,
) -> CommandResult<Option<pdfreader_store::VocabularyEntry>> {
    let _write = state
        .writes
        .lock()
        .map_err(|_| CommandError::internal("vocabulary write lock poisoned"))?;
    pdfreader_store::remove_vocabulary(&state.paths, &text).map_err(vocabulary_store_error)
}

fn vocabulary_store_error(err: std::io::Error) -> CommandError {
    CommandError::VocabularyStore {
        reason: err.to_string(),
    }
}

/// Resolve a `content://` URI (Android SAF picker result) into a real
/// filesystem path the pdfium-backed `Document::open` can read. The mobile
/// picker plugin streams the URI's bytes into a persistent cache file and
/// returns its path; the frontend then opens that path via the normal
/// `open_document` / `useTabs.open` flow. On desktop this is a no-op (the
/// dialog plugin already returns a filesystem path there), returning the
/// input unchanged.
#[tauri::command]
pub async fn resolve_pdf_uri<R: tauri::Runtime>(
    app: AppHandle<R>,
    uri: String,
) -> CommandResult<String> {
    #[cfg(target_os = "android")]
    {
        let picker = pdfreader_android_picker::picker(&app)
            .ok_or_else(|| CommandError::internal("android picker plugin not registered"))?;
        picker
            .copy_uri_to_cache(&uri)
            .await
            .map_err(|e| CommandError::internal(format!("{e}")))
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(uri)
    }
}

/// Show the SAF PDF picker (Android only) and return a cache file path for the
/// chosen document. The picker + content-URI copy happen in one Kotlin command
/// (`pickPdf`), working around `tauri-plugin-dialog`'s lazy launcher
/// registration crash (tauri#15506). Returns a path the frontend opens via the
/// normal `open_document` flow. On desktop this is unsupported — there the
/// dialog plugin is used directly.
#[tauri::command]
pub async fn pick_pdf<R: tauri::Runtime>(app: AppHandle<R>) -> CommandResult<Option<String>> {
    #[cfg(target_os = "android")]
    {
        match pdfreader_android_picker::pick_pdf(&app).await {
            Some(Ok(path)) => Ok(path),
            Some(Err(e)) => Err(CommandError::internal(format!("{e}"))),
            None => Err(CommandError::internal(
                "android picker plugin not registered",
            )),
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Err(CommandError::internal("pick_pdf is Android-only"))
    }
}
