//! PDFium-backed document operations.
//!
//! `pdfium-render::PdfDocument<'a>` borrows from `&'a Pdfium`, so we cannot
//! return a value that owns both. Instead `Document` owns the `Pdfium` handle
//! and the file path; each method re-loads the PDF. This is cheap on the CLI
//! hot path and lets the GUI stage keep one app-level `Pdfium` separately.

use crate::geometry::PageGeometry;
use crate::links::{LinkAnnotation, LinkTarget};
use crate::outline::OutlineNode;
use crate::text::TextRun;
use pdfium_render::prelude::*;
use pdfreader_core::types::PageNumber;
use std::path::{Path, PathBuf};

/// A rendered page bitmap, PNG-encoded.
#[derive(Debug)]
pub struct RenderedPage {
    pub page: PageNumber,
    pub scale: f64,
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
}

/// Errors that can occur when working with PDFium.
#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    #[error("pdfium library not available: {0}")]
    LibraryUnavailable(String),

    #[error("cannot open '{path}': {reason}")]
    OpenFailed { path: PathBuf, reason: String },

    #[error("'{path}' is encrypted; open it with a password or remove encryption")]
    Encrypted { path: PathBuf },

    #[error("'{path}' is damaged or not a valid PDF")]
    Corrupt { path: PathBuf },

    #[error("invalid page number {page}; document has {pages} pages")]
    InvalidPage { page: usize, pages: usize },

    #[error("render failed for page {page}: {reason}")]
    RenderFailed { page: usize, reason: String },
}

/// A PDF document opened via PDFium.
///
/// Holds the `Pdfium` bindings and the file path; methods re-load the document
/// on each call because `PdfDocument<'a>` borrows from the bindings.
pub struct Document {
    path: PathBuf,
    pdfium: std::sync::Arc<std::sync::Mutex<Pdfium>>,
}

impl std::fmt::Debug for Document {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Document")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl Document {
    /// Open a PDF file using the PDFium library.
    ///
    /// If `PDFIUM_DYNAMIC_LIB_PATH` is set, it is used as the directory
    /// containing the platform-specific PDFium dynamic library; otherwise the
    /// system library search path is used.
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self, PdfError> {
        let path = path.as_ref().to_path_buf();
        if !path.exists() {
            return Err(PdfError::OpenFailed {
                path: path.clone(),
                reason: "file not found".to_string(),
            });
        }
        let pdfium = bind_pdfium()?;
        // Validate by loading once.
        let guard = pdfium
            .lock()
            .map_err(|_| PdfError::LibraryUnavailable("pdfium lock poisoned".to_string()))?;
        guard
            .load_pdf_from_file(&path, None)
            .map_err(|err| Self::classify_open_error(&path, &err.to_string()))?;
        drop(guard);
        Ok(Self { path, pdfium })
    }

    /// Classify a PDFium load failure as encrypted, corrupt, or a generic open
    /// failure. The returned error keeps the path and produces a suggestion for
    /// actionable UI messages (`design.md:249-254`).
    pub(crate) fn classify_open_error(path: &Path, reason: &str) -> PdfError {
        // Compare against a whitespace-stripped lower-case form so multi-word
        // pdfium error tokens (e.g. `FormatError`, `PdfiumLibraryInternalError`)
        // still match regardless of capitalisation or punctuation.
        let lower = reason.to_lowercase();
        let compact: String = lower.chars().filter(|c| c.is_alphanumeric()).collect();
        if compact.contains("encrypted")
            || compact.contains("password")
            || compact.contains("secured")
        {
            PdfError::Encrypted {
                path: path.to_path_buf(),
            }
        } else if compact.contains("damaged")
            || compact.contains("corrupt")
            || compact.contains("invalid")
            || compact.contains("cannotparse")
            || compact.contains("formaterror")
            || compact.contains("formaterror")
        {
            PdfError::Corrupt {
                path: path.to_path_buf(),
            }
        } else {
            PdfError::OpenFailed {
                path: path.to_path_buf(),
                reason: reason.to_string(),
            }
        }
    }

    /// Return the number of pages in the document.
    pub fn page_count(&self) -> Result<usize, PdfError> {
        self.with_pdfium(|doc| Ok(doc.pages().len() as usize))
    }

