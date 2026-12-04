//! Session registry and the pure logic behind the Tauri IPC commands
//! (`design.md:140-171`).
//!
//! The registry owns open documents and their [`DocumentSession`] state. Each
//! handler method is a plain function over `&mut self`, so the IPC contract
//! can be unit-tested without a Tauri runtime; the `#[tauri::command]`
//! wrappers in [`crate::commands`] are intentionally thin and only add event
//! emission.

use std::collections::HashMap;
use std::path::PathBuf;
use std::thread::JoinHandle;

use chrono::Utc;
use pdfreader_core::geometry::PdfPoint;
use pdfreader_core::selection::{
    is_header_or_footer, normalized_range, SelectionMachine, TextPosition, HEADER_FOOTER_THRESHOLD,
};
use pdfreader_core::session::DocumentSession;
use pdfreader_core::types::{Color, DocumentId, FontScale, Location, PageNumber, Theme, ZoomLevel};
use pdfreader_pdf::document::RenderedPage;
use pdfreader_pdf::geometry::PageGeometry;
use pdfreader_pdf::links::LinkAnnotation;
use pdfreader_pdf::outline::OutlineNode;
use pdfreader_pdf::text::TextRun;
use pdfreader_pdf::Document;
use pdfreader_store::schema::{DocumentSettingsV1, ReadingSettings};
use pdfreader_store::{self as store, StorePaths};

use crate::error::CommandError;

/// A transient document id used before the stable content hash is known.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(transparent)]
pub struct TransientDocumentId(pub DocumentId);

/// A stable content-addressed document id.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(transparent)]
pub struct StableDocumentId(pub DocumentId);

/// Serial of a render: lets the UI decide whether to replace a stale bitmap.
pub type ContentRevision = u64;

/// Cache namespace for the current PDF-to-bitmap rendering semantics.
///
/// Increment this whenever renderer output changes without changing the input
/// arguments. Keeping it in the filename prevents an upgraded app from
/// displaying PNGs produced by an older renderer implementation.
const RENDER_CACHE_VERSION: u32 = 4;

/// Result of [`SessionRegistry::render_page`].
#[derive(Debug, Clone, serde::Serialize)]
pub struct RenderResult {
    /// URL the UI loads to display the page (writes a PNG into the cache root;
    /// the UI must not persist this — `design.md:136`).
    pub cache_url: String,
    pub page: usize,
    pub scale: f64,
    pub width: u32,
    pub height: u32,
    pub content_revision: ContentRevision,
}

/// Snapshot returned by `open_document` / `navigate_to` (`design.md:144,151`).
#[derive(Debug, Clone, serde::Serialize)]
pub struct DocumentSessionSnapshot {
    pub document_id: String,
    pub path: PathBuf,
    pub page_count: usize,
    pub current_page: usize,
    pub geometry: PageGeometry,
    pub can_go_back: bool,
    pub zoom: f64,
    pub theme: Theme,
    pub background: String,
    pub font_family: Option<String>,
    pub pdf_font_family: Option<String>,
    pub foreground: Option<String>,
    pub ui_font_scale: f64,
}

/// Recoverable close-time warning (`design.md:198-202,521-530`). The close
/// succeeded from the user's perspective (the tab goes away) but the backend
/// kept a snapshot and is retrying the settings flush in the background.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(tag = "kind", content = "data")]
pub enum CloseWarning {
    /// Settings flush failed on close; retry is running in the background.
    #[serde(rename = "settings_not_flushed")]
    SettingsNotFlushed { reason: String },
    /// Cache cleanup failed; cosmetic, no user action needed.
    #[serde(rename = "cache_cleanup_failed")]
    CacheCleanupFailed { reason: String },
}

impl CloseWarning {
    pub fn reason(&self) -> &str {
        match self {
            Self::SettingsNotFlushed { reason } => reason,
            Self::CacheCleanupFailed { reason } => reason,
        }
    }
}

/// Result of [`SessionRegistry::close_document`] (`design.md:490-499`).
#[derive(Debug, Clone, serde::Serialize)]
pub struct CloseDocumentResult {
    pub settings_flushed: bool,
    pub warning: Option<CloseWarning>,
}

/// Outcome of a background settings-flush retry, drained via
/// [`SessionRegistry::poll_flush_outcomes`] so the command layer can emit
/// `settings:saved` / `settings:save_failed` (`design.md:194-196`).
#[derive(Debug, Clone)]
pub enum FlushOutcome {
    /// The background retry eventually landed the settings to disk.
    Saved(DocumentId),
    /// All retries failed; the snapshot is dropped and the user must be told
    /// the settings were not persisted.
    Failed {
        id: DocumentId,
        reason: String,
        retries_exhausted: bool,
    },
}

/// A partial update to reading settings sent from the UI.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct SettingsPatch {
    pub page: Option<usize>,
    pub zoom: Option<f64>,
    pub theme: Option<Theme>,
    pub background: Option<Color>,
    pub font_family: Option<Option<String>>,
    pub pdf_font_family: Option<Option<String>>,
    pub foreground: Option<Option<Color>>,
    pub ui_font_scale: Option<f64>,
}

/// A viewport point sent by the UI for hit-testing (`design.md:280`).
#[derive(Debug, Clone, Copy, serde::Deserialize)]
pub struct ViewportPoint {
    pub page: usize,
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
    pub viewport_width: f64,
    pub viewport_height: f64,
}

/// Highlight rectangles + normalized text returned by `hit_test_selection`.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SelectionResult {
    pub rects: Vec<[f64; 4]>,
    pub text: String,
}

/// One open document: its session state and the PDFium handle.
pub struct OpenSession {
    pub session: DocumentSession,
    pub document: Document,
    render_revision: ContentRevision,
    /// Per-session selection state machine (`design.md:290-298`). Driven by
    /// [`SessionRegistry::hit_test_selection`] so the lifecycle
    /// (Idle → Anchored → Extending → Committed) is tracked across calls and
    /// the committed range is queryable for "copy" / "cancel" semantics.
    pub selection: SelectionMachine,
    /// Whether the user has interacted with this tab (navigate / settings /
    /// selection). Used by stable-id dedup (`design.md:368-372`) to decide
    /// whether a freshly-opened duplicate tab can be silently merged into its
    /// already-open twin.
    pub interacted: bool,
}

impl OpenSession {
    fn settings(&self, id: &DocumentId) -> DocumentSettingsV1 {
        DocumentSettingsV1 {
            schema_version: DocumentSettingsV1::SCHEMA_VERSION,
            document_id: id.clone(),
            path_hint: Some(self.session.path.clone()),
            reading: ReadingSettings {
                page: self.session.current_page,
                zoom: self.session.zoom,
                theme: self.session.theme,
                background: self.session.background.clone(),
                font_family: self.session.font_family.clone(),
                pdf_font_family: self.session.pdf_font_family.clone(),
                foreground: self.session.foreground.clone(),
                ui_font_scale: self.session.ui_font_scale,
            },
            updated_at: Utc::now(),
        }
    }
}

/// The registry behind the IPC commands.
pub struct SessionRegistry {
    sessions: HashMap<DocumentId, OpenSession>,
    paths: StorePaths,
    identity_threads: HashMap<DocumentId, JoinHandle<DocumentId>>,
    /// Map of `stable_id → currently_open_session_id`. Populated as background
    /// stable-id computations finish; lets future dedup decisions avoid
    /// spawning duplicate tabs for content that is already open
    /// (`design.md:287-292,368-372`).
    stable_index: HashMap<DocumentId, DocumentId>,
    /// Map old transient ids to the current live session id after background
    /// stable-id migration. This keeps in-flight UI commands working when
    /// `open_document` returns a transient id and the identity thread lands
    /// before the first `render_page` IPC arrives.
    identity_aliases: HashMap<DocumentId, DocumentId>,
    /// Background settings-flush retry threads spawned on close when the
    /// initial save failed (`design.md:198-202`). Each handle writes its
    /// outcome into `flush_outcomes`.
    pending_flush_threads: HashMap<DocumentId, JoinHandle<()>>,
    /// Shared with retry threads; drained by `poll_flush_outcomes`.
    flush_outcomes: std::sync::Arc<std::sync::Mutex<Vec<FlushOutcome>>>,
    /// X11 serves the copied text while this handle owns the clipboard.
    clipboard: Option<pdfreader_platform::OsClipboard>,
}

/// Typed IPC error (`design.md:249-254`). Replaces the previous lossy
/// `Result<T, String>` so the UI can branch on `kind` instead of parsing
/// human-readable strings, and so encrypted / corrupt PDFs surface as
/// first-class variants.
pub type CommandResult<T> = Result<T, CommandError>;

impl SessionRegistry {
    pub fn new(paths: StorePaths) -> Self {
        Self {
            sessions: HashMap::new(),
            paths,
            identity_threads: HashMap::new(),
            stable_index: HashMap::new(),
            identity_aliases: HashMap::new(),
            pending_flush_threads: HashMap::new(),
            flush_outcomes: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            clipboard: None,
        }
    }

    /// Test-only constructor with a caller-supplied home directory.
    #[cfg(test)]
    pub fn with_home(home: PathBuf) -> Self {
        let paths = StorePaths::new(home);
        let _ = paths.ensure_dirs();
        Self::new(paths)
    }

    /// Number of currently open sessions.
    pub fn len(&self) -> usize {
        self.sessions.len()
    }

