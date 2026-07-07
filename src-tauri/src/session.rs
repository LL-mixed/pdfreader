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
    pub ui_font_scale: f64,
}

/// Result of [`SessionRegistry::close_document`] (`design.md:490-499`).
#[derive(Debug, Clone, serde::Serialize)]
pub struct CloseDocumentResult {
    pub settings_flushed: bool,
    pub warning: Option<String>,
}

/// A partial update to reading settings sent from the UI.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct SettingsPatch {
    pub page: Option<usize>,
    pub zoom: Option<f64>,
    pub theme: Option<Theme>,
    pub background: Option<Color>,
    pub font_family: Option<Option<String>>,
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
}

/// The registry behind the IPC commands.
pub struct SessionRegistry {
    sessions: HashMap<DocumentId, OpenSession>,
    paths: StorePaths,
    identity_threads: HashMap<DocumentId, JoinHandle<DocumentId>>,
}

/// IPC-level error string. Tauri commands need serialisable errors, so the
/// registry flattens domain errors into a human-readable `String`.
pub type CommandResult<T> = Result<T, String>;

impl SessionRegistry {
    pub fn new(paths: StorePaths) -> Self {
        Self {
            sessions: HashMap::new(),
            paths,
            identity_threads: HashMap::new(),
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

    /// Is a document with this id already open?
    pub fn contains(&self, id: &DocumentId) -> bool {
        self.sessions.contains_key(id)
    }

    /// `open_document` (`design.md:144`): compute the transient id, reuse the
    /// existing session on a cache hit (tab dedup, `design.md:336`), otherwise
    /// open the PDF and seed a fresh session.
    pub fn open(
        &mut self,
        path: &std::path::Path,
        page: Option<usize>,
    ) -> CommandResult<DocumentSessionSnapshot> {
        let id = pdfreader_store::transient_id_for_path(path).map_err(|e| e.to_string())?;
        if let Some(open) = self.sessions.get_mut(&id) {
            if let Some(p) = page {
                open.session
                    .scroll_to(Location::new(PageNumber::new(p), 0.0, 0.0));
            }
            return self.snapshot(&id);
        }

        let document = Document::open(path).map_err(|e| e.to_string())?;
        let page_count = document.page_count().map_err(|e| e.to_string())?;
        let initial = PageNumber::new(page.unwrap_or(1).min(page_count.max(1)));
        let mut session = DocumentSession::new(id.clone(), path.to_path_buf(), initial);

        // Apply per-PDF settings if present, otherwise fall back to global
        // defaults and record this document in the recent list.
        let mut config = store::load_config(&self.paths).unwrap_or_default();
        if let Ok(saved) = store::load(&self.paths, &id) {
            session.set_zoom(saved.reading.zoom);
            session.set_theme(saved.reading.theme);
            session.set_background(saved.reading.background);
            session.set_font_family(saved.reading.font_family);
            session.set_ui_font_scale(saved.reading.ui_font_scale);
            session.scroll_to(Location::new(saved.reading.page, 0.0, 0.0));
        } else {
            session.set_zoom(ZoomLevel::new(config.defaults.zoom));
            session.set_theme(config.defaults.theme);
            session.set_background(config.defaults.background.clone());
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
            },
        );
        self.spawn_identity_computation(id.clone(), path.to_path_buf());
        self.snapshot(&id)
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
                format!(
                    "identity thread panicked for {transient}: {:?}",
                    e.downcast_ref::<&str>()
                )
            })?;
            if stable == transient {
                continue;
            }
            if let Some(mut open) = self.sessions.remove(&transient) {
                open.session.document_id = stable.clone();
                let _ = pdfreader_store::migrate_document_id(&self.paths, &transient, &stable);
                self.sessions.insert(stable.clone(), open);
                changes.push((TransientDocumentId(transient), StableDocumentId(stable)));
            } else {
                // Session closed before stable id landed; still migrate any
                // persisted settings so future opens find them.
                let _ = pdfreader_store::migrate_document_id(&self.paths, &transient, &stable);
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
            },
        );
    }

    fn snapshot(&self, id: &DocumentId) -> CommandResult<DocumentSessionSnapshot> {
        let open = self
            .sessions
            .get(id)
            .ok_or_else(|| format!("document not open: {id}"))?;
        let page_count = open.document.page_count().map_err(|e| e.to_string())?;
        let current_page = open.session.current_page;
        let geometry = open
            .document
            .page_geometry(current_page)
            .map_err(|e| e.to_string())?;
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
            ui_font_scale: open.session.ui_font_scale.get(),
        })
    }

    /// `close_document` (`design.md:167-171`): flush settings then drop.
    pub fn close_document(&mut self, id: &DocumentId) -> CommandResult<CloseDocumentResult> {
        let Some(open) = self.sessions.get(id) else {
            return Ok(CloseDocumentResult {
                settings_flushed: true,
                warning: None,
            });
        };
        let settings = DocumentSettingsV1 {
            schema_version: DocumentSettingsV1::SCHEMA_VERSION,
            document_id: id.clone(),
            path_hint: Some(open.session.path.clone()),
            reading: ReadingSettings {
                page: open.session.current_page,
                zoom: open.session.zoom,
                theme: open.session.theme,
                background: open.session.background.clone(),
                font_family: open.session.font_family.clone(),
                ui_font_scale: open.session.ui_font_scale,
            },
            updated_at: Utc::now(),
        };
        let warning = match pdfreader_store::save(&self.paths, &settings) {
            Ok(()) => None,
            Err(err) => Some(err.to_string()),
        };
        let flushed = warning.is_none();
        self.sessions.remove(id);
        Ok(CloseDocumentResult {
            settings_flushed: flushed,
            warning,
        })
    }

    pub fn outline(&self, id: &DocumentId) -> CommandResult<Vec<OutlineNode>> {
        let open = self
            .sessions
            .get(id)
            .ok_or_else(|| format!("document not open: {id}"))?;
        open.document.outline().map_err(|e| e.to_string())
    }

    pub fn links(&self, id: &DocumentId, page: PageNumber) -> CommandResult<Vec<LinkAnnotation>> {
        let open = self
            .sessions
            .get(id)
            .ok_or_else(|| format!("document not open: {id}"))?;
        open.document.links(page).map_err(|e| e.to_string())
    }

    pub fn page_geometry(&self, id: &DocumentId, page: PageNumber) -> CommandResult<PageGeometry> {
        let open = self
            .sessions
            .get(id)
            .ok_or_else(|| format!("document not open: {id}"))?;
        open.document.page_geometry(page).map_err(|e| e.to_string())
    }

    /// `render_page` (`design.md:148`): render into the cache root and return
    /// a URL + pixel size. The cache root is `StorePaths::cache_dir()`.
    pub fn render_page(
        &mut self,
        id: &DocumentId,
        page: PageNumber,
        scale: f64,
    ) -> CommandResult<RenderResult> {
        let open = self
            .sessions
            .get_mut(id)
            .ok_or_else(|| format!("document not open: {id}"))?;
        let RenderedPage {
            width,
            height,
            bytes,
            ..
        } = open
            .document
            .render_page(page, scale)
            .map_err(|e| e.to_string())?;
        open.render_revision = open.render_revision.saturating_add(1);

        let dir = self.paths.cache_dir().join(id.to_string());
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let file = dir.join(format!("page-{}-scale-{scale}.png", page.get()));
        std::fs::write(&file, &bytes).map_err(|e| e.to_string())?;
        let cache_url = format!("file://{}", file.display());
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
        let open = self
            .sessions
            .get(id)
            .ok_or_else(|| format!("document not open: {id}"))?;
        open.document.text_runs(page).map_err(|e| e.to_string())
    }

    /// `navigate_to` (`design.md:151`): record history and move.
    pub fn navigate_to(
        &mut self,
        id: &DocumentId,
        location: Location,
    ) -> CommandResult<DocumentSessionSnapshot> {
        let open = self
            .sessions
            .get_mut(id)
            .ok_or_else(|| format!("document not open: {id}"))?;
        open.session.navigate(location);
        self.snapshot(id)
    }

    /// `navigation_back` (`design.md:152`).
    pub fn navigation_back(&mut self, id: &DocumentId) -> CommandResult<DocumentSessionSnapshot> {
        let open = self
            .sessions
            .get_mut(id)
            .ok_or_else(|| format!("document not open: {id}"))?;
        if open.session.navigation.can_back() {
            open.session.back().map_err(|e| e.to_string())?;
        }
        self.snapshot(id)
    }

    pub fn settings_get(&self, id: &DocumentId) -> CommandResult<DocumentSettingsV1> {
        let open = self
            .sessions
            .get(id)
            .ok_or_else(|| format!("document not open: {id}"))?;
        match pdfreader_store::load(&self.paths, id) {
            Ok(s) => Ok(s),
            Err(_) => Ok(DocumentSettingsV1 {
                schema_version: DocumentSettingsV1::SCHEMA_VERSION,
                document_id: id.clone(),
                path_hint: Some(open.session.path.clone()),
                reading: ReadingSettings {
                    page: open.session.current_page,
                    zoom: open.session.zoom,
                    theme: open.session.theme,
                    background: open.session.background.clone(),
                    font_family: open.session.font_family.clone(),
                    ui_font_scale: open.session.ui_font_scale,
                },
                updated_at: Utc::now(),
            }),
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
        let open = self
            .sessions
            .get_mut(id)
            .ok_or_else(|| format!("document not open: {id}"))?;
        if let Some(z) = patch.zoom {
            open.session.set_zoom(ZoomLevel::new(z));
        }
        if let Some(t) = patch.theme {
            open.session.set_theme(t);
        }
        if let Some(bg) = patch.background {
            open.session.set_background(bg);
        }
        if let Some(f) = patch.font_family {
            open.session.set_font_family(f);
        }
        if let Some(s) = patch.ui_font_scale {
            open.session.set_ui_font_scale(FontScale::new(s));
        }
        if let Some(p) = patch.page {
            open.session
                .scroll_to(Location::new(PageNumber::new(p), 0.0, 0.0));
        }
        let updated = self.settings_get(id)?;
        store::save(&self.paths, &updated).map_err(|e| e.to_string())?;
        Ok(updated)
    }

    /// `hit_test_selection` (`design.md:150,280`): map two viewport points to a
    /// character range and return highlight rectangles + normalized text.
    ///
    /// Uses the rotation-aware `viewport_to_pdf` matrix from `pdfreader-core`
    /// (`design.md:267-280,767`) so 90/180/270 degree pages select correctly.
    /// The UI submits pointer positions in CSS pixels plus the displayed page
    /// size; we normalize to matrix-viewport space before inverting the
    /// page transform.
    pub fn hit_test_selection(
        &self,
        id: &DocumentId,
        anchor: ViewportPoint,
        focus: ViewportPoint,
    ) -> CommandResult<SelectionResult> {
        let open = self
            .sessions
            .get(id)
            .ok_or_else(|| format!("document not open: {id}"))?;

        let page = PageNumber::new(anchor.page);
        let geometry = open
            .document
            .page_geometry(page)
            .map_err(|e| e.to_string())?;
        let runs = open.document.text_runs(page).map_err(|e| e.to_string())?;

        let anchor_pdf = viewport_point_to_pdf(&anchor, &geometry);
        let focus_pdf = viewport_point_to_pdf(&focus, &geometry);
        let (left, right) = if anchor_pdf.x <= focus_pdf.x {
            (anchor_pdf.x, focus_pdf.x)
        } else {
            (focus_pdf.x, anchor_pdf.x)
        };
        let (bottom, top) = if anchor_pdf.y <= focus_pdf.y {
            (anchor_pdf.y, focus_pdf.y)
        } else {
            (focus_pdf.y, anchor_pdf.y)
        };

        let mut selected_runs: Vec<&TextRun> = Vec::new();
        for run in &runs {
            if run.right >= left && run.left <= right && run.top >= bottom && run.bottom <= top {
                selected_runs.push(run);
            }
        }

        // Build normalized text in reading order (runs are returned in text
        // order by pdfium-render for a single page).
        let text: String = selected_runs.iter().map(|r| r.text.as_str()).collect();
        let rects: Vec<[f64; 4]> = selected_runs
            .iter()
            .map(|r| [r.left, r.bottom, r.right, r.top])
            .collect();

        Ok(SelectionResult {
            rects,
            text: text.trim().to_string(),
        })
    }

    /// `copy_text` (`design.md:288`): write text to the OS clipboard.
    pub fn copy_text(&self, _id: &DocumentId, text: String) -> CommandResult<()> {
        let cb = pdfreader_platform::OsClipboard::new().map_err(|e| e.to_string())?;
        pdfreader_platform::Clipboard::set_text(&cb, &text).map_err(|e| e.to_string())?;
        Ok(())
    }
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
        let result = reg.render_page(&id, PageNumber::new(1), 1.0).unwrap();
        assert!(result.cache_url.starts_with("file://"));
        assert!(result.cache_url.ends_with(".png"));
        assert!(result.width > 0);
        let path = result.cache_url.trim_start_matches("file://");
        assert!(std::path::Path::new(path).exists());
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
        pdfreader_testkit::single_page_text(&pdf, "settings").unwrap();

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
    fn stable_identity_computation_migrates_session_and_settings() {
        if !pdfium_ready() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("stable.pdf");
        pdfreader_testkit::single_page_text(&pdf, "stable identity").unwrap();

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

        let _ = std::fs::remove_dir_all(&home);
    }
}