    /// Return the geometry of the given 1-based page number.
    pub fn page_geometry(&self, page: PageNumber) -> Result<PageGeometry, PdfError> {
        self.with_pdfium(|doc| {
            let page_index = Self::page_index(doc, page)?;
            let pdf_page =
                doc.pages()
                    .get(page_index as i32)
                    .map_err(|err| PdfError::RenderFailed {
                        page: page.get(),
                        reason: err.to_string(),
                    })?;
            let width_pt = pdf_page.width().value as f64;
            let height_pt = pdf_page.height().value as f64;
            let rotation_value = pdf_page.rotation().map_err(|err| PdfError::RenderFailed {
                page: page.get(),
                reason: err.to_string(),
            })?;
            let rotation = match rotation_value {
                PdfPageRenderRotation::None => 0u16,
                PdfPageRenderRotation::Degrees90 => 90,
                PdfPageRenderRotation::Degrees180 => 180,
                PdfPageRenderRotation::Degrees270 => 270,
            };
            Ok(PageGeometry {
                page,
                width_pt,
                height_pt,
                rotation,
            })
        })
    }

    /// Return the text content of the given 1-based page number.
    pub fn text_for_page(&self, page: PageNumber) -> Result<String, PdfError> {
        self.with_pdfium(|doc| {
            let page_index = Self::page_index(doc, page)?;
            let pdf_page =
                doc.pages()
                    .get(page_index as i32)
                    .map_err(|err| PdfError::RenderFailed {
                        page: page.get(),
                        reason: err.to_string(),
                    })?;
            let text = pdf_page.text().map_err(|err| PdfError::RenderFailed {
                page: page.get(),
                reason: err.to_string(),
            })?;
            Ok(text.to_string())
        })
    }

    /// Return the structured text layer of the given 1-based page: one
    /// [`TextRun`] per pdfium text segment, each carrying its PDF-space
    /// bounding box and its half-open character index range within the page.
    ///
    /// This is the substrate for selection, highlight and copy
    /// (`design.md:248-254, 287-298`).
    pub fn text_runs(&self, page: PageNumber) -> Result<Vec<TextRun>, PdfError> {
        self.with_pdfium(|doc| {
            let page_index = Self::page_index(doc, page)?;
            let pdf_page =
                doc.pages()
                    .get(page_index as i32)
                    .map_err(|err| PdfError::RenderFailed {
                        page: page.get(),
                        reason: err.to_string(),
                    })?;
            let text = pdf_page.text().map_err(|err| PdfError::RenderFailed {
                page: page.get(),
                reason: err.to_string(),
            })?;
            let mut runs = Vec::new();
            for segment in text.segments().iter() {
                let bounds = segment.bounds();
                let chars = segment.chars().map_err(|err| PdfError::RenderFailed {
                    page: page.get(),
                    reason: err.to_string(),
                })?;
                let char_start = chars.first_char_index().unwrap_or(0);
                let char_end = chars.last_char_index().map(|i| i + 1).unwrap_or(char_start);
                runs.push(TextRun {
                    text: segment.text(),
                    page,
                    left: bounds.left().value as f64,
                    bottom: bounds.bottom().value as f64,
                    right: bounds.right().value as f64,
                    top: bounds.top().value as f64,
                    char_start,
                    char_end,
                });
            }
            Ok(runs)
        })
    }

    /// Return the document outline (bookmark) tree.
    ///
    /// Returns an empty vector if the PDF has no outline. Each node's `page`
    /// is the 1-based target page resolved from the bookmark destination, or
    /// `None` if the destination is unavailable.
    pub fn outline(&self) -> Result<Vec<OutlineNode>, PdfError> {
        self.with_pdfium(|doc| {
            let bookmarks = doc.bookmarks();
            let mut roots = Vec::new();
            // `iter_siblings()` skips the node it is called on, so the first
            // top-level bookmark returned by `root()` must be handled
            // explicitly before iterating its siblings.
            if let Some(root) = bookmarks.root() {
                roots.push(outline_node_from_bookmark(root.clone()));
                for sibling in root.iter_siblings() {
                    roots.push(outline_node_from_bookmark(sibling));
                }
            }
            Ok(roots)
        })
    }