    /// Whether any session is currently open.
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }

    /// Number of stable ids currently known to map to an open session
    /// (`design.md:287-292,368-372`). Exposed for diagnostics and tests.
    pub fn stable_index_len(&self) -> usize {
        self.stable_index.len()
    }

    /// Look up the currently-open session id for a stable id, if any.
    pub fn session_for_stable(&self, stable: &DocumentId) -> Option<DocumentId> {
        self.stable_index.get(stable).cloned()
    }

    /// Is a document with this id already open?
    pub fn contains(&self, id: &DocumentId) -> bool {
        self.sessions.contains_key(&self.resolve_live_id(id))
    }

    fn resolve_live_id(&self, id: &DocumentId) -> DocumentId {
        self.identity_aliases
            .get(id)
            .cloned()
            .unwrap_or_else(|| id.clone())
    }

    /// `open_document` (`design.md:144`): compute the transient id, reuse the
    /// existing session on a cache hit (tab dedup, `design.md:336`), otherwise
    /// open the PDF and seed a fresh session.
    pub fn open(
        &mut self,
        path: &std::path::Path,
        page: Option<usize>,
    ) -> CommandResult<DocumentSessionSnapshot> {
        // Surface missing / unreadable files as actionable `FileOpen` errors
        // before computing the transient id, so the UI can branch on `kind`
        // (`design.md:249-254`).
        if !path.exists() {
            return Err(CommandError::FileOpen {
                path: path.to_path_buf(),
                reason: "file not found".to_string(),
                suggestion: "check the path and try again".to_string(),
            });
        }

        // Path-based deduplication comes first so renaming or moving a file
        // does not break tab identity while the same absolute path is already
        // open (`design.md:338`).
        let normalized = pdfreader_store::normalize_path(path);
        if let Some(id) = self.find_id_by_path(&normalized) {
            if let Some(open) = self.sessions.get_mut(&id) {
                if let Some(p) = page {
                    open.session
                        .scroll_to(Location::new(PageNumber::new(p), 0.0, 0.0));
                }
                return self.snapshot(&id);
            }
        }

        let id =
            pdfreader_store::transient_id_for_path(path).map_err(|err| CommandError::FileOpen {
                path: path.to_path_buf(),
                reason: err.to_string(),
                suggestion: "check the file exists and is readable".to_string(),
            })?;
        if let Some(open) = self.sessions.get_mut(&id) {
            if let Some(p) = page {
                open.session
                    .scroll_to(Location::new(PageNumber::new(p), 0.0, 0.0));
            }
            return self.snapshot(&id);
        }

        let document = Document::open(path)?;
        let page_count = document.page_count()?;
        let initial = PageNumber::new(page.unwrap_or(1).min(page_count.max(1)));
        let mut session = DocumentSession::new(id.clone(), path.to_path_buf(), initial);

        // Apply per-PDF settings if present, otherwise fall back to global
        // defaults and record this document in the recent list.
        let mut config = store::load_config(&self.paths).unwrap_or_default();
        let saved = store::load(&self.paths, &id).ok().or_else(|| {
            if let Some(stable) = config.document_ids.get(&id.to_string()) {
                return store::load(&self.paths, stable).ok();
            }
            // Older versions migrated settings to the content ID without
            // recording it. Recover it once for a previously opened path.
            if config.recent.iter().any(|recent| recent.path == path) {
                let stable = store::stable_id_from_file(path).ok()?;
                return store::load(&self.paths, &stable).ok();
            }
            None
        });
        if let Some(saved) = saved {
            session.set_zoom(saved.reading.zoom);
            session.set_theme(saved.reading.theme);
            session.set_background(saved.reading.background);
            session.set_font_family(saved.reading.font_family);
            session.set_pdf_font_family(saved.reading.pdf_font_family);
            session.set_foreground(saved.reading.foreground);
            session.set_ui_font_scale(saved.reading.ui_font_scale);
            let restored_page = page
                .unwrap_or(saved.reading.page.get())
                .min(page_count.max(1));
            session.scroll_to(Location::new(PageNumber::new(restored_page), 0.0, 0.0));
        } else {
            session.set_zoom(ZoomLevel::new(config.defaults.zoom));
            session.set_theme(config.defaults.theme);
            session.set_background(config.defaults.background.clone());
            session.set_foreground(config.defaults.foreground.clone());
            session.set_ui_font_scale(FontScale::new(config.defaults.ui_font_scale));
        }
        config.touch_recent(path.to_path_buf(), Utc::now());
        let _ = store::save_config(&self.paths, &config);

        self.sessions.insert(
            id.clone(),
            OpenSession {
                session,
                document,
                render_revision: 0,
                selection: SelectionMachine::new(),
                interacted: false,
            },
        );
        self.spawn_identity_computation(id.clone(), path.to_path_buf());
        self.snapshot(&id)
    }

    fn find_id_by_path(&self, normalized: &std::path::Path) -> Option<DocumentId> {
        self.sessions.iter().find_map(|(id, open)| {
            if pdfreader_store::normalize_path(&open.session.path) == normalized {
                Some(id.clone())
            } else {
                None
            }
        })
    }

    fn spawn_identity_computation(&mut self, transient_id: DocumentId, path: PathBuf) {
        let fallback = transient_id.clone();
        let handle =
            std::thread::spawn(move || match pdfreader_store::stable_id_from_file(&path) {
                Ok(id) => id,
                Err(_) => fallback,
            });
        self.identity_threads.insert(transient_id, handle);
    }

    /// Poll completed stable-id computations, migrate settings, and return
    /// any identity changes. Callers emit `document:identity_changed`.
    pub fn poll_identity_changes(
        &mut self,
    ) -> CommandResult<Vec<(TransientDocumentId, StableDocumentId)>> {
        let mut changes: Vec<(TransientDocumentId, StableDocumentId)> = Vec::new();
        let mut identities = Vec::new();
        let finished: Vec<DocumentId> = self
            .identity_threads
            .iter()
            .filter(|(_, h)| h.is_finished())
            .map(|(id, _)| id.clone())
            .collect();

        for transient in finished {
            let Some(handle) = self.identity_threads.remove(&transient) else {
                continue;
            };
            let stable = handle.join().map_err(|e| {
                CommandError::internal(format!(
                    "identity thread panicked for {transient}: {:?}",
                    e.downcast_ref::<&str>()
                ))
            })?;
            if stable == transient {
                // Stable id matched the transient id — register it so future
                // dedup decisions can find this session by content hash.
                self.stable_index.insert(stable.clone(), stable.clone());
                continue;
            }
            identities.push((transient.to_string(), stable.clone()));
            if let Some(mut open) = self.sessions.remove(&transient) {
                open.session.document_id = stable.clone();
                let _ = pdfreader_store::migrate_document_id(&self.paths, &transient, &stable);
                if let Some(existing) = self.stable_index.get(&stable).cloned() {
                    // Another open tab already owns this stable id. Per the
                    // dedup policy (`design.md:368-372`): silently merge into
                    // the existing tab only if the new one has not been
                    // interacted with; otherwise keep both tabs open and let
                    // close-time settings merge by `updated_at` reconcile.
                    if !open.interacted && self.sessions.contains_key(&existing) {
                        // Drop the duplicate; keep the original tab. Settings
                        // for the dropped session have already been migrated
                        // above so they survive under the stable id.
                        self.identity_aliases.insert(transient.clone(), existing);
                        changes.push((
                            TransientDocumentId(transient),
                            StableDocumentId(stable.clone()),
                        ));
                        continue;
                    }
                }
                self.sessions.insert(stable.clone(), open);
                self.stable_index.insert(stable.clone(), stable.clone());
                self.identity_aliases
                    .insert(transient.clone(), stable.clone());
                changes.push((TransientDocumentId(transient), StableDocumentId(stable)));
            } else {
                // Session closed before stable id landed; still migrate any
                // persisted settings so future opens find them.
                let _ = pdfreader_store::migrate_document_id(&self.paths, &transient, &stable);
                self.stable_index.insert(stable.clone(), stable);
            }
        }
        if !identities.is_empty() {
            if let Ok(mut config) = store::load_config(&self.paths) {
                identities.retain(|(transient, stable)| {
                    config.document_ids.get(transient) != Some(stable)
                });
                if !identities.is_empty() {
                    config.document_ids.extend(identities);
                    let _ = store::save_config(&self.paths, &config);
                }
            }
        }
        Ok(changes)
    }

    /// Insert a pre-built session + document (used by tests; not an IPC entry).
    #[cfg(test)]
    pub fn insert_for_test(
        &mut self,
        id: DocumentId,
        session: DocumentSession,
        document: Document,
    ) {
        self.sessions.insert(
            id,
            OpenSession {
                session,
                document,
                render_revision: 0,
                selection: SelectionMachine::new(),
                interacted: false,
            },
        );
    }

    fn snapshot(&self, id: &DocumentId) -> CommandResult<DocumentSessionSnapshot> {
        let open = self
            .sessions
            .get(id)
            .ok_or_else(|| CommandError::not_open(id.to_string()))?;
        let page_count = open.document.page_count()?;
        let current_page = open.session.current_page;
        let geometry = open.document.page_geometry(current_page)?;
        Ok(DocumentSessionSnapshot {
            document_id: id.to_string(),
            path: open.session.path.clone(),
            page_count,
            current_page: current_page.get(),
            geometry,
            can_go_back: open.session.navigation.can_back(),
            zoom: open.session.zoom.get(),
            theme: open.session.theme,
            background: open.session.background.as_str().to_string(),
            font_family: open.session.font_family.clone(),
            pdf_font_family: open.session.pdf_font_family.clone(),
            foreground: open
                .session
                .foreground
                .as_ref()
                .map(|c| c.as_str().to_string()),
            ui_font_scale: open.session.ui_font_scale.get(),
        })
    }

    /// `close_document` (`design.md:167-171,198-202,521-530`): flush settings
    /// then drop. On flush failure the session is still dropped from the
    /// user's perspective (the tab closes) but a background thread retains
    /// the snapshot and retries; the eventual outcome is reported via
    /// [`poll_flush_outcomes`] so the command layer can emit
    /// `settings:saved` / `settings:save_failed`.
    pub fn close_document(&mut self, id: &DocumentId) -> CommandResult<CloseDocumentResult> {
        let live_id = self.resolve_live_id(id);
        let Some(open) = self.sessions.get(&live_id) else {
            // Session may have already been merged out by stable-id dedup;
            // still drop any stale stable-index entries pointing at it.
            self.stable_index.retain(|_, v| v != &live_id);
            self.identity_aliases
                .retain(|alias, target| alias != id && target != &live_id);
            return Ok(CloseDocumentResult {
                settings_flushed: true,
                warning: None,
            });
        };
        // Drop stable-index entries pointing at this session so future opens
        // don't dedup against a closed tab.
        self.stable_index.retain(|_, v| v != &live_id);
        self.identity_aliases
            .retain(|alias, target| alias != id && target != &live_id);
        let settings = open.settings(&live_id);
        // Keep the render cache on close so re-opening the document is fast
        // (cached page PNGs are served directly from disk without re-rendering).
        self.sessions.remove(&live_id);

        match pdfreader_store::save(&self.paths, &settings) {
            Ok(()) => Ok(CloseDocumentResult {
                settings_flushed: true,
                warning: None,
            }),
            Err(err) => {
                let reason = err.to_string();
                let logger = store::Logger::new(&self.paths);
                let _ = logger.log(
                    store::Level::Error,
                    &format!(
                        "settings save failed for {live_id}: {reason}; background retry started"
                    ),
                );
                self.spawn_flush_retry(live_id.clone(), settings);
                Ok(CloseDocumentResult {
                    settings_flushed: false,
                    warning: Some(CloseWarning::SettingsNotFlushed { reason }),
                })
            }
        }
    }

    /// Flush and close every open session. Used at application exit so that
    /// per-PDF settings are synchronously persisted and any failure is written
    /// to the diagnostic log (`design.md:222`).
    pub fn flush_all(&mut self) -> Vec<(DocumentId, CloseDocumentResult)> {
        let ids: Vec<DocumentId> = self.sessions.keys().cloned().collect();
        let mut results = Vec::new();
        for id in ids {
            let result = self
                .close_document(&id)
                .unwrap_or_else(|err| CloseDocumentResult {
                    settings_flushed: false,
                    warning: Some(CloseWarning::SettingsNotFlushed {
                        reason: err.to_string(),
                    }),
                });
            if !result.settings_flushed {
                let reason = result
                    .warning
                    .as_ref()
                    .map(CloseWarning::reason)
                    .unwrap_or("unknown")
                    .to_string();
                let logger = pdfreader_store::Logger::new(&self.paths);
                let _ = logger.log(
                    pdfreader_store::Level::Error,
                    &format!("exit flush failed for {id}: {reason}"),
                );
            }
            results.push((id, result));
        }
        results
    }

    /// Spawn a background thread that re-attempts the settings save with a
    /// short backoff. Each retry either succeeds (pushing `FlushOutcome::Saved`)
    /// or, after the attempts are exhausted, pushes
    /// `FlushOutcome::Failed { retries_exhausted: true }`.
    fn spawn_flush_retry(&mut self, id: DocumentId, settings: DocumentSettingsV1) {
        // Move-only clone for the thread; the registry keeps the handle so a
        // future `Drop` could join if needed.
        let paths = self.paths.clone();
        let outcomes = self.flush_outcomes.clone();
        let retry_id = id.clone();
        let handle = std::thread::spawn(move || {
            const ATTEMPTS: u32 = 6;
            const STEP_MS: u64 = 150;
            let mut last_err = String::from("no attempts made");
            for attempt in 1..=ATTEMPTS {
                std::thread::sleep(std::time::Duration::from_millis(
                    STEP_MS.saturating_mul(attempt as u64),
                ));
                match pdfreader_store::save(&paths, &settings) {
                    Ok(()) => {
                        push_outcome(&outcomes, FlushOutcome::Saved(retry_id.clone()));
                        return;
                    }
                    Err(err) => {
                        last_err = err.to_string();
                    }
                }
            }
            push_outcome(
                &outcomes,
                FlushOutcome::Failed {
                    id: retry_id,
                    reason: last_err,
                    retries_exhausted: true,
                },
            );
        });
        self.pending_flush_threads.insert(id, handle);
    }

    /// Drain completed background flush outcomes so the command layer can emit
    /// `settings:saved` / `settings:save_failed` (`design.md:194-196`). Also
    /// joins finished handles so the registry does not accumulate them.
    pub fn poll_flush_outcomes(&mut self) -> Vec<FlushOutcome> {
        let finished: Vec<DocumentId> = self
            .pending_flush_threads
            .iter()
            .filter(|(_, h)| h.is_finished())
            .map(|(id, _)| id.clone())
            .collect();
        for id in finished {
            if let Some(handle) = self.pending_flush_threads.remove(&id) {
                let _ = handle.join();
            }
        }
        let mut guard = self.flush_outcomes.lock().expect("flush_outcomes poisoned");
        std::mem::take(&mut *guard)
    }

    pub fn outline(&self, id: &DocumentId) -> CommandResult<Vec<OutlineNode>> {
        let live_id = self.resolve_live_id(id);
        let open = self
            .sessions
            .get(&live_id)
            .ok_or_else(|| CommandError::not_open(id.to_string()))?;
        open.document.outline().map_err(CommandError::from)
    }

    pub fn links(&self, id: &DocumentId, page: PageNumber) -> CommandResult<Vec<LinkAnnotation>> {
        let live_id = self.resolve_live_id(id);
        let open = self
            .sessions
            .get(&live_id)
            .ok_or_else(|| CommandError::not_open(id.to_string()))?;
        open.document.links(page).map_err(CommandError::from)
    }

    pub fn page_geometry(&self, id: &DocumentId, page: PageNumber) -> CommandResult<PageGeometry> {
        let live_id = self.resolve_live_id(id);
        let open = self
            .sessions
            .get(&live_id)
            .ok_or_else(|| CommandError::not_open(id.to_string()))?;
        open.document
            .page_geometry(page)
            .map_err(CommandError::from)
    }

    /// `render_page` (`design.md:148`): render into the cache root and return
    /// a URL + pixel size. The cache root is `StorePaths::cache_dir()`.
    ///
    /// `background` (`#RRGGBB`) is applied as the page's paper colour and
    /// `foreground` as the ink colour at render time; pass `None` for the
    /// native white/black.
    pub fn render_page(
        &mut self,
        id: &DocumentId,
        page: PageNumber,
        scale: f64,
        background: Option<&str>,
        foreground: Option<&str>,
    ) -> CommandResult<RenderResult> {
        let live_id = self.resolve_live_id(id);
        let open = self
            .sessions
            .get_mut(&live_id)
            .ok_or_else(|| CommandError::not_open(id.to_string()))?;
        let bg_color = background.and_then(|hex| {
            pdfreader_core::types::Color::is_valid(hex)
                .then(|| pdfreader_core::types::Color::new(hex.to_string()))
        });
        let fg_color = foreground.and_then(|hex| {
            pdfreader_core::types::Color::is_valid(hex)
                .then(|| pdfreader_core::types::Color::new(hex.to_string()))
        });

        let cache_key = StorePaths::document_component(&live_id);
        let dir = self.paths.cache_dir().join(&cache_key);
        std::fs::create_dir_all(&dir)?;
        // Fold the renderer version, background, and foreground into the cache
        // key. Colour changes produce a new URL so the <img> reloads, while the
        // version prevents an upgraded app from reusing output generated by
        // older rendering semantics.
        let bg_tag = background.unwrap_or("FFFFFF").trim_start_matches('#');
        let fg_tag = foreground.unwrap_or("000000").trim_start_matches('#');
        let name = format!(
            "render-v{RENDER_CACHE_VERSION}-page-{}-scale-{scale}-bg-{bg_tag}-fg-{fg_tag}.png",
            page.get()
        );
        let file = dir.join(&name);
        let cache_url = format!(
            "{}{cache_key}/{name}",
            crate::cache_protocol::CACHE_URL_ROOT
        );

        // Cache hit: if the rendered PNG already exists on disk (from a
        // previous render made by this renderer version with the exact
        // page/scale/bg/fg), skip the expensive pdfium render entirely. Read
        // its pixel dimensions from the PNG header so the frontend gets the
        // right <img> size.
        if file.exists() {
            let (width, height) = read_png_dimensions(&file).unwrap_or((0, 0));
            return Ok(RenderResult {
                cache_url,
                page: page.get(),
                scale,
                width,
                height,
                content_revision: open.render_revision,
            });
        }

        let RenderedPage {
            width,
            height,
            bytes,
            ..
        } = open
            .document
            .render_page(page, scale, bg_color.as_ref(), fg_color.as_ref())?;
        open.render_revision = open.render_revision.saturating_add(1);
        std::fs::write(&file, &bytes)?;
        Ok(RenderResult {
            cache_url,
            page: page.get(),
            scale,
            width,
            height,
            content_revision: open.render_revision,
        })
    }

    pub fn text_layer(&self, id: &DocumentId, page: PageNumber) -> CommandResult<Vec<TextRun>> {
        let live_id = self.resolve_live_id(id);
        let open = self
            .sessions
            .get(&live_id)
            .ok_or_else(|| CommandError::not_open(id.to_string()))?;
        open.document.text_runs(page).map_err(CommandError::from)
    }

    /// `navigate_to` (`design.md:151`): record history and move.
    pub fn navigate_to(
        &mut self,
        id: &DocumentId,
        location: Location,
    ) -> CommandResult<DocumentSessionSnapshot> {
        let live_id = self.resolve_live_id(id);
        let open = self
            .sessions
            .get_mut(&live_id)
            .ok_or_else(|| CommandError::not_open(id.to_string()))?;
        open.session.navigate(location);
        open.interacted = true;
        self.snapshot(&live_id)
    }

    /// `navigation_back` (`design.md:152`).
    pub fn navigation_back(&mut self, id: &DocumentId) -> CommandResult<DocumentSessionSnapshot> {
        let live_id = self.resolve_live_id(id);
        let open = self
            .sessions
            .get_mut(&live_id)
            .ok_or_else(|| CommandError::not_open(id.to_string()))?;
        if open.session.navigation.can_back() {
            open.session.back()?;
            open.interacted = true;
        }
        self.snapshot(&live_id)
    }

    pub fn settings_get(&self, id: &DocumentId) -> CommandResult<DocumentSettingsV1> {
        let live_id = self.resolve_live_id(id);
        let open = self
            .sessions
            .get(&live_id)
            .ok_or_else(|| CommandError::not_open(id.to_string()))?;
        match pdfreader_store::load(&self.paths, &live_id) {
            Ok(s) => Ok(s),
            Err(_) => Ok(open.settings(&live_id)),
        }
    }

    /// `settings_set` (`design.md:154`): update in-memory session state and
    /// persist the new settings to disk so the 500 ms UI debounce actually
    /// lands (`design.md:385-387`).
    pub fn settings_set(
        &mut self,
        id: &DocumentId,
        patch: SettingsPatch,
    ) -> CommandResult<DocumentSettingsV1> {
        let live_id = self.resolve_live_id(id);
        let open = self
            .sessions
            .get_mut(&live_id)
            .ok_or_else(|| CommandError::not_open(id.to_string()))?;
        if let Some(z) = patch.zoom {
            open.session.set_zoom(ZoomLevel::new(z));
        }
        if let Some(t) = patch.theme {
            open.session.set_theme(t);
        }
        if let Some(bg) = &patch.background {
            open.session.set_background(bg.clone());
        }
        if let Some(f) = patch.font_family {
            open.session.set_font_family(f);
        }
        if let Some(f) = patch.pdf_font_family {
            open.session.set_pdf_font_family(f);
        }
        if let Some(fg) = &patch.foreground {
            open.session.set_foreground(fg.clone());
        }
        if let Some(s) = patch.ui_font_scale {
            open.session.set_ui_font_scale(FontScale::new(s));
        }
        if let Some(p) = patch.page {
            open.session
                .scroll_to(Location::new(PageNumber::new(p), 0.0, 0.0));
        }
        open.interacted = true;
        // Persist appearance choices (theme/background/foreground/ui_font_scale)
        // as global app defaults so they survive an app restart and apply to
        // newly opened documents. Page-level settings (page number, pdf font)
        // stay per-document. This is the "app-level settings persistence" so a
        // user who picks dark theme / sepia background / white text once does
        // not have to redo it next launch.
        if patch.theme.is_some()
            || patch.background.is_some()
            || patch.foreground.is_some()
            || patch.ui_font_scale.is_some()
        {
            if let Ok(mut config) = store::load_config(&self.paths) {
                if let Some(t) = patch.theme {
                    config.defaults.theme = t;
                }
                if let Some(bg) = patch.background.as_ref() {
                    config.defaults.background = bg.clone();
                }
                if let Some(fg) = patch.foreground.as_ref() {
                    config.defaults.foreground = fg.clone();
                }
                if let Some(s) = patch.ui_font_scale {
                    config.defaults.ui_font_scale = s;
                }
                let _ = store::save_config(&self.paths, &config);
            }
        }
        let updated = open.settings(&live_id);
        store::save(&self.paths, &updated)?;
        Ok(updated)
    }

    /// `hit_test_selection` (`design.md:150,280,290-300`): map two viewport
    /// points to a character range and return highlight rectangles plus
    /// normalized text.
    ///
    /// Single-page selections resolve both pointer endpoints to exact PDFium
    /// character boundaries, then select the linear character range between
    /// them. This allows part of a same-style line to be selected even though
    /// PDFium exposes that line as one coarse text segment.
    /// Cross-page selections (`design.md:290-300`) take a full-width vertical
    /// band on each spanned page: everything from the anchor line down to the
    /// end of the page on the anchor page, everything on intermediate pages,
    /// and from the top of the page down to the focus line on the focus page.
    /// The per-page text is joined with `\n` so cross-page copies preserve
    /// paragraph breaks. Reverse drags (anchor on a later page than focus) are
    /// normalized to the forward range.
    ///
    /// Header/footer runs (those sitting in the top/bottom
    /// [`HEADER_FOOTER_THRESHOLD`] band of the page, or empty/whitespace-only)
    /// are excluded from the copied text (`design.md:329`). The selection
    /// lifecycle is driven through the per-session [`SelectionMachine`]
    /// (`design.md:290-298`): each call exercises
    /// `start → extend → commit`, the committed range is stored on the
    /// session, and page order is derived from [`normalized_range`] so reverse
    /// drags always produce document-order text.
    ///
    /// All coordinate mapping goes through the rotation-aware
    /// `viewport_to_pdf` matrix from `pdfreader-core`
    /// (`design.md:267-280,767`) so 90/180/270 degree pages select correctly.
    pub fn hit_test_selection(
        &mut self,
        id: &DocumentId,
        anchor: ViewportPoint,
        focus: ViewportPoint,
    ) -> CommandResult<SelectionResult> {
        let live_id = self.resolve_live_id(id);
        let open = self
            .sessions
            .get_mut(&live_id)
            .ok_or_else(|| CommandError::not_open(id.to_string()))?;

        // Drive the per-session selection state machine through one full
        // lifecycle per hit-test call (Idle → Anchored → Extending →
        // Committed). We don't track per-character indices in the IPC layer,
        // so the position's `char_index` is a placeholder (0) — what matters
        // for cross-page ordering is the page number, resolved through
        // `normalized_range` below.
        let anchor_pos = TextPosition {
            page: PageNumber::new(anchor.page),
            char_index: 0,
        };
        let focus_pos = TextPosition {
            page: PageNumber::new(focus.page),
            char_index: 0,
        };
        open.selection.reset();
        open.selection.start(anchor_pos);
        open.selection.extend(focus_pos);
        open.selection.commit();
        open.interacted = true;
        let _range = open
            .selection
            .range()
            .expect("committed selection carries a range");

        let anchor_page = PageNumber::new(anchor.page);
        let focus_page = PageNumber::new(focus.page);

        // Same-page: resolve the pointer endpoints against per-character
        // geometry. PDFium text segments may cover an entire line and are too
        // coarse to distinguish one word from its neighbours.
        if anchor_page == focus_page {
            let geometry = open.document.page_geometry(anchor_page)?;
            let characters = open.document.text_characters(anchor_page)?;
            let anchor_pdf = viewport_point_to_pdf(&anchor, &geometry);
            let focus_pdf = viewport_point_to_pdf(&focus, &geometry);

            // Double-click / single-point selection expands the character under
            // the pointer to its lexical word boundaries.
            if anchor_pdf.x == focus_pdf.x && anchor_pdf.y == focus_pdf.y {
                return Ok(select_word_at_point(
                    &characters,
                    anchor_pdf.x,
                    anchor_pdf.y,
                ));
            }

            return Ok(select_text_between_points(
                &characters,
                anchor_pdf,
                focus_pdf,
                PageFilter {
                    page_height: unrotated_page_height(&geometry),
                    threshold: HEADER_FOOTER_THRESHOLD,
                },
            ));
        }

        // Cross-page selection. Use the selection machine's normalized range
        // so reverse drags produce the same text as forward drags
        // (`design.md:299`).
        let (start_pos, end_pos) = normalized_range(_range);
        let (start_vp, end_vp) = if start_pos.page.get() == anchor.page {
            (anchor, focus)
        } else {
            (focus, anchor)
        };
        let start_page = start_pos.page;
        let end_page = end_pos.page;

        let mut all_rects: Vec<[f64; 4]> = Vec::new();
        let mut page_texts: Vec<String> = Vec::new();

        let mut page = start_page.get();
        while page <= end_page.get() {
            let pn = PageNumber::new(page);
            let geometry = open.document.page_geometry(pn)?;
            let runs = open.document.text_runs(pn)?;

            // The selection band on this page. Boundary pages use the dragged
            // endpoint to delimit one edge; intermediate pages are full-page.
            let (left, right, bottom, top) = if page == start_page.get() {
                let start_pdf = viewport_point_to_pdf(&start_vp, &geometry);
                (0.0, geometry.width_pt, 0.0, start_pdf.y)
            } else if page == end_page.get() {
                let end_pdf = viewport_point_to_pdf(&end_vp, &geometry);
                (0.0, geometry.width_pt, end_pdf.y, geometry.height_pt)
            } else {
                (0.0, geometry.width_pt, 0.0, geometry.height_pt)
            };

            let page_result = collect_page_selection(
                &runs,
                SelectionBand {
                    left,
                    right,
                    bottom,
                    top,
                },
                Some(pn),
                PageFilter {
                    page_height: unrotated_page_height(&geometry),
                    threshold: HEADER_FOOTER_THRESHOLD,
                },
            );
            all_rects.extend(page_result.rects);
            if !page_result.text.is_empty() {
                page_texts.push(page_result.text);
            }
            page += 1;
        }

        Ok(SelectionResult {
            rects: all_rects,
            text: page_texts.join("\n"),
        })
    }

    /// `copy_text` (`design.md:288`): write text to the OS clipboard.
    pub fn copy_text(&mut self, _id: &DocumentId, text: String) -> CommandResult<()> {
        let clipboard = match &mut self.clipboard {
            Some(clipboard) => clipboard,
            slot @ None => slot.insert(pdfreader_platform::OsClipboard::new()?),
        };
        pdfreader_platform::Clipboard::set_text(clipboard, &text)?;
        Ok(())
    }

    /// Return the recent-documents list from `config.json`
    /// (`design.md:182-186,359`), newest first. A missing or unreadable config
    /// yields an empty list rather than an error so the UI can always render
    /// the panel.
    pub fn recent(&self) -> Vec<pdfreader_store::RecentDocument> {
        store::load_config(&self.paths).unwrap_or_default().recent
    }
}

