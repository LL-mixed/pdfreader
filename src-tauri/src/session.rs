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

use chrono::Utc;
use pdfreader_core::session::DocumentSession;
use pdfreader_core::types::{DocumentId, Location, PageNumber};
use pdfreader_pdf::document::RenderedPage;
use pdfreader_pdf::geometry::PageGeometry;
use pdfreader_pdf::links::LinkAnnotation;
use pdfreader_pdf::outline::OutlineNode;
use pdfreader_pdf::text::TextRun;
use pdfreader_pdf::Document;
use pdfreader_store::schema::{DocumentSettingsV1, ReadingSettings};
use pdfreader_store::StorePaths;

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
}

/// Result of [`SessionRegistry::close_document`] (`design.md:490-499`).
#[derive(Debug, Clone, serde::Serialize)]
pub struct CloseDocumentResult {
    pub settings_flushed: bool,
    pub warning: Option<String>,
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
}

/// IPC-level error string. Tauri commands need serialisable errors, so the
/// registry flattens domain errors into a human-readable `String`.
pub type CommandResult<T> = Result<T, String>;

impl SessionRegistry {
    pub fn new(paths: StorePaths) -> Self {
        Self {
            sessions: HashMap::new(),
            paths,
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
        // Hydrate from persisted settings if present.
        if let Ok(saved) = pdfreader_store::load(&self.paths, &id) {
            session.set_zoom(saved.reading.zoom);
            session.set_theme(saved.reading.theme);
            session.set_background(saved.reading.background);
            session.set_font_family(saved.reading.font_family);
            session.set_ui_font_scale(saved.reading.ui_font_scale);
            session.scroll_to(Location::new(saved.reading.page, 0.0, 0.0));
        }
        self.sessions.insert(
            id.clone(),
            OpenSession {
                session,
                document,
                render_revision: 0,
            },
        );
        self.snapshot(&id)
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
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pdfium_ready() -> bool {
        std::env::var("PDFIUM_DYNAMIC_LIB_PATH").is_ok()
    }

    fn temp_home() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pdfreader-tauri-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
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
}