    /// Return link annotations on the given 1-based page.
    ///
    /// Only `GoTo` (in-document jump) and `Uri` (external link) targets are
    /// returned; other action flavours are skipped. Rectangles use PDF
    /// user-space coordinates (bottom-left origin, points).
    pub fn links(&self, page: PageNumber) -> Result<Vec<LinkAnnotation>, PdfError> {
        self.with_pdfium(|doc| {
            let page_index = Self::page_index(doc, page)?;
            let pdf_page =
                doc.pages()
                    .get(page_index as i32)
                    .map_err(|err| PdfError::RenderFailed {
                        page: page.get(),
                        reason: err.to_string(),
                    })?;
            let collection = pdf_page.links();
            let mut out = Vec::new();
            for link in collection.iter() {
                let rect = link.rect().map_err(|err| PdfError::RenderFailed {
                    page: page.get(),
                    reason: err.to_string(),
                })?;
                let target = link_target_from_link(&link);
                if let Some(target) = target {
                    out.push(LinkAnnotation {
                        page: page.get() as u32,
                        left: rect.left().value as f64,
                        bottom: rect.bottom().value as f64,
                        right: rect.right().value as f64,
                        top: rect.top().value as f64,
                        target,
                    });
                }
            }
            Ok(out)
        })
    }

    /// Render the given 1-based page number at the requested scale.
    ///
    /// The page is rendered at its native size multiplied by `scale` and
    /// written to a PNG-encoded byte buffer.
    ///
    /// When `background` is `Some(color)`, the rendered bitmap is
    /// post-processed so the near-white "paper" pixels adopt that colour while
    /// text and coloured content keep their original pixels (unlike a CSS
    /// multiply tint which would darken the whole page like a coloured mask).
    /// This works for PDFs that draw their own opaque white substrate — a case
    /// PDFium's clear-colour step cannot handle, since the white rectangle is
    /// painted on top of the clear colour. `None` keeps the native white.
    pub fn render_page(
        &self,
        page: PageNumber,
        scale: f64,
        background: Option<&pdfreader_core::types::Color>,
    ) -> Result<RenderedPage, PdfError> {
        self.with_pdfium(|doc| {
            let page_index = Self::page_index(doc, page)?;
            let pdf_page =
                doc.pages()
                    .get(page_index as i32)
                    .map_err(|err| PdfError::RenderFailed {
                        page: page.get(),
                        reason: err.to_string(),
                    })?;

            // Always render with PDFium's default white clear, then optionally
            // recolour the paper pixels in post (see `tint_paper`). Using
            // `set_clear_color` here would be defeated by PDFs that draw their
            // own opaque white background rectangle.
            let config = PdfRenderConfig::new()
                .set_target_width((pdf_page.width().value as f64 * scale) as i32)
                .set_maximum_height((pdf_page.height().value as f64 * scale) as i32);

            let bitmap =
                pdf_page
                    .render_with_config(&config)
                    .map_err(|err| PdfError::RenderFailed {
                        page: page.get(),
                        reason: err.to_string(),
                    })?;

            let mut image = bitmap.as_image().map_err(|err| PdfError::RenderFailed {
                page: page.get(),
                reason: err.to_string(),
            })?;

            if let Some(color) = background {
                if let Some([r, g, b]) = rgb_from_hex(color.as_str()) {
                    // White target is a no-op (the paper is already white), so
                    // skip the pixel walk for the common default.
                    if !(r == 255 && g == 255 && b == 255) {
                        tint_paper(&mut image, [r, g, b]);
                    }
                }
            }

            let (width, height) = (image.width(), image.height());
            let mut bytes = Vec::new();
            image
                .write_to(
                    &mut std::io::Cursor::new(&mut bytes),
                    image::ImageFormat::Png,
                )
                .map_err(|err| PdfError::RenderFailed {
                    page: page.get(),
                    reason: err.to_string(),
                })?;

            Ok(RenderedPage {
                page,
                scale,
                width,
                height,
                bytes,
            })
        })
    }