/// Read the pixel dimensions from a PNG file's IHDR chunk (bytes 16-24).
/// Returns (width, height). Used by the render cache hit path to avoid a full
/// image decode just to get the <img> size.
fn read_png_dimensions(path: &std::path::Path) -> Option<(u32, u32)> {
    let data = std::fs::read(path).ok()?;
    // PNG signature is 8 bytes, then IHDR chunk: 4 length + 4 type + 4 width + 4 height.
    if data.len() < 24 {
        return None;
    }
    let width = u32::from_be_bytes([data[16], data[17], data[18], data[19]]);
    let height = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
    Some((width, height))
}

fn push_outcome(
    outcomes: &std::sync::Arc<std::sync::Mutex<Vec<FlushOutcome>>>,
    outcome: FlushOutcome,
) {
    let mut guard = outcomes.lock().expect("flush_outcomes poisoned");
    guard.push(outcome);
}

/// Return the page height in the unrotated user-space coordinate system.
/// `pdfium` reports `width_pt`/`height_pt` already swapped for 90°/270°
/// rotations, but text runs come back in unrotated user space, so the
/// header/footer band comparison must use the unrotated height.
fn unrotated_page_height(geometry: &PageGeometry) -> f64 {
    match geometry.rotation {
        90 | 270 => geometry.width_pt,
        _ => geometry.height_pt,
    }
}

