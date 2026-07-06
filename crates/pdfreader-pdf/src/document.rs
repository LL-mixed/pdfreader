//! PDFium-backed document operations.
//!
//! `pdfium-render::PdfDocument<'a>` borrows from `&'a Pdfium`, so we cannot
//! return a value that owns both. Instead `Document` owns the `Pdfium` handle
//! and the file path; each method re-loads the PDF. This is cheap on the CLI
//! hot path and lets the GUI stage keep one app-level `Pdfium` separately.

use crate::geometry::PageGeometry;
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
            .map_err(|err| PdfError::OpenFailed {
                path: path.clone(),
                reason: err.to_string(),
            })?;
        drop(guard);
        Ok(Self { path, pdfium })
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

    /// Render the given 1-based page number at the requested scale.
    ///
    /// The page is rendered at its native size multiplied by `scale` and
    /// written to a PNG-encoded byte buffer.
    pub fn render_page(&self, page: PageNumber, scale: f64) -> Result<RenderedPage, PdfError> {
        self.with_pdfium(|doc| {
            let page_index = Self::page_index(doc, page)?;
            let pdf_page =
                doc.pages()
                    .get(page_index as i32)
                    .map_err(|err| PdfError::RenderFailed {
                        page: page.get(),
                        reason: err.to_string(),
                    })?;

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

            let image = bitmap.as_image().map_err(|err| PdfError::RenderFailed {
                page: page.get(),
                reason: err.to_string(),
            })?;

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

fn bind_pdfium() -> Result<std::sync::Arc<std::sync::Mutex<Pdfium>>, PdfError> {
    static PDFIUM: std::sync::OnceLock<Result<std::sync::Arc<std::sync::Mutex<Pdfium>>, String>> =
        std::sync::OnceLock::new();
    match PDFIUM.get_or_init(|| {
        if let Ok(lib_dir) = std::env::var("PDFIUM_DYNAMIC_LIB_PATH") {
            let lib_name = Pdfium::pdfium_platform_library_name_at_path(&lib_dir);
            return Pdfium::bind_to_library(lib_name)
                .map(Pdfium::new)
                .map(|p| std::sync::Arc::new(std::sync::Mutex::new(p)))
                .map_err(|err| {
                    format!("failed to bind to PDFIUM_DYNAMIC_LIB_PATH library: {err}")
                });
        }
        Pdfium::bind_to_system_library()
            .map(Pdfium::new)
            .map(|p| std::sync::Arc::new(std::sync::Mutex::new(p)))
            .map_err(|err| format!("no PDFium library found: {err}"))
    }) {
        Ok(pdfium) => Ok(std::sync::Arc::clone(pdfium)),
        Err(reason) => Err(PdfError::LibraryUnavailable(reason.clone())),
    }
}

#[cfg(test)]
fn pdfium_available() -> bool {
    bind_pdfium().is_ok()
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
        match doc.render_page(PageNumber::new(99), 1.0) {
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

        let rendered = doc.render_page(PageNumber::new(1), 1.0).unwrap();
        assert!(rendered.bytes.starts_with(&[0x89, b'P', b'N', b'G']));
        assert!(rendered.width > 0);
        assert!(rendered.height > 0);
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
}