    fn with_pdfium<F, R>(&self, f: F) -> Result<R, PdfError>
    where
        F: FnOnce(&PdfDocument<'_>) -> Result<R, PdfError>,
    {
        let pdfium = self
            .pdfium
            .lock()
            .map_err(|_| PdfError::LibraryUnavailable("pdfium lock poisoned".to_string()))?;
        let doc =
            pdfium
                .load_pdf_from_file(&self.path, None)
                .map_err(|err| PdfError::OpenFailed {
                    path: self.path.clone(),
                    reason: err.to_string(),
                })?;
        f(&doc)
    }

    fn page_index(doc: &PdfDocument<'_>, page: PageNumber) -> Result<usize, PdfError> {
        let page_index = page.get().saturating_sub(1);
        let page_count = doc.pages().len() as usize;
        if page_index >= page_count {
            return Err(PdfError::InvalidPage {
                page: page.get(),
                pages: page_count,
            });
        }
        Ok(page_index)
    }
}

/// Parse a `#RRGGBB` hex colour into an `(r, g, b)` triple.
/// Returns `None` for malformed input so the caller can fall back to the
/// default white rather than failing an entire render over a bad setting.
fn rgb_from_hex(value: &str) -> Option<[u8; 3]> {
    let bytes = value.as_bytes();
    if bytes.len() != 7 || bytes[0] != b'#' {
        return None;
    }
    let hex = std::str::from_utf8(&bytes[1..]).ok()?;
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some([r, g, b])
}

/// Recolour the "paper" of a rendered page to `target`, mimicking printing on
/// coloured paper.
///
/// PDFium renders text anti-aliased against an opaque white background. A pixel
/// is recoloured when it is "paper-like" — i.e. it is mostly background, not
/// solid ink — in one of two cases:
///
/// 1. **Achromatic** (low saturation, e.g. greys, white, black): the whole
///    black-text-on-white range, including anti-aliasing edges, blends toward
///    `target` by luminance. Black stays black (`target*0`), white becomes the
///    target, edges transition smoothly — no white halo.
/// 2. **Light-tinted** (saturated but every channel is bright, `min >= LIGHTEST`):
///    these are the anti-aliasing edges of *coloured* content (blue hyperlinks,
///    colour graphics) where the text colour has faded almost back to the white
///    paper. Left untouched they keep a near-white fringe on coloured paper.
///    Treating them as paper (full target colour at `min≈255`, scaled down as
///    the tint darkens) removes the fringe without touching the saturated ink
///    core (whose `min` is low).
///
/// Deep saturated content — a hyperlink's blue core, photos, colour fills —
/// has a low minimum channel and is kept verbatim, so it is not tinted like a
/// mask. The earlier "skip all saturated pixels" rule produced a white edge
/// around coloured hyperlinks; this closes that gap.
fn tint_paper(img: &mut image::DynamicImage, target: [u8; 3]) {
    const SAT_THRESHOLD: u8 = 10;
    /// A pixel whose *minimum* channel reaches this is light enough to be
    /// treated as paper even if it carries a faint colour tint (coloured-text
    /// anti-aliasing edge).
    const LIGHTEST: u8 = 224;
    let rgba = img.as_mut_rgba8();
    let Some(buf) = rgba else {
        return;
    };
    let [tr, tg, tb] = target;
    let tr_f = tr as f32;
    let tg_f = tg as f32;
    let tb_f = tb as f32;
    for pixel in buf.pixels_mut() {
        let image::Rgba([r, g, b, a]) = *pixel;
        if a == 0 {
            continue;
        }
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        let saturated = mx.saturating_sub(mn) >= SAT_THRESHOLD;
        // Paper-like: achromatic, OR a light tint (coloured-text edge fading to
        // white). Deep saturated content (low min) is real ink/graphics — skip.
        let is_paper = !saturated || mn >= LIGHTEST;
        if !is_paper {
            continue;
        }
        // For light tints use the minimum channel as the brightness weight so a
        // near-white edge (min≈255) fully adopts the target and a darker tint
        // blends partway; for achromatic pixels min==max so this is unchanged.
        let scale = mn as f32 / 255.0;
        let nr = (tr_f * scale).round().clamp(0.0, 255.0) as u8;
        let ng = (tg_f * scale).round().clamp(0.0, 255.0) as u8;
        let nb = (tb_f * scale).round().clamp(0.0, 255.0) as u8;
        *pixel = image::Rgba([nr, ng, nb, a]);
    }
}

fn bind_pdfium() -> Result<std::sync::Arc<std::sync::Mutex<Pdfium>>, PdfError> {
    static PDFIUM: std::sync::OnceLock<Result<std::sync::Arc<std::sync::Mutex<Pdfium>>, String>> =
        std::sync::OnceLock::new();
    match PDFIUM.get_or_init(select_bindings) {
        Ok(pdfium) => Ok(std::sync::Arc::clone(pdfium)),
        Err(reason) => Err(PdfError::LibraryUnavailable(reason.clone())),
    }
}

/// Resolve the platform-appropriate pdfium bindings into an initialized
/// [`Pdfium`]. On Android the library is bundled in the APK and loaded by the
/// host; on desktop it is located via `PDFIUM_DYNAMIC_LIB_PATH` or the system
/// loader. Splitting the two behind `cfg` (rather than an early return) avoids
/// an `unreachable_code` warning on either target.
fn select_bindings() -> Result<std::sync::Arc<std::sync::Mutex<Pdfium>>, String> {
    let bindings = bind_platform()?;
    let pdfium = Pdfium::new(bindings);
    Ok(std::sync::Arc::new(std::sync::Mutex::new(pdfium)))
}

/// Bind to the bundled `libpdfium.so` on Android. The `.so` lives in the APK's
/// `jniLibs/<abi>/` and is pre-loaded via `System.loadLibrary("pdfium")` by the
/// host; `bind_to_system_library()` then `dlopen`s the soname, which resolves
/// to the already-mapped library. There is no filesystem path to point at (the
/// APK's nativeLibraryDir varies per install).
#[cfg(target_os = "android")]
fn bind_platform() -> Result<Box<dyn pdfium_render::prelude::PdfiumLibraryBindings>, String> {
    Pdfium::bind_to_system_library()
        .map_err(|err| format!("failed to bind to bundled libpdfium.so: {err}"))
}

/// Bind on desktop: prefer `PDFIUM_DYNAMIC_LIB_PATH` (the env var the build
/// system / xtask sets), then fall back to the system loader.
#[cfg(not(target_os = "android"))]
fn bind_platform() -> Result<Box<dyn pdfium_render::prelude::PdfiumLibraryBindings>, String> {
    if let Ok(lib_dir) = std::env::var("PDFIUM_DYNAMIC_LIB_PATH") {
        let lib_name = Pdfium::pdfium_platform_library_name_at_path(&lib_dir);
        if let Ok(bindings) = Pdfium::bind_to_library(lib_name) {
            return Ok(bindings);
        }
        // Fall through to the system loader if the env-var path failed.
    }
    Pdfium::bind_to_system_library().map_err(|err| format!("no PDFium library found: {err}"))
}

#[cfg(test)]
fn pdfium_available() -> bool {
    bind_pdfium().is_ok()
}

/// Recursively build an [`OutlineNode`] from a pdfium bookmark, resolving the
/// 1-based target page from the bookmark destination when possible.
fn outline_node_from_bookmark(bookmark: PdfBookmark<'_>) -> OutlineNode {
    let title = bookmark.title().unwrap_or_default();
    let page = bookmark
        .destination()
        .and_then(|dest| dest.page_index().ok())
        .map(|idx| idx as u32 + 1);
    let children = bookmark
        .iter_direct_children()
        .map(outline_node_from_bookmark)
        .collect();
    OutlineNode {
        title,
        page,
        children,
    }
}

/// Classify a pdfium link into a [`LinkTarget`]. Picks the action's destination
/// first, then falls back to a bare link destination (GoTo links sometimes
/// carry the destination directly rather than via an `/A` action). Returns
/// `None` for unsupported action flavours so the caller can skip them.
fn link_target_from_link(link: &PdfLink<'_>) -> Option<LinkTarget> {
    if let Some(action) = link.action() {
        match action.action_type() {
            PdfActionType::Uri => action
                .as_uri_action()
                .and_then(|u| u.uri().ok())
                .map(LinkTarget::Uri),
            PdfActionType::GoToDestinationInSameDocument => action
                .as_local_destination_action()
                .and_then(|d| d.destination().ok())
                .and_then(|dest| dest.page_index().ok())
                .map(|idx| LinkTarget::GoTo {
                    page: idx as u32 + 1,
                }),
            _ => None,
        }
    } else {
        link.destination()
            .and_then(|dest| dest.page_index().ok())
            .map(|idx| LinkTarget::GoTo {
                page: idx as u32 + 1,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_missing_file_returns_open_failed() {
        match Document::open("/nonexistent/path/to/file.pdf") {
            Err(PdfError::OpenFailed { .. }) => {}
            other => panic!("expected OpenFailed, got {other:?}"),
        }
    }

    #[test]
    fn open_missing_file_error_mentions_path() {
        let err = match Document::open("/nonexistent/path/to/file.pdf") {
            Err(e) => e.to_string(),
            Ok(_) => panic!("expected error"),
        };
        assert!(err.contains("/nonexistent"), "err = {err}");
    }

    #[test]
    fn render_invalid_page_returns_invalid_page_error() {
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.pdf");
        pdfreader_testkit::single_page_text(&path, "Hello PDF").unwrap();

        let doc = Document::open(&path).unwrap();
        match doc.render_page(PageNumber::new(99), 1.0, None) {
            Err(PdfError::InvalidPage { .. }) => {}
            other => panic!("expected InvalidPage, got {other:?}"),
        }
    }

    #[test]
    fn render_first_page_produces_png() {
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.pdf");
        pdfreader_testkit::single_page_text(&path, "Hello PDF").unwrap();

        let doc = Document::open(&path).unwrap();
        assert_eq!(doc.page_count().unwrap(), 1);

        let rendered = doc.render_page(PageNumber::new(1), 1.0, None).unwrap();
        assert!(rendered.bytes.starts_with(&[0x89, b'P', b'N', b'G']));
        assert!(rendered.width > 0);
        assert!(rendered.height > 0);
    }

    #[test]
    fn render_with_background_tints_the_blank_page() {
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("blank.pdf");
        pdfreader_testkit::blank_pages(&path, 1).unwrap();

        let doc = Document::open(&path).unwrap();
        let red = pdfreader_core::types::Color::new("#FF0000".to_string());
        let rendered = doc
            .render_page(PageNumber::new(1), 1.0, Some(&red))
            .unwrap();
        // Decode and sample a corner pixel — a blank page cleared to red must
        // be dominantly red, not white.
        let img = image::load_from_memory_with_format(&rendered.bytes, image::ImageFormat::Png)
            .unwrap()
            .to_rgb8();
        let pixel = img.get_pixel(2, 2);
        assert!(
            pixel[0] > 200 && pixel[1] < 60 && pixel[2] < 60,
            "expected red background, got rgb({}, {}, {})",
            pixel[0],
            pixel[1],
            pixel[2]
        );
    }

    #[test]
    fn probe_text_page_background_pixels() {
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("text.pdf");
        pdfreader_testkit::single_page_text(&path, "Hello PDF").unwrap();
        let doc = Document::open(&path).unwrap();
        let red = pdfreader_core::types::Color::new("#FF0000".to_string());
        let rendered = doc
            .render_page(PageNumber::new(1), 1.0, Some(&red))
            .unwrap();
        let img = image::load_from_memory_with_format(&rendered.bytes, image::ImageFormat::Png)
            .unwrap()
            .to_rgb8();
        let corner = img.get_pixel(2, 2);
        eprintln!(
            "PROBE text-page red-bg corner pixel = rgb({}, {}, {})",
            corner[0], corner[1], corner[2]
        );
        assert!(corner[0] > 200, "expected blank corner to be reddish");
    }

    #[test]
    fn tint_recolors_paper_and_blends_text_edges_without_white_halo() {
        // Two earlier failure modes this must avoid:
        //  (1) "looks like a mask": saturated/coloured content got tinted.
        //  (2) "white halo around text": only near-white pixels were tinted, so
        //      grey anti-aliasing edges stayed grey/white on coloured paper.
        // Correct behaviour (print-on-coloured-paper): paper → target, black
        // text core stays black, edges blend smoothly from target to black,
        // no pixel stays near-white.
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("text.pdf");
        pdfreader_testkit::single_page_text(&path, "Hello PDF").unwrap();
        let doc = Document::open(&path).unwrap();
        let red = pdfreader_core::types::Color::new("#FF0000".to_string());
        let rendered = doc
            .render_page(PageNumber::new(1), 1.0, Some(&red))
            .unwrap();
        let img = image::load_from_memory_with_format(&rendered.bytes, image::ImageFormat::Png)
            .unwrap()
            .to_rgb8();

        let mut black_cores = 0;
        let mut red_paper = 0;
        let mut stale_white = 0;
        for pixel in img.pixels() {
            let [r, g, b] = pixel.0;
            let mx = r.max(g).max(b);
            let mn = r.min(g).min(b);
            // Pure-black text cores (very dark) must remain ~black: the blend
            // is target * (mx/255), so at mx≈0 all channels are ≈0.
            if mx < 40 {
                black_cores += 1;
                assert!(
                    g < 50 && b < 50,
                    "black text core turned coloured rgb({r},{g},{b})"
                );
            }
            // Tinted paper is red-dominant (the target). Count it.
            if r > 200 && g < 80 && b < 80 {
                red_paper += 1;
            }
            // The halo bug: a bright NEUTRAL (near-white, low-saturation) pixel
            // that the tint failed to recolour. After a correct tint there
            // should be none of these left.
            if mx >= 230 && mx.saturating_sub(mn) < 10 {
                stale_white += 1;
            }
        }
        assert!(
            black_cores > 30,
            "expected black text-core pixels, found {black_cores}"
        );
        assert!(
            red_paper > 200,
            "expected red-tinted paper pixels, found {red_paper}"
        );
        assert!(
            stale_white == 0,
            "{stale_white} near-white pixels survived the tint — text halo"
        );
    }

    #[test]
    fn tint_recolors_light_coloured_text_edges_without_white_halo() {
        // Blue hyperlinks anti-alias against the white paper: the faint edge
        // (e.g. (230,230,255)) is saturated but bright. The old rule skipped
        // ALL saturated pixels, so these edges stayed near-white on coloured
        // paper — a white fringe around links. The fix treats a light-tinted
        // pixel (every channel bright) as paper and recolours it, while the
        // saturated ink core (low min channel) is preserved.
        let mut img = image::RgbaImage::new(3, 1);
        // (0,0,255) blue link core, (230,230,255) light blue edge, (255,255,255) paper
        img.put_pixel(0, 0, image::Rgba([0, 0, 255, 255]));
        img.put_pixel(1, 0, image::Rgba([230, 230, 255, 255]));
        img.put_pixel(2, 0, image::Rgba([255, 255, 255, 255]));
        let mut dyn_img = image::DynamicImage::ImageRgba8(img);
        tint_paper(&mut dyn_img, [139, 69, 19]); // brown target
        let out = dyn_img.to_rgb8();
        let [r0, g0, b0] = out.get_pixel(0, 0).0; // blue core preserved
        assert!(
            b0 > 200 && r0 < 40,
            "blue link core must stay blue, got rgb({r0},{g0},{b0})"
        );
        let [r1, g1, b1] = out.get_pixel(1, 0).0; // light edge -> brown-ish, not white
        assert!(
            r1 < 200 && g1 < 180 && b1 < 180,
            "light coloured edge must be tinted brown, not left white rgb({r1},{g1},{b1})"
        );
        let [r2, g2, b2] = out.get_pixel(2, 0).0; // paper -> target
        assert!(
            r2 == 139 && g2 == 69 && b2 == 19,
            "white paper must become the target rgb({r2},{g2},{b2})"
        );
    }

    #[test]
    fn render_with_white_background_matches_no_background() {
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("blank.pdf");
        pdfreader_testkit::blank_pages(&path, 1).unwrap();

        let doc = Document::open(&path).unwrap();
        let white = pdfreader_core::types::Color::new("#FFFFFF".to_string());
        let a = doc.render_page(PageNumber::new(1), 1.0, None).unwrap();
        let b = doc
            .render_page(PageNumber::new(1), 1.0, Some(&white))
            .unwrap();
        assert_eq!(a.bytes, b.bytes);
    }

    #[test]
    fn render_with_background_recolors_white_substrate_pdf() {
        // Real-world PDFs (Word, browsers, LaTeX) draw an opaque white
        // rectangle over the media box, which defeats PDFium's clear-colour
        // step. The pixel-level paper tint must still recolour the page.
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("white_substrate.pdf");
        pdfreader_testkit::single_page_text_on_white(&path, "Hello PDF").unwrap();

        let doc = Document::open(&path).unwrap();
        let red = pdfreader_core::types::Color::new("#FF0000".to_string());
        let rendered = doc
            .render_page(PageNumber::new(1), 1.0, Some(&red))
            .unwrap();
        let img = image::load_from_memory_with_format(&rendered.bytes, image::ImageFormat::Png)
            .unwrap()
            .to_rgb8();
        // A corner of the page is blank white substrate — it must become red,
        // proving the tint works even when the PDF draws its own white rect.
        let pixel = img.get_pixel(2, 2);
        assert!(
            pixel[0] > 200 && pixel[1] < 60 && pixel[2] < 60,
            "expected red paper on white-substrate PDF, got rgb({}, {}, {})",
            pixel[0],
            pixel[1],
            pixel[2]
        );
    }

    #[test]
    fn page_geometry_returns_native_a4_size() {
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.pdf");
        pdfreader_testkit::single_page_text(&path, "Hello PDF").unwrap();

        let doc = Document::open(&path).unwrap();
        let geom = doc.page_geometry(PageNumber::new(1)).unwrap();
        assert!((geom.width_pt - pdfreader_testkit::A4_WIDTH as f64).abs() < 1.0);
        assert!((geom.height_pt - pdfreader_testkit::A4_HEIGHT as f64).abs() < 1.0);
        assert!(
            geom.rotation == 0
                || geom.rotation == 90
                || geom.rotation == 180
                || geom.rotation == 270
        );
    }

    #[test]
    fn outline_extracts_bookmark_tree() {
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("outline.pdf");
        pdfreader_testkit::outline_pdf(
            &path,
            3,
            &[
                pdfreader_testkit::OutlineSpec {
                    title: "First",
                    page: 1,
                },
                pdfreader_testkit::OutlineSpec {
                    title: "Third",
                    page: 3,
                },
            ],
        )
        .unwrap();

        let doc = Document::open(&path).unwrap();
        let outline = doc.outline().unwrap();
        assert_eq!(
            outline.len(),
            2,
            "expected two top-level bookmarks, got {outline:?}"
        );
        assert_eq!(outline[0].title, "First");
        assert_eq!(outline[0].page, Some(1));
        assert_eq!(outline[1].title, "Third");
        assert_eq!(outline[1].page, Some(3));
    }

    #[test]
    fn outline_is_empty_when_no_bookmarks() {
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bare.pdf");
        pdfreader_testkit::single_page_text(&path, "No outline").unwrap();

        let doc = Document::open(&path).unwrap();
        let outline = doc.outline().unwrap();
        assert!(
            outline.is_empty(),
            "expected empty outline, got {outline:?}"
        );
    }

    #[test]
    fn links_extracts_goto_and_uri() {
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("links.pdf");
        pdfreader_testkit::internal_link_pdf(&path).unwrap();

        let doc = Document::open(&path).unwrap();
        let links = doc.links(PageNumber::new(1)).unwrap();
        assert_eq!(links.len(), 2, "expected two links, got {links:?}");

        let has_goto = links
            .iter()
            .any(|l| matches!(l.target, crate::links::LinkTarget::GoTo { page: 2 }));
        let has_uri = links.iter().any(|l| {
            matches!(
                &l.target,
                crate::links::LinkTarget::Uri(u) if u == "https://example.com"
            )
        });
        assert!(has_goto, "missing GoTo link: {links:?}");
        assert!(has_uri, "missing URI link: {links:?}");

        for l in &links {
            assert!(l.right > l.left, "inverted x rect: {l:?}");
            assert!(l.top > l.bottom, "inverted y rect: {l:?}");
            assert!((0.0..=pdfreader_testkit::A4_WIDTH as f64).contains(&l.left));
            assert!((0.0..=pdfreader_testkit::A4_HEIGHT as f64).contains(&l.top));
        }
    }

    #[test]
    fn links_is_empty_on_page_without_links() {
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bare.pdf");
        pdfreader_testkit::single_page_text(&path, "no links").unwrap();

        let doc = Document::open(&path).unwrap();
        let links = doc.links(PageNumber::new(1)).unwrap();
        assert!(links.is_empty(), "expected no links, got {links:?}");
    }

    #[test]
    fn text_runs_returns_bbox_and_char_range() {
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("multi.pdf");
        pdfreader_testkit::multi_page_text(&path, 2).unwrap();

        let doc = Document::open(&path).unwrap();
        let runs = doc.text_runs(PageNumber::new(1)).unwrap();
        assert!(!runs.is_empty(), "expected some text runs on page 1");

        let full_text: String = runs.iter().map(|r| r.text.as_str()).collect();
        assert!(
            full_text.contains("Page 1"),
            "text layer should contain page label, got: {full_text}"
        );

        for run in &runs {
            assert!(run.right >= run.left, "inverted run rect: {run:?}");
            assert!(run.top >= run.bottom, "inverted run rect: {run:?}");
            assert!(
                run.char_end >= run.char_start,
                "inverted char range: {run:?}"
            );
            assert_eq!(run.page, PageNumber::new(1));
        }
    }

    #[test]
    fn page_geometry_reports_rotation() {
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        for degrees in [90, 180, 270] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join(format!("rot{degrees}.pdf"));
            pdfreader_testkit::rotated_page_pdf(&path, degrees).unwrap();

            let doc = Document::open(&path).unwrap();
            let geom = doc.page_geometry(PageNumber::new(1)).unwrap();
            assert_eq!(
                geom.rotation, degrees as u16,
                "rotation mismatch for {degrees}° page: {geom:?}",
            );
        }
    }
}