/// Band on a single page that the selection marquee covers.
struct SelectionBand {
    left: f64,
    right: f64,
    bottom: f64,
    top: f64,
}

/// Parameters that govern header/footer exclusion for one page's runs.
struct PageFilter {
    page_height: f64,
    threshold: f64,
}

/// Resolve a point to the nearest character on the same visual line.
fn character_at_point(characters: &[TextRun], x: f64, y: f64) -> Option<usize> {
    characters
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| distance_to_rect(a, x, y).total_cmp(&distance_to_rect(b, x, y)))
        .map(|(index, _)| index)
}

/// Euclidean distance from a point to a character rectangle. Points inside
/// the rectangle have distance zero.
fn distance_to_rect(character: &TextRun, x: f64, y: f64) -> f64 {
    let dx = if x < character.left {
        character.left - x
    } else if x > character.right {
        x - character.right
    } else {
        0.0
    };
    let dy = if y < character.bottom {
        character.bottom - y
    } else if y > character.top {
        y - character.top
    } else {
        0.0
    };
    dx.hypot(dy)
}

/// Map a pointer point to a half-open character insertion index. The nearest
/// glyph's horizontal midpoint determines whether the insertion point sits
/// before or after it.
fn insertion_index_at_point(characters: &[TextRun], x: f64, y: f64) -> Option<usize> {
    let vertical_distance = |character: &TextRun| {
        if y < character.bottom {
            character.bottom - y
        } else if y > character.top {
            y - character.top
        } else {
            0.0
        }
    };
    let nearest_index = characters
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            vertical_distance(a)
                .total_cmp(&vertical_distance(b))
                .then_with(|| distance_to_rect(a, x, y).total_cmp(&distance_to_rect(b, x, y)))
        })
        .map(|(index, _)| index)?;
    let nearest = &characters[nearest_index];
    let line_characters: Vec<&TextRun> = characters
        .iter()
        .filter(|candidate| candidate.top >= nearest.bottom && candidate.bottom <= nearest.top)
        .collect();
    let character = line_characters.into_iter().min_by(|a, b| {
        let distance_x = |candidate: &TextRun| {
            if x < candidate.left {
                candidate.left - x
            } else if x > candidate.right {
                x - candidate.right
            } else {
                0.0
            }
        };
        distance_x(a).total_cmp(&distance_x(b))
    })?;
    let midpoint = (character.left + character.right) / 2.0;
    Some(if x <= midpoint {
        character.char_start
    } else {
        character.char_end
    })
}

fn is_word_character(text: &str) -> bool {
    !text.is_empty()
        && text.chars().all(|character| {
            character.is_alphanumeric()
                || character == '_'
                || (!character.is_ascii() && !character.is_whitespace())
        })
}

/// Double-click word selection based on per-character geometry. Unlike a
/// PDFium text segment, this cannot accidentally expand to the whole line.
fn select_word_at_point(characters: &[TextRun], x: f64, y: f64) -> SelectionResult {
    let Some(hit) = character_at_point(characters, x, y) else {
        return empty_selection();
    };
    if distance_to_rect(&characters[hit], x, y) > 4.0
        || characters[hit].text.chars().all(char::is_whitespace)
    {
        return empty_selection();
    }

    let mut start = hit;
    let mut end = hit + 1;
    if is_word_character(&characters[hit].text) {
        while start > 0
            && characters[start - 1].char_end == characters[start].char_start
            && is_word_character(&characters[start - 1].text)
        {
            start -= 1;
        }
        while end < characters.len()
            && characters[end - 1].char_end == characters[end].char_start
            && is_word_character(&characters[end].text)
        {
            end += 1;
        }
    }
    selection_from_character_range(
        characters,
        characters[start].char_start,
        characters[end - 1].char_end,
        None,
    )
}

/// Select the linear PDF character range between two pointer endpoints.
fn select_text_between_points(
    characters: &[TextRun],
    anchor: PdfPoint,
    focus: PdfPoint,
    filter: PageFilter,
) -> SelectionResult {
    let Some(anchor_index) = insertion_index_at_point(characters, anchor.x, anchor.y) else {
        return empty_selection();
    };
    let Some(focus_index) = insertion_index_at_point(characters, focus.x, focus.y) else {
        return empty_selection();
    };
    let (start, end) = if anchor_index <= focus_index {
        (anchor_index, focus_index)
    } else {
        (focus_index, anchor_index)
    };
    selection_from_character_range(characters, start, end, Some(filter))
}

fn selection_from_character_range(
    characters: &[TextRun],
    start: usize,
    end: usize,
    filter: Option<PageFilter>,
) -> SelectionResult {
    if start == end {
        return empty_selection();
    }
    let selected: Vec<&TextRun> = characters
        .iter()
        .filter(|character| character.char_start < end && character.char_end > start)
        .collect();
    let text = selected
        .iter()
        .filter(|character| {
            filter.as_ref().is_none_or(|page_filter| {
                !is_header_or_footer(
                    character.bottom,
                    character.top,
                    page_filter.page_height,
                    page_filter.threshold,
                    "visible character",
                )
            })
        })
        .map(|character| character.text.as_str())
        .collect::<String>()
        .trim()
        .to_string();
    SelectionResult {
        rects: merge_character_rects(&selected),
        text,
    }
}

/// Merge adjacent selected glyphs on the same baseline into one highlight
/// rectangle. This keeps the DOM overlay proportional to line count rather
/// than character count.
fn merge_character_rects(characters: &[&TextRun]) -> Vec<[f64; 4]> {
    let mut rects: Vec<[f64; 4]> = Vec::new();
    for character in characters {
        if let Some(current) = rects.last_mut() {
            let same_line = character.top >= current[1] && character.bottom <= current[3];
            if same_line {
                current[0] = current[0].min(character.left);
                current[1] = current[1].min(character.bottom);
                current[2] = current[2].max(character.right);
                current[3] = current[3].max(character.top);
                continue;
            }
        }
        rects.push([
            character.left,
            character.bottom,
            character.right,
            character.top,
        ]);
    }
    rects
}

fn empty_selection() -> SelectionResult {
    SelectionResult {
        rects: Vec::new(),
        text: String::new(),
    }
}

/// Collect the runs on a single page that intersect the PDF-space
/// [`SelectionBand`], returning highlight rects (in PDF coords) and the
/// joined text. When `page` is `Some`, every rect is tagged with that page so
/// cross-page callers can keep rect→page attribution; the rect format stays
/// `[left, bottom, right, top]` for UI compatibility.
///
/// Runs sitting in the header/footer margin (top/bottom `threshold` fraction
/// of `page_height`) or consisting only of whitespace are excluded from the
/// copied text (`design.md:329`), but their rects are still returned so the
/// highlight overlay can render the full marquee.
fn collect_page_selection(
    runs: &[TextRun],
    band: SelectionBand,
    _page: Option<PageNumber>,
    filter: PageFilter,
) -> SelectionResult {
    let mut selected: Vec<&TextRun> = Vec::new();
    for run in runs {
        if run.right >= band.left
            && run.left <= band.right
            && run.top >= band.bottom
            && run.bottom <= band.top
        {
            selected.push(run);
        }
    }
    // Header/footer runs are dropped from the copied text but kept in the
    // highlight rects so the selection rectangle matches what the user drew.
    let text: String = selected
        .iter()
        .filter(|r| {
            !is_header_or_footer(
                r.bottom,
                r.top,
                filter.page_height,
                filter.threshold,
                &r.text,
            )
        })
        .map(|r| r.text.as_str())
        .collect::<String>()
        .trim()
        .to_string();
    let rects: Vec<[f64; 4]> = selected
        .iter()
        .map(|r| [r.left, r.bottom, r.right, r.top])
        .collect();
    SelectionResult { rects, text }
}

/// Map a UI viewport point to PDF user-space coordinates.
///
/// The UI sends CSS-pixel pointer positions together with the displayed page
/// size (`viewport_width`/`viewport_height`). PDFium's `PageGeometry` reports
/// the **displayed** (post-rotation) dimensions and the `/Rotate` value, while
/// text runs live in the **native** (unrotated) PDF user space. We therefore
/// reconstruct the native page size (swapping extents for 90/270 degree pages)
/// and feed it to the rotation-aware matrix from `pdfreader-core`
/// (`design.md:267-280,767`), which handles 0/90/180/270 in one code path.
fn viewport_point_to_pdf(p: &ViewportPoint, geometry: &PageGeometry) -> PdfPoint {
    let rotation = geometry.rotation as f64;
    // Recover native (unrotated) page extents from the displayed geometry.
    let (native_w, native_h) = if matches!(geometry.rotation, 90 | 270) {
        (geometry.height_pt, geometry.width_pt)
    } else {
        (geometry.width_pt, geometry.height_pt)
    };
    // Matrix viewport space is the zoomed display rectangle.
    let (vw, vh) = pdfreader_core::page_viewport_size(rotation, native_w, native_h, p.zoom);
    // Normalize from the UI's CSS rectangle to the matrix viewport rectangle.
    let matrix_x = if p.viewport_width > 0.0 {
        p.x * vw / p.viewport_width
    } else {
        p.x
    };
    let matrix_y = if p.viewport_height > 0.0 {
        p.y * vh / p.viewport_height
    } else {
        p.y
    };
    let core_vp = pdfreader_core::geometry::ViewportPoint {
        page: PageNumber::new(p.page),
        x: matrix_x,
        y: matrix_y,
        zoom: p.zoom,
    };
    pdfreader_core::viewport_to_pdf(core_vp, native_w, native_h, rotation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdfreader_core::types::{Color, DocumentId, PageNumber, Theme, ZoomLevel};

    fn pdfium_ready() -> bool {
        std::env::var("PDFIUM_DYNAMIC_LIB_PATH").is_ok()
    }

    fn temp_home() -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "pdfreader-tauri-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            COUNTER.fetch_add(1, Ordering::SeqCst),
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn text_character(index: usize, value: char, x: f64, y: f64) -> TextRun {
        TextRun {
            text: value.to_string(),
            page: PageNumber::new(1),
            left: x,
            bottom: y,
            right: x + 10.0,
            top: y + 10.0,
            char_start: index,
            char_end: index + 1,
        }
    }

    fn character_line(text: &str, y: f64) -> Vec<TextRun> {
        text.chars()
            .enumerate()
            .map(|(index, value)| text_character(index, value, index as f64 * 10.0, y))
            .collect()
    }

    #[test]
    fn character_hit_test_selects_exact_words_and_normalizes_reverse_drag() {
        let characters = character_line("one two three", 100.0);
        let filter = || PageFilter {
            page_height: 842.0,
            threshold: HEADER_FOOTER_THRESHOLD,
        };
        let point = |x| PdfPoint { x, y: 105.0 };

        let one_word = select_text_between_points(&characters, point(41.0), point(69.0), filter());
        assert_eq!(one_word.text, "two");
        assert_eq!(one_word.rects, vec![[40.0, 100.0, 70.0, 110.0]]);

        let multiple_words =
            select_text_between_points(&characters, point(41.0), point(129.0), filter());
        assert_eq!(multiple_words.text, "two three");

        let reverse = select_text_between_points(&characters, point(129.0), point(41.0), filter());
        assert_eq!(reverse.text, multiple_words.text);
        assert_eq!(reverse.rects, multiple_words.rects);
    }

    #[test]
    fn insertion_hit_test_chooses_line_before_horizontal_proximity() {
        let mut characters = character_line("top", 100.0);
        characters.extend(
            character_line("lower line", 80.0)
                .into_iter()
                .map(|mut character| {
                    character.char_start += 4;
                    character.char_end += 4;
                    character
                }),
        );

        assert_eq!(
            insertion_index_at_point(&characters, 500.0, 105.0),
            Some(3),
            "a release in the top line's right margin must stay on that line",
        );
    }

    #[test]
    fn close_preserves_render_cache_for_reopen() {
        // The render cache is intentionally NOT deleted on close, so that
        // re-opening the document serves cached page PNGs from disk without
        // re-rendering.
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("cacheclose.pdf");
        pdfreader_testkit::single_page_text(&pdf, "cache me").unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let snap = reg.open(&pdf, None).unwrap();
        let id = DocumentId::new(snap.document_id.clone());
        reg.render_page(&id, PageNumber::new(1), 1.0, None, None)
            .unwrap();

        let cache_dir = home.join("cache").join(StorePaths::document_component(&id));
        assert!(cache_dir.exists(), "cache dir should exist after render");

        let closed = reg.close_document(&id).unwrap();
        assert!(closed.settings_flushed);

        // Cache must survive close.
        assert!(
            cache_dir.exists(),
            "cache dir should be preserved after close"
        );

        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn open_then_close_roundtrips_settings() {
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("a.pdf");
        pdfreader_testkit::single_page_text(&pdf, "hi").unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let snap = reg.open(&pdf, None).unwrap();
        let id = DocumentId::new(snap.document_id.clone());
        assert_eq!(snap.page_count, 1);
        assert!(reg.contains(&id));

        let closed = reg.close_document(&id).unwrap();
        assert!(closed.settings_flushed, "settings should flush on close");
        assert!(!reg.contains(&id));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn open_dedupes_existing_session() {
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("dup.pdf");
        pdfreader_testkit::multi_page_text(&pdf, 3).unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let first = reg.open(&pdf, Some(1)).unwrap();
        let second = reg.open(&pdf, Some(3)).unwrap();
        assert_eq!(first.document_id, second.document_id);
        assert_eq!(reg.len(), 1);
        assert_eq!(second.current_page, 3);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn open_dedupes_by_path_when_mtime_changes() {
        // design.md:338 — path-based dedup must run before transient-id dedup
        // so the same absolute path stays a single tab even when mtime (and
        // therefore TransientDocumentId) changes between the two opens.
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("mtime-dedup.pdf");
        pdfreader_testkit::multi_page_text(&pdf, 3).unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let first = reg.open(&pdf, Some(1)).unwrap();

        // Bump mtime far into the future so transient_id_for_path (which hashes
        // path + size + mtime) would compute a different id on the next open.
        let future = std::time::SystemTime::now() + std::time::Duration::from_secs(86_400 * 365);
        let times = std::fs::FileTimes::new().set_modified(future);
        let _ = std::fs::File::options()
            .write(true)
            .open(&pdf)
            .and_then(|f| f.set_times(times));

        let second = reg.open(&pdf, Some(2)).unwrap();
        assert_eq!(
            first.document_id, second.document_id,
            "path-based dedup must keep the same tab even when mtime changed"
        );
        assert_eq!(reg.len(), 1, "no second tab should have been opened");
        assert_eq!(second.current_page, 2);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn navigate_and_back_round_trip() {
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("nav.pdf");
        pdfreader_testkit::multi_page_text(&pdf, 5).unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let start = reg.open(&pdf, Some(1)).unwrap();
        let id = DocumentId::new(start.document_id.clone());
        assert!(!start.can_go_back);

        let moved = reg
            .navigate_to(&id, Location::new(PageNumber::new(4), 0.0, 0.0))
            .unwrap();
        assert_eq!(moved.current_page, 4);
        assert!(moved.can_go_back);

        let back = reg.navigation_back(&id).unwrap();
        assert_eq!(back.current_page, 1);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn render_page_writes_cache_file() {
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("r.pdf");
        pdfreader_testkit::single_page_text(&pdf, "render").unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let snap = reg.open(&pdf, None).unwrap();
        let id = DocumentId::new(snap.document_id.clone());
        let result = reg
            .render_page(&id, PageNumber::new(1), 1.0, None, None)
            .unwrap();
        assert!(
            result
                .cache_url
                .starts_with(crate::cache_protocol::CACHE_URL_ROOT),
            "cache_url must use Tauri's scoped custom protocol shape, got: {}",
            result.cache_url
        );
        assert!(result.cache_url.ends_with(".png"));
        assert!(result.width > 0);
        // The actual PNG must exist under the cache root for the protocol to
        // be able to serve it.
        let expected_file = home
            .join("cache")
            .join(StorePaths::document_component(&id))
            .join("render-v4-page-1-scale-1-bg-FFFFFF-fg-000000.png");
        assert!(
            expected_file.exists(),
            "expected cached PNG at {expected_file:?}"
        );
        let cache_root = home.join("cache");
        let resolved = crate::cache_protocol::resolve(&cache_root, &result.cache_url);
        assert!(
            matches!(resolved, crate::cache_protocol::CacheResolution::Bytes(bytes) if bytes.starts_with(b"\x89PNG\r\n\x1a\n"))
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn render_page_background_changes_cache_key_and_pixels() {
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("blank.pdf");
        pdfreader_testkit::blank_pages(&pdf, 1).unwrap();
        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let snap = reg.open(&pdf, None).unwrap();
        let id = DocumentId::new(snap.document_id.clone());
        let white = reg
            .render_page(&id, PageNumber::new(1), 1.0, Some("#FFFFFF"), None)
            .unwrap();
        let red = reg
            .render_page(&id, PageNumber::new(1), 1.0, Some("#FF0000"), None)
            .unwrap();
        assert_ne!(white.cache_url, red.cache_url, "background must change URL");
        assert!(
            red.cache_url.ends_with("bg-FF0000-fg-000000.png"),
            "got {}",
            red.cache_url
        );
        // The red render must actually differ from the white render — proving
        // the paper colour reached PDFium rather than being ignored.
        let white_bytes = std::fs::read(
            home.join("cache")
                .join(StorePaths::document_component(&id))
                .join("render-v4-page-1-scale-1-bg-FFFFFF-fg-000000.png"),
        )
        .unwrap();
        let red_bytes = std::fs::read(
            home.join("cache")
                .join(StorePaths::document_component(&id))
                .join("render-v4-page-1-scale-1-bg-FF0000-fg-000000.png"),
        )
        .unwrap();
        assert_ne!(white_bytes, red_bytes, "background must alter the bitmap");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn render_page_ignores_legacy_cache_entries() {
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("legacy-cache.pdf");
        pdfreader_testkit::single_page_text(&pdf, "fresh render").unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let snap = reg.open(&pdf, None).unwrap();
        let id = DocumentId::new(snap.document_id.clone());
        let cache_dir = home.join("cache").join(StorePaths::document_component(&id));
        std::fs::create_dir_all(&cache_dir).unwrap();
        std::fs::write(
            cache_dir.join("page-1-scale-1-bg-FFFFFF-fg-000000.png"),
            b"stale renderer output",
        )
        .unwrap();
        std::fs::write(
            cache_dir.join("render-v3-page-1-scale-1-bg-FFFFFF-fg-000000.png"),
            b"stale v3 renderer output",
        )
        .unwrap();

        let result = reg
            .render_page(&id, PageNumber::new(1), 1.0, None, None)
            .unwrap();

        assert!(
            result.cache_url.contains("/render-v4-page-1-"),
            "renderer changes must use a new cache namespace, got: {}",
            result.cache_url
        );
        assert!(result.width > 0);
        assert!(
            cache_dir
                .join("render-v4-page-1-scale-1-bg-FFFFFF-fg-000000.png")
                .exists(),
            "a fresh versioned render must be written"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn outline_and_text_layer_serve_from_open_document() {
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("o.pdf");
        pdfreader_testkit::outline_pdf(
            &pdf,
            3,
            &[pdfreader_testkit::OutlineSpec {
                title: "A",
                page: 1,
            }],
        )
        .unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let snap = reg.open(&pdf, None).unwrap();
        let id = DocumentId::new(snap.document_id.clone());
        let outline = reg.outline(&id).unwrap();
        assert_eq!(outline.len(), 1);
        let runs = reg.text_layer(&id, PageNumber::new(1)).unwrap();
        assert!(!runs.is_empty());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn settings_set_updates_session_state() {
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("s.pdf");
        pdfreader_testkit::multi_page_text(&pdf, 3).unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let snap = reg.open(&pdf, None).unwrap();
        let id = DocumentId::new(snap.document_id.clone());

        let updated = reg
            .settings_set(
                &id,
                SettingsPatch {
                    page: None,
                    zoom: Some(2.0),
                    theme: Some(Theme::Dark),
                    background: Some(Color::new("#101010".to_string())),
                    font_family: Some(Some("Inter".to_string())),
                    pdf_font_family: None,
                    foreground: None,
                    ui_font_scale: Some(1.1),
                },
            )
            .unwrap();
        assert_eq!(updated.reading.zoom, ZoomLevel::new(2.0));
        assert_eq!(updated.reading.theme, Theme::Dark);
        assert_eq!(updated.reading.background.as_str(), "#101010");

        // The settings_set call must have flushed to disk, not just memory.
        let loaded = store::load(&reg.paths, &id).unwrap();
        assert_eq!(loaded.reading.zoom, ZoomLevel::new(2.0));
        assert_eq!(loaded.reading.theme, Theme::Dark);

        let updated = reg
            .settings_set(
                &id,
                SettingsPatch {
                    page: Some(2),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(updated.reading.page, PageNumber::new(2));
        assert_eq!(updated.reading.zoom, ZoomLevel::new(2.0));
        assert_eq!(
            store::load(&reg.paths, &id).unwrap().reading,
            updated.reading
        );
        assert!(!reg.snapshot(&id).unwrap().can_go_back);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn settings_set_persists_appearance_as_global_defaults() {
        // App-level settings: theme/background/foreground/ui_font_scale chosen
        // via settings_set must also land in config.json's `defaults`, so they
        // survive an app restart and apply to newly opened documents.
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("g.pdf");
        pdfreader_testkit::single_page_text(&pdf, "global").unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let snap = reg.open(&pdf, None).unwrap();
        let id = DocumentId::new(snap.document_id.clone());
        reg.settings_set(
            &id,
            SettingsPatch {
                page: None,
                zoom: None,
                theme: Some(Theme::Dark),
                background: Some(Color::new("#1a1a2e".to_string())),
                font_family: None,
                pdf_font_family: None,
                foreground: Some(Some(Color::new("#EEEEEE".to_string()))),
                ui_font_scale: Some(1.2),
            },
        )
        .unwrap();

        // config.json defaults must reflect the appearance choices.
        let config = store::load_config(&reg.paths).unwrap();
        assert_eq!(config.defaults.theme, Theme::Dark);
        assert_eq!(config.defaults.background.as_str(), "#1a1a2e");
        assert_eq!(
            config.defaults.foreground.as_ref().map(|c| c.as_str()),
            Some("#EEEEEE")
        );
        assert!((config.defaults.ui_font_scale - 1.2).abs() < 1e-9);

        // A NEW document opened afterwards must inherit these defaults.
        let pdf2 = dir.path().join("g2.pdf");
        pdfreader_testkit::single_page_text(&pdf2, "global2").unwrap();
        let snap2 = reg.open(&pdf2, None).unwrap();
        assert_eq!(snap2.theme, Theme::Dark);
        assert_eq!(snap2.background, "#1a1a2e");
        assert_eq!(snap2.foreground.as_deref(), Some("#EEEEEE"));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn open_records_recent_document_and_applies_global_defaults() {
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("recent.pdf");
        pdfreader_testkit::single_page_text(&pdf, "recent").unwrap();

        let home = temp_home();
        // Seed global defaults so we can tell they are applied.
        let paths = StorePaths::new(home.clone());
        let _ = paths.ensure_dirs();
        let mut cfg = store::load_config(&paths).unwrap_or_default();
        cfg.defaults.theme = Theme::Dark;
        cfg.defaults.background = Color::new("#222222".to_string());
        store::save_config(&paths, &cfg).unwrap();

        let mut reg = SessionRegistry::with_home(home.clone());
        let snap = reg.open(&pdf, None).unwrap();
        assert_eq!(snap.theme, Theme::Dark);
        assert_eq!(snap.background, "#222222");

        let cfg = store::load_config(&reg.paths).unwrap();
        assert_eq!(cfg.recent.len(), 1);
        assert_eq!(cfg.recent[0].path, pdf);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn recent_returns_config_recent_list() {
        // design.md:182-186,359 — the App Shell reads the recent-documents
        // list via list_recent, which delegates to SessionRegistry::recent.
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("recent-list.pdf");
        pdfreader_testkit::single_page_text(&pdf, "recent list").unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let _snap = reg.open(&pdf, None).unwrap();

        // After opening, recent() must surface the file at the front.
        let recent = reg.recent();
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].path, pdf);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn hit_test_selection_returns_text_and_rects() {
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("sel.pdf");
        pdfreader_testkit::single_page_text(&pdf, "select this text").unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let snap = reg.open(&pdf, None).unwrap();
        let id = DocumentId::new(snap.document_id.clone());

        let anchor = ViewportPoint {
            page: 1,
            x: 0.0,
            y: 0.0,
            zoom: 1.0,
            viewport_width: snap.geometry.width_pt,
            viewport_height: snap.geometry.height_pt,
        };
        let focus = ViewportPoint {
            page: 1,
            x: snap.geometry.width_pt,
            y: snap.geometry.height_pt,
            zoom: 1.0,
            viewport_width: snap.geometry.width_pt,
            viewport_height: snap.geometry.height_pt,
        };
        let result = reg.hit_test_selection(&id, anchor, focus).unwrap();
        assert!(
            result.text.contains("select") || result.text.contains("this"),
            "expected selected text, got: {}",
            result.text
        );
        assert!(!result.rects.is_empty());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn hit_test_selection_targets_one_or_more_words_within_a_line() {
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("word-selection.pdf");
        pdfreader_testkit::single_page_text(&pdf, "select this text").unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let snap = reg.open(&pdf, None).unwrap();
        let id = DocumentId::new(snap.document_id.clone());
        let characters = reg
            .sessions
            .get(&id)
            .unwrap()
            .document
            .text_characters(PageNumber::new(1))
            .unwrap();
        let character = |index: usize| {
            characters
                .iter()
                .find(|character| character.char_start == index)
                .unwrap()
        };
        let pointer = |character: &TextRun, before: bool| {
            let x = if before {
                character.left + (character.right - character.left) * 0.1
            } else {
                character.right - (character.right - character.left) * 0.1
            };
            let pdf_y = (character.bottom + character.top) / 2.0;
            ViewportPoint {
                page: 1,
                x,
                y: snap.geometry.height_pt - pdf_y,
                zoom: 1.0,
                viewport_width: snap.geometry.width_pt,
                viewport_height: snap.geometry.height_pt,
            }
        };

        let this_start = pointer(character(7), true);
        let this_end = pointer(character(10), false);
        let one_word = reg.hit_test_selection(&id, this_start, this_end).unwrap();
        assert_eq!(one_word.text, "this");
        assert_eq!(one_word.rects.len(), 1);

        let text_end = pointer(character(15), false);
        let multiple_words = reg.hit_test_selection(&id, this_start, text_end).unwrap();
        assert_eq!(multiple_words.text, "this text");
        assert_eq!(multiple_words.rects.len(), 1);

        let reverse = reg.hit_test_selection(&id, text_end, this_start).unwrap();
        assert_eq!(reverse.text, multiple_words.text);
        assert_eq!(reverse.rects, multiple_words.rects);

        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn hit_test_selection_on_rotated_page_returns_text() {
        // design.md:767 — hit_test_selection must use the rotation-aware
        // viewport_to_pdf matrix so 90/180/270 degree pages select correctly.
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        for degrees in [90_i32, 180, 270] {
            let dir = tempfile::tempdir().unwrap();
            let pdf = dir.path().join(format!("rot{degrees}.pdf"));
            pdfreader_testkit::rotated_page_pdf(&pdf, degrees).unwrap();

            let home = temp_home();
            let mut reg = SessionRegistry::with_home(home.clone());
            let snap = reg.open(&pdf, None).unwrap();
            let id = DocumentId::new(snap.document_id.clone());
            assert_eq!(
                snap.geometry.rotation, degrees as u16,
                "fixture must report the requested rotation"
            );

            // Select the entire displayed page by covering the full viewport
            // rectangle. The whole-page selection must recover the page's text
            // regardless of rotation; a broken matrix misses every run.
            let (vw, vh) = pdfreader_core::page_viewport_size(
                degrees as f64,
                snap.geometry.width_pt,
                snap.geometry.height_pt,
                1.0,
            );
            let full = |x: f64, y: f64| -> ViewportPoint {
                ViewportPoint {
                    page: 1,
                    x,
                    y,
                    zoom: 1.0,
                    viewport_width: vw,
                    viewport_height: vh,
                }
            };
            let result = reg
                .hit_test_selection(&id, full(0.0, 0.0), full(vw, vh))
                .unwrap_or_else(|e| panic!("hit_test failed for rot {degrees}: {e}"));
            assert!(
                !result.text.is_empty(),
                "rot {degrees}: expected selected text, got empty; rects={:?}",
                result.rects
            );
            assert!(
                !result.rects.is_empty(),
                "rot {degrees}: expected highlight rects"
            );
            let _ = std::fs::remove_dir_all(&home);
        }
    }

    #[test]
    fn hit_test_selection_across_two_pages_combines_text() {
        // design.md:290-300 — cross-page selection must include runs from every
        // page spanned by anchor→focus, joining each page's text with a newline.
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("multi.pdf");
        pdfreader_testkit::multi_page_text(&pdf, 2).unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let snap = reg.open(&pdf, None).unwrap();
        let id = DocumentId::new(snap.document_id.clone());
        assert_eq!(snap.page_count, 2, "fixture must have 2 pages");

        let w = snap.geometry.width_pt;
        let h = snap.geometry.height_pt;
        // Anchor at the top-left of page 1, focus at the bottom-right of page 2.
        // Both points use a full-page viewport so the whole of each page is hit.
        let top_left = |page: usize| ViewportPoint {
            page,
            x: 0.0,
            y: 0.0,
            zoom: 1.0,
            viewport_width: w,
            viewport_height: h,
        };
        let bottom_right = |page: usize| ViewportPoint {
            page,
            x: w,
            y: h,
            zoom: 1.0,
            viewport_width: w,
            viewport_height: h,
        };

        let result = reg
            .hit_test_selection(&id, top_left(1), bottom_right(2))
            .expect("cross-page hit_test must succeed");
        assert!(
            result.text.contains("Page 1"),
            "expected page-1 text in cross-page selection, got: {:?}",
            result.text
        );
        assert!(
            result.text.contains("Page 2"),
            "expected page-2 text in cross-page selection, got: {:?}",
            result.text
        );
        assert!(
            result.text.contains('\n'),
            "expected a newline between pages, got: {:?}",
            result.text
        );
        assert!(
            !result.rects.is_empty(),
            "expected highlight rects from both pages"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn hit_test_selection_reverse_drag_across_pages_normalizes() {
        // design.md:299 — reverse drags (anchor on a later page than focus) must
        // normalize to the same forward range, never empty.
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("multi-rev.pdf");
        pdfreader_testkit::multi_page_text(&pdf, 2).unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let snap = reg.open(&pdf, None).unwrap();
        let id = DocumentId::new(snap.document_id.clone());

        let w = snap.geometry.width_pt;
        let h = snap.geometry.height_pt;
        let mk = |page: usize, x: f64, y: f64| ViewportPoint {
            page,
            x,
            y,
            zoom: 1.0,
            viewport_width: w,
            viewport_height: h,
        };

        // Anchor on page 2, focus on page 1 — backwards drag.
        let backward = reg
            .hit_test_selection(&id, mk(2, w, h), mk(1, 0.0, 0.0))
            .expect("reverse cross-page hit_test must succeed");
        // Forward drag over the same endpoints.
        let forward = reg
            .hit_test_selection(&id, mk(1, 0.0, 0.0), mk(2, w, h))
            .expect("forward cross-page hit_test must succeed");

        assert_eq!(
            backward.text, forward.text,
            "reverse drag must normalize to the same text as forward"
        );
        assert_eq!(
            backward.rects.len(),
            forward.rects.len(),
            "reverse drag must normalize to the same rect count"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn stable_identity_computation_migrates_session_and_settings() {
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("stable.pdf");
        pdfreader_testkit::multi_page_text(&pdf, 3).unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let snap = reg.open(&pdf, None).unwrap();
        let transient = DocumentId::new(snap.document_id.clone());

        // Save settings under the transient id so migration has something to move.
        let flushed = reg.close_document(&transient).unwrap();
        assert!(flushed.settings_flushed);

        // Re-open the same file so a new transient session is created; the
        // background thread will compute the stable id and migrate settings.
        let _ = reg.open(&pdf, None);

        // Poll until the background thread finishes.
        let mut attempts = 0;
        let changes = loop {
            attempts += 1;
            let c = reg.poll_identity_changes().unwrap();
            if !c.is_empty() || attempts > 50 {
                break c;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        assert!(
            !changes.is_empty(),
            "expected identity change after stable id computation"
        );

        let (_, stable) = &changes[0];
        assert!(reg.contains(&stable.0));

        // The migrated settings file should exist under the stable id.
        let loaded = pdfreader_store::load(&reg.paths, &stable.0).unwrap();
        assert_eq!(loaded.document_id.to_string(), stable.0.to_string());

        reg.settings_set(
            &stable.0,
            SettingsPatch {
                page: Some(2),
                ..Default::default()
            },
        )
        .unwrap();
        reg.close_document(&stable.0).unwrap();
        let paths = StorePaths::new(home.clone());
        let mut config = store::load_config(&paths).unwrap();
        assert_eq!(
            config.document_ids.get(&transient.to_string()),
            Some(&stable.0)
        );
        let reopened = SessionRegistry::with_home(home.clone())
            .open(&pdf, None)
            .unwrap();
        assert_eq!(reopened.current_page, 2);

        config.document_ids.clear();
        store::save_config(&paths, &config).unwrap();
        let legacy = SessionRegistry::with_home(home.clone())
            .open(&pdf, None)
            .unwrap();
        assert_eq!(legacy.current_page, 2);
        let explicit = SessionRegistry::with_home(home.clone())
            .open(&pdf, Some(3))
            .unwrap();
        assert_eq!(explicit.current_page, 3);

        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn render_page_accepts_transient_id_after_stable_identity_migration() {
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("race.pdf");
        pdfreader_testkit::single_page_text(&pdf, "identity race").unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let snap = reg.open(&pdf, None).unwrap();
        let transient = DocumentId::new(snap.document_id.clone());

        let mut attempts = 0;
        loop {
            attempts += 1;
            let changes = reg.poll_identity_changes().unwrap();
            if !changes.is_empty() || attempts > 80 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }

        let rendered = reg
            .render_page(&transient, PageNumber::new(1), 1.0, None, None)
            .expect("old transient id must resolve to the live stable session");
        assert!(rendered
            .cache_url
            .starts_with(crate::cache_protocol::CACHE_URL_ROOT));
        assert!(rendered.width > 0);

        let _ = std::fs::remove_dir_all(&home);
    }

    /// `design.md:249-254` — a damaged PDF must surface as a typed
    /// `CommandError::PdfCorrupt` (not a generic string) so the UI can offer a
    /// targeted next action.
    #[test]
    fn open_corrupt_pdf_yields_typed_pdf_corrupt_error() {
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("corrupt.pdf");
        // Header looks PDF-ish so pdfium reaches the parser, then fails.
        std::fs::write(&pdf, b"%PDF-1.4\nthis is not a real pdf body\n%%EOF").unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        match reg.open(&pdf, None) {
            Err(CommandError::PdfCorrupt { .. }) => {}
            Err(other) => panic!("expected PdfCorrupt, got {other:?}"),
            Ok(_) => panic!("expected PdfCorrupt, but open succeeded"),
        }
        let _ = std::fs::remove_dir_all(&home);
    }
    /// `design.md:249-254` — a missing file must surface as
    /// `CommandError::FileOpen` carrying a suggested next action.
    #[test]
    fn open_missing_file_yields_typed_file_open_error_with_suggestion() {
        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let path = std::path::Path::new("/nonexistent/pdfreader-b1-missing.pdf");
        match reg.open(path, None) {
            Err(CommandError::FileOpen {
                suggestion, reason, ..
            }) => {
                assert!(!suggestion.is_empty(), "suggestion must guide next action");
                assert!(!reason.is_empty());
            }
            Err(other) => panic!("expected FileOpen, got {other:?}"),
            Ok(_) => panic!("expected FileOpen, but open succeeded"),
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    /// `design.md:297,321-329` — header/footer runs must be excluded from
    /// the copied text. A page-wide marquee over a header/body/footer fixture
    /// should return only the body line in `text`, while the highlight rects
    /// still cover all three runs.
    #[test]
    fn hit_test_selection_excludes_header_footer_from_copy_text() {
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("header-footer.pdf");
        pdfreader_testkit::header_footer_pdf(&pdf, "PageHeader", "BodyLine", "PageFooter").unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let snap = reg.open(&pdf, None).unwrap();
        let id = DocumentId::new(snap.document_id.clone());

        // Full-page marquee: anchor top-left, focus bottom-right (PDF y grows
        // upward, viewport y grows downward, so anchor.y=0 is the top edge).
        let w = snap.geometry.width_pt;
        let h = snap.geometry.height_pt;
        let mk = |x: f64, y: f64| ViewportPoint {
            page: 1,
            x,
            y,
            zoom: 1.0,
            viewport_width: w,
            viewport_height: h,
        };
        let result = reg.hit_test_selection(&id, mk(0.0, 0.0), mk(w, h)).unwrap();

        // Header / footer text must NOT appear in the copied text.
        assert!(
            !result.text.contains("PageHeader"),
            "header must be filtered out, got: {:?}",
            result.text
        );
        assert!(
            !result.text.contains("PageFooter"),
            "footer must be filtered out, got: {:?}",
            result.text
        );
        // Body must survive.
        assert!(
            result.text.contains("BodyLine"),
            "body must survive the header/footer filter, got: {:?}",
            result.text
        );
        // Highlight overlay should still cover the full selection rectangle
        // (filter applies to copy text only, not to the drawn marquee).
        assert!(
            !result.rects.is_empty(),
            "rects must cover all selected runs even if some are filtered"
        );

        let _ = std::fs::remove_dir_all(&home);
    }

    /// `design.md:287-292,368-372` — opening two paths with identical content
    /// must resolve to a single stable-id entry, and the second tab (never
    /// interacted with) must be silently merged into the first.
    #[test]
    fn stable_id_dedup_merges_duplicate_tab_when_uninteracted() {
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        // Two distinct paths, byte-identical content → same stable id.
        let pdf_a = dir.path().join("a.pdf");
        let pdf_b = dir.path().join("b.pdf");
        pdfreader_testkit::single_page_text(&pdf_a, "same content").unwrap();
        std::fs::copy(&pdf_a, &pdf_b).unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());

        // Open path A; poll until its stable id lands.
        let snap_a = reg.open(&pdf_a, None).unwrap();
        let transient_a = DocumentId::new(snap_a.document_id.clone());
        let stable_a = loop {
            let c = reg.poll_identity_changes().unwrap();
            if !c.is_empty() {
                break c.into_iter().next().unwrap().1 .0;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        assert_eq!(reg.len(), 1, "first tab open");
        assert_eq!(reg.stable_index_len(), 1, "first tab indexed");

        // Open path B — different path → different transient id, fresh tab.
        let snap_b = reg.open(&pdf_b, None).unwrap();
        let transient_b = DocumentId::new(snap_b.document_id.clone());
        assert_ne!(transient_a, transient_b);
        assert_eq!(reg.len(), 2, "second tab opens transiently");

        // Poll: B's stable computation resolves to the same stable id, so the
        // duplicate tab (never interacted with) should merge into A.
        let mut attempts = 0;
        let mut saw_merge_change = false;
        loop {
            attempts += 1;
            let changes = reg.poll_identity_changes().unwrap();
            if !changes.is_empty() {
                saw_merge_change = true;
            }
            // The merge may take a couple of polls to surface depending on
            // thread scheduling; break when sessions settle to 1.
            if reg.len() == 1 || attempts > 80 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(
            saw_merge_change,
            "expected an identity_changed event for the merged duplicate"
        );
        assert_eq!(
            reg.len(),
            1,
            "duplicate tab must be merged into the original"
        );
        assert_eq!(
            reg.stable_index_len(),
            1,
            "stable index must keep a single entry"
        );
        assert_eq!(reg.session_for_stable(&stable_a), Some(stable_a.clone()));

        let _ = std::fs::remove_dir_all(&home);
    }

    /// `design.md:287-292,368-372` — close_document must drop the stable-id
    /// index entry so future opens of the same content do not dedup against
    /// a closed tab.
    #[test]
    fn close_drops_stable_index_entry() {
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("c.pdf");
        pdfreader_testkit::single_page_text(&pdf, "to close").unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let snap = reg.open(&pdf, None).unwrap();

        // Wait for the stable id to land; the live session id becomes the
        // stable id (mirroring what the UI does on identity_changed).
        let mut attempts = 0;
        let mut live_id = DocumentId::new(snap.document_id.clone());
        loop {
            let changes = reg.poll_identity_changes().unwrap();
            if let Some((_, stable)) = changes.into_iter().next() {
                live_id = stable.0;
                break;
            }
            if attempts > 80 {
                break;
            }
            attempts += 1;
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(reg.stable_index_len() > 0);

        reg.close_document(&live_id).unwrap();
        assert_eq!(reg.stable_index_len(), 0, "index must drop after close");

        let _ = std::fs::remove_dir_all(&home);
    }

    /// `design.md:198-202,521-530` — close_document must return a typed
    /// `CloseWarning::SettingsNotFlushed` and spawn a background retry that
    /// eventually reports `FlushOutcome::Saved` after the store recovers.
    #[test]
    fn close_keeps_snapshot_and_background_retry_lands_after_store_recovers() {
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("flush-retry.pdf");
        pdfreader_testkit::single_page_text(&pdf, "flush retry").unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let snap = reg.open(&pdf, None).unwrap();
        let id = DocumentId::new(snap.document_id.clone());

        // Break the store: rename the documents dir so the atomic write fails
        // (its parent no longer contains the target dir).
        let docs_dir = reg.paths.documents_dir();
        let parked = docs_dir.with_extension("parked");
        std::fs::rename(&docs_dir, &parked).unwrap();

        let result = reg.close_document(&id).unwrap();
        assert!(
            !result.settings_flushed,
            "close must report flush failure when the store is unwritable"
        );
        let warning = result
            .warning
            .expect("warning must be present on flush failure");
        assert!(
            matches!(warning, CloseWarning::SettingsNotFlushed { .. }),
            "expected SettingsNotFlushed, got {warning:?}"
        );
        // The session is gone from the user's perspective even on failure.
        assert!(!reg.contains(&id));

        // Restore the store and let the retry thread land the save.
        std::fs::rename(&parked, &docs_dir).unwrap();
        let mut attempts = 0;
        let outcome = loop {
            attempts += 1;
            let drained = reg.poll_flush_outcomes();
            if !drained.is_empty() {
                break drained.into_iter().next().unwrap();
            }
            if attempts > 80 {
                panic!("retry thread did not produce an outcome in time");
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        match outcome {
            FlushOutcome::Saved(saved_id) => assert_eq!(saved_id, id),
            other => panic!("expected Saved after store recovery, got {other:?}"),
        }
        // The settings file actually exists on disk now.
        assert!(reg.paths.document_path(&id).exists());

        let _ = std::fs::remove_dir_all(&home);
    }

    /// `design.md:222` — on application exit the registry must synchronously
    /// flush every open session's settings and close all sessions, logging any
    /// failure to the diagnostic log.
    #[test]
    fn flush_all_persists_settings_and_closes_sessions() {
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("flush-all.pdf");
        pdfreader_testkit::single_page_text(&pdf, "flush all").unwrap();

        let home = temp_home();
        let mut reg = SessionRegistry::with_home(home.clone());
        let snap = reg.open(&pdf, None).unwrap();
        let id = DocumentId::new(snap.document_id.clone());

        reg.settings_set(
            &id,
            SettingsPatch {
                page: None,
                zoom: Some(1.5),
                theme: Some(Theme::Dark),
                background: Some(Color::new("#101010".to_string())),
                font_family: Some(Some("Inter".to_string())),
                pdf_font_family: None,
                foreground: None,
                ui_font_scale: Some(1.1),
            },
        )
        .unwrap();

        let results = reg.flush_all();
        assert_eq!(
            results.len(),
            1,
            "flush_all should close the single open session"
        );
        assert!(
            results[0].1.settings_flushed,
            "settings should flush synchronously"
        );
        assert!(
            reg.is_empty(),
            "all sessions should be closed after flush_all"
        );

        let loaded = pdfreader_store::load(&reg.paths, &id).unwrap();
        assert_eq!(loaded.reading.zoom, ZoomLevel::new(1.5));
        assert_eq!(loaded.reading.theme, Theme::Dark);
        assert_eq!(loaded.reading.ui_font_scale, FontScale::new(1.1));

        let _ = std::fs::remove_dir_all(&home);
    }
}
