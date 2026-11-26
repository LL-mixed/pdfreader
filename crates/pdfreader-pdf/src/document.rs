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

    /// Return one geometry-bearing [`TextRun`] per character on the page.
    ///
    /// PDFium deliberately merges adjacent text with the same baseline and
    /// font into a single text segment, which is useful for a text layer but
    /// too coarse for pointer hit-testing: one segment can cover an entire
    /// line. Character runs retain PDFium's exact character indices and loose
    /// glyph boxes so selection endpoints can land between any two glyphs.
    pub fn text_characters(&self, page: PageNumber) -> Result<Vec<TextRun>, PdfError> {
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
            let mut characters = Vec::new();
            for character in text.chars().iter() {
                let Some(value) = character.unicode_string() else {
                    continue;
                };
                let bounds = character
                    .loose_bounds()
                    .or_else(|_| character.tight_bounds());
                let Ok(bounds) = bounds else {
                    continue;
                };
                let left = bounds.left().value as f64;
                let bottom = bounds.bottom().value as f64;
                let right = bounds.right().value as f64;
                let top = bounds.top().value as f64;
                if !left.is_finite()
                    || !bottom.is_finite()
                    || !right.is_finite()
                    || !top.is_finite()
                    || right <= left
                    || top <= bottom
                {
                    continue;
                }
                characters.push(TextRun {
                    text: value,
                    page,
                    left,
                    bottom,
                    right,
                    top,
                    char_start: character.index(),
                    char_end: character.index() + 1,
                });
            }
            Ok(characters)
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
    /// Background and foreground colours are applied to their semantic PDF
    /// objects before PDFium renders the page. In particular, broad light
    /// vector canvases exported from SVG are treated as paper, while smaller
    /// light artwork is preserved. When a background is set, PDFium renders
    /// on a transparent bitmap so unpainted paper can take the chosen colour
    /// independently of the dominant colour in the painted content.
    pub fn render_page(
        &self,
        page: PageNumber,
        scale: f64,
        background: Option<&pdfreader_core::types::Color>,
        foreground: Option<&pdfreader_core::types::Color>,
    ) -> Result<RenderedPage, PdfError> {
        self.with_pdfium(|doc| {
            let page_index = Self::page_index(doc, page)?;
            let mut pdf_page =
                doc.pages()
                    .get(page_index as i32)
                    .map_err(|err| PdfError::RenderFailed {
                        page: page.get(),
                        reason: err.to_string(),
                    })?;

            let bg = background.and_then(|c| rgb_from_hex(c.as_str()));
            let fg = foreground.and_then(|c| rgb_from_hex(c.as_str()));
            if bg.is_some() || fg.is_some() {
                pdf_page
                    .set_content_regeneration_strategy(PdfPageContentRegenerationStrategy::Manual);
                if let Some(bg) = bg {
                    let recoloured =
                        recolour_canvas_backgrounds(pdf_page.objects(), pdf_page.width().value, bg)
                            .map_err(|err| PdfError::RenderFailed {
                                page: page.get(),
                                reason: format!("cannot apply canvas background colour: {err}"),
                            })?;
                    if recoloured > 0 {
                        pdf_page
                            .regenerate_content()
                            .map_err(|err| PdfError::RenderFailed {
                                page: page.get(),
                                reason: format!("cannot regenerate recoloured page: {err}"),
                            })?;
                    }
                }
            }

            let mut config = PdfRenderConfig::new()
                .set_target_width((pdf_page.width().value as f64 * scale) as i32)
                .set_maximum_height((pdf_page.height().value as f64 * scale) as i32);
            if bg.is_some() {
                config = config.set_clear_color(PdfColor::WHITE.with_alpha(0));
            }

            // When both colours are set, retain a render made before changing
            // text objects. The before/after difference is an exact text mask,
            // which keeps a foreground equal to the original paper colour from
            // being swallowed by the later background replacement.
            let before_foreground = if bg.is_some() && fg.is_some() {
                Some(render_pdfium_page_image(&pdf_page, &config, page.get())?)
            } else {
                None
            };

            if let Some(fg) = fg {
                let recoloured = recolour_text_objects(pdf_page.objects(), fg).map_err(|err| {
                    PdfError::RenderFailed {
                        page: page.get(),
                        reason: format!("cannot apply text colour: {err}"),
                    }
                })?;
                if recoloured > 0 {
                    pdf_page
                        .regenerate_content()
                        .map_err(|err| PdfError::RenderFailed {
                            page: page.get(),
                            reason: format!("cannot regenerate recoloured page: {err}"),
                        })?;
                }
            }

            let mut image = render_pdfium_page_image(&pdf_page, &config, page.get())?;

            if let Some(bg) = bg {
                if let (Some(before), Some(fg)) = (before_foreground.as_ref(), fg) {
                    recolour_background_with_foreground_mask(&mut image, before, bg, fg);
                } else {
                    recolour_background(&mut image, bg);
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

fn render_pdfium_page_image(
    page: &PdfPage<'_>,
    config: &PdfRenderConfig,
    page_number: usize,
) -> Result<image::RgbaImage, PdfError> {
    let bitmap = page
        .render_with_config(config)
        .map_err(|err| PdfError::RenderFailed {
            page: page_number,
            reason: err.to_string(),
        })?;
    bitmap
        .as_image()
        .map(image::DynamicImage::into_rgba8)
        .map_err(|err| PdfError::RenderFailed {
            page: page_number,
            reason: err.to_string(),
        })
}

/// Recolour broad, light vector surfaces that behave as embedded document
/// canvases. Browser- and Quartz-exported SVGs commonly become a white filled
/// rectangle clipped to the SVG bounds. Looking only at the dominant bitmap
/// colour misses these surfaces on dark or very long pages, while recolouring
/// every white path would destroy meaningful white artwork.
fn recolour_canvas_backgrounds(
    objects: &PdfPageObjects<'_>,
    container_width: f32,
    background: [u8; 3],
) -> Result<usize, PdfiumError> {
    let mut recoloured = 0;
    for object in objects.iter() {
        recoloured += recolour_canvas_background_object(object, container_width, background)?;
    }
    Ok(recoloured)
}

fn recolour_canvas_background_object(
    mut object: PdfPageObject<'_>,
    container_width: f32,
    background: [u8; 3],
) -> Result<usize, PdfiumError> {
    const MIN_CANVAS_WIDTH_RATIO: f32 = 0.5;
    const MIN_CANVAS_HEIGHT_TO_WIDTH_RATIO: f32 = 0.1;
    const LIGHT_CHANNEL_MINIMUM: u8 = 245;

    let object_width = object.width()?.value.abs();
    let object_height = object.height()?.value.abs();
    match &mut object {
        PdfPageObject::Path(path) => {
            if path.fill_mode()? == PdfPathFillMode::None
                || object_width < container_width * MIN_CANVAS_WIDTH_RATIO
                || object_height < container_width * MIN_CANVAS_HEIGHT_TO_WIDTH_RATIO
            {
                return Ok(0);
            }
            let fill = path.fill_color()?;
            if fill.red() < LIGHT_CHANNEL_MINIMUM
                || fill.green() < LIGHT_CHANNEL_MINIMUM
                || fill.blue() < LIGHT_CHANNEL_MINIMUM
                || [fill.red(), fill.green(), fill.blue()] == background
            {
                return Ok(0);
            }
            path.set_fill_color(PdfColor::new(
                background[0],
                background[1],
                background[2],
                fill.alpha(),
            ))?;
            Ok(1)
        }
        PdfPageObject::XObjectForm(form) => {
            let mut recoloured = 0;
            for index in form.as_range() {
                recoloured +=
                    recolour_canvas_background_object(form.get(index)?, object_width, background)?;
            }
            Ok(recoloured)
        }
        _ => Ok(0),
    }
}

fn recolour_text_objects(
    objects: &PdfPageObjects<'_>,
    foreground: [u8; 3],
) -> Result<usize, PdfiumError> {
    let mut recoloured = 0;
    for object in objects.iter() {
        recoloured += recolour_text_object(object, foreground)?;
    }
    Ok(recoloured)
}

fn recolour_text_object(
    mut object: PdfPageObject<'_>,
    foreground: [u8; 3],
) -> Result<usize, PdfiumError> {
    match &mut object {
        PdfPageObject::Text(text) => {
            let fill_alpha = text.fill_color()?.alpha();
            let stroke_alpha = text.stroke_color()?.alpha();
            text.set_fill_color(PdfColor::new(
                foreground[0],
                foreground[1],
                foreground[2],
                fill_alpha,
            ))?;
            text.set_stroke_color(PdfColor::new(
                foreground[0],
                foreground[1],
                foreground[2],
                stroke_alpha,
            ))?;
            Ok(1)
        }
        PdfPageObject::XObjectForm(form) => {
            let mut recoloured = 0;
            for index in form.as_range() {
                recoloured += recolour_text_object(form.get(index)?, foreground)?;
            }
            Ok(recoloured)
        }
        _ => Ok(0),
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

/// Replace the dominant page substrate while preserving rendered content.
///
/// For a rendered pixel `P`, source substrate `S`, and content colour `C`, the
/// compositing model is `P = S*p + C*(1-p)`. [`paper_contribution`] finds the
/// greatest valid `p` for all three channels, so the replacement is simply
/// `P + (target - S)*p`. Exact paper maps to the target, content cores stay
/// unchanged, and anti-aliased edges move cleanly onto the new background.
fn recolour_background(img: &mut image::RgbaImage, target: [u8; 3]) {
    let source = dominant_background_colour(img).filter(|source| *source != target);
    for pixel in img.pixels_mut() {
        if pixel[3] < 255 {
            *pixel = composite_on_paper(*pixel, target);
            continue;
        }
        let Some(source) = source else { continue };
        let image::Rgba([r, g, b, _]) = *pixel;
        let original = [r, g, b];
        let paper = paper_contribution(original, source);
        let mut output = [0; 3];
        for channel in 0..3 {
            output[channel] = (original[channel] as f32
                + (target[channel] as f32 - source[channel] as f32) * paper)
                .round()
                .clamp(0.0, 255.0) as u8;
        }
        *pixel = image::Rgba([output[0], output[1], output[2], 255]);
    }
}

/// Replace the page substrate while restoring pixels changed by semantic text
/// recolouring. Comparing renders from immediately before and after the text
/// mutation isolates PDF text objects. On light paper, neutral raster ink is
/// also mapped to the foreground so scanned or screenshot-based text remains
/// readable; saturated artwork retains its original colour. The lower paper
/// contribution of the two renders supplies glyph coverage when either the
/// source or target foreground equals the paper.
fn recolour_background_with_foreground_mask(
    img: &mut image::RgbaImage,
    before_foreground: &image::RgbaImage,
    background: [u8; 3],
    foreground: [u8; 3],
) {
    if before_foreground.dimensions() != img.dimensions() {
        recolour_background(img, background);
        return;
    }
    let source = dominant_background_colour(before_foreground);
    let light_source = source.is_some_and(|source| colour_luminance(source) >= 0.75);
    for (after_pixel, before_pixel) in img.pixels_mut().zip(before_foreground.pixels()) {
        if before_pixel[3] < 255 || after_pixel[3] < 255 {
            *after_pixel = composite_on_paper(*after_pixel, background);
            continue;
        }
        let Some(source) = source else { continue };
        let before_rgb = [before_pixel[0], before_pixel[1], before_pixel[2]];
        let after_rgb = [after_pixel[0], after_pixel[1], after_pixel[2]];
        let semantic_text = before_pixel != after_pixel;
        let raster_ink = light_source && is_neutral_ink(before_rgb);
        let paper = if semantic_text {
            paper_contribution(before_rgb, source).min(paper_contribution(after_rgb, source))
        } else {
            paper_contribution(before_rgb, source)
        };
        let content = if semantic_text || raster_ink {
            foreground
        } else {
            before_rgb
        };
        let mut rgb = [0_u8; 3];
        for channel in 0..3 {
            rgb[channel] = (background[channel] as f32 * paper
                + content[channel] as f32 * (1.0 - paper))
                .round()
                .clamp(0.0, 255.0) as u8;
        }
        *after_pixel = image::Rgba([rgb[0], rgb[1], rgb[2], 255]);
    }
}

fn composite_on_paper(pixel: image::Rgba<u8>, paper: [u8; 3]) -> image::Rgba<u8> {
    let alpha = u32::from(pixel[3]);
    let mut output = image::Rgba([paper[0], paper[1], paper[2], 255]);
    if alpha != 0 {
        for channel in 0..3 {
            output[channel] = ((u32::from(pixel[channel]) * alpha
                + u32::from(paper[channel]) * (255 - alpha)
                + 127)
                / 255) as u8;
        }
    }
    output
}

fn colour_luminance([r, g, b]: [u8; 3]) -> f32 {
    (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) / 255.0
}

fn is_neutral_ink([r, g, b]: [u8; 3]) -> bool {
    const MAX_CHROMA: u8 = 24;
    const MAX_INK_CHANNEL: u8 = 230;
    let darkest = r.min(g).min(b);
    let lightest = r.max(g).max(b);
    lightest < MAX_INK_CHANNEL && lightest - darkest <= MAX_CHROMA
}

fn dominant_background_colour(img: &image::RgbaImage) -> Option<[u8; 3]> {
    const CHANNEL_BITS: usize = 5;
    const CHANNEL_BINS: usize = 1 << CHANNEL_BITS;
    const BIN_COUNT: usize = CHANNEL_BINS * CHANNEL_BINS * CHANNEL_BINS;
    const MAX_SAMPLES: usize = 65_536;
    const MIN_DOMINANT_PERCENT: usize = 2;

    let stride = img.pixels().len().div_ceil(MAX_SAMPLES).max(1);
    // Sample on white paper to retain the original substrate inference for
    // painted pixels. Actual unpainted pixels are handled using alpha.
    let samples = img.pixels().step_by(stride).map(|pixel| {
        let pixel = if pixel[3] < 255 {
            composite_on_paper(*pixel, [255; 3])
        } else {
            *pixel
        };
        [pixel[0], pixel[1], pixel[2]]
    });
    let mut bins = vec![0_u32; BIN_COUNT];
    let mut sample_count = 0_usize;
    for rgb in samples.clone() {
        bins[colour_bin(rgb)] += 1;
        sample_count += 1;
    }
    let (dominant_bin, dominant_count) = bins
        .iter()
        .copied()
        .enumerate()
        .max_by_key(|(_, count)| *count)?;
    if sample_count == 0 || dominant_count as usize * 100 < sample_count * MIN_DOMINANT_PERCENT {
        return None;
    }

    let mut exact_colours = [0_u32; 512];
    for rgb in samples {
        if colour_bin(rgb) != dominant_bin {
            continue;
        }
        let exact_index = (usize::from(rgb[0] & 7) << 6)
            | (usize::from(rgb[1] & 7) << 3)
            | usize::from(rgb[2] & 7);
        exact_colours[exact_index] += 1;
    }
    let (exact_index, exact_count) = exact_colours
        .iter()
        .copied()
        .enumerate()
        .max_by_key(|(_, count)| *count)?;
    (exact_count > 0).then(|| {
        let high_r = ((dominant_bin >> 10) & 31) << 3;
        let high_g = ((dominant_bin >> 5) & 31) << 3;
        let high_b = (dominant_bin & 31) << 3;
        [
            (high_r | ((exact_index >> 6) & 7)) as u8,
            (high_g | ((exact_index >> 3) & 7)) as u8,
            (high_b | (exact_index & 7)) as u8,
        ]
    })
}

fn colour_bin([r, g, b]: [u8; 3]) -> usize {
    let shift = u8::BITS as usize - 5;
    ((r as usize >> shift) << 10) | ((g as usize >> shift) << 5) | (b as usize >> shift)
}

fn paper_contribution(pixel: [u8; 3], source: [u8; 3]) -> f32 {
    let mut paper = 1.0_f32;
    for channel in 0..3 {
        let value = pixel[channel] as f32;
        let substrate = source[channel] as f32;
        if substrate > 0.0 {
            paper = paper.min(value / substrate);
        }
        if substrate < 255.0 {
            paper = paper.min((255.0 - value) / (255.0 - substrate));
        }
    }
    paper.clamp(0.0, 1.0)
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
        match doc.render_page(PageNumber::new(99), 1.0, None, None) {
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

        let rendered = doc
            .render_page(PageNumber::new(1), 1.0, None, None)
            .unwrap();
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
            .render_page(PageNumber::new(1), 1.0, Some(&red), None)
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
            .render_page(PageNumber::new(1), 1.0, Some(&red), None)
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
            .render_page(PageNumber::new(1), 1.0, Some(&red), None)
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
        recolour_background(&mut img, [139, 69, 19]); // brown target
        let [r0, g0, b0, _] = img.get_pixel(0, 0).0; // blue core preserved
        assert!(
            b0 > 200 && r0 < 40,
            "blue link core must stay blue, got rgb({r0},{g0},{b0})"
        );
        let [r1, g1, b1, _] = img.get_pixel(1, 0).0; // light edge -> brown-ish, not white
        assert!(
            r1 < 200 && g1 < 180 && b1 < 180,
            "light coloured edge must be tinted brown, not left white rgb({r1},{g1},{b1})"
        );
        let [r2, g2, b2, _] = img.get_pixel(2, 0).0; // paper -> target
        assert!(
            r2 == 139 && g2 == 69 && b2 == 19,
            "white paper must become the target rgb({r2},{g2},{b2})"
        );
    }

    #[test]
    fn recolour_background_handles_dark_paper_without_dimming_light_ink() {
        let mut img = image::RgbaImage::new(5, 1);
        img.put_pixel(0, 0, image::Rgba([13, 17, 23, 255]));
        img.put_pixel(1, 0, image::Rgba([13, 17, 23, 255]));
        img.put_pixel(2, 0, image::Rgba([13, 17, 23, 255]));
        img.put_pixel(3, 0, image::Rgba([134, 136, 139, 255]));
        img.put_pixel(4, 0, image::Rgba([255, 255, 255, 255]));
        recolour_background(&mut img, [0, 0, 0]);

        let [r0, g0, b0, _] = img.get_pixel(0, 0).0;
        assert!(
            r0 == 0 && g0 == 0 && b0 == 0,
            "dark paper must become black, got rgb({r0},{g0},{b0})"
        );
        let [r2, g2, b2, _] = img.get_pixel(4, 0).0;
        assert!(
            r2 == 255 && g2 == 255 && b2 == 255,
            "light ink must stay white, got rgb({r2},{g2},{b2})"
        );
        let [r1, g1, b1, _] = img.get_pixel(3, 0).0;
        assert!(
            (r1 as i32 - 128).abs() <= 1
                && (g1 as i32 - 128).abs() <= 1
                && (b1 as i32 - 128).abs() <= 1,
            "anti-aliased edge must stay at half coverage, got rgb({r1},{g1},{b1})"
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
        let a = doc
            .render_page(PageNumber::new(1), 1.0, None, None)
            .unwrap();
        let b = doc
            .render_page(PageNumber::new(1), 1.0, Some(&white), None)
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
            .render_page(PageNumber::new(1), 1.0, Some(&red), None)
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
    fn white_foreground_survives_recolouring_white_paper_to_black() {
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("default_white_paper_black_text.pdf");
        pdfreader_testkit::single_page_text(&path, "Hello PDF").unwrap();

        let doc = Document::open(&path).unwrap();
        let black = pdfreader_core::types::Color::new("#000000".to_string());
        let white = pdfreader_core::types::Color::new("#FFFFFF".to_string());
        let rendered = doc
            .render_page(PageNumber::new(1), 1.0, Some(&black), Some(&white))
            .unwrap();
        let img = image::load_from_memory_with_format(&rendered.bytes, image::ImageFormat::Png)
            .unwrap()
            .to_rgb8();

        let paper = img.get_pixel(2, 2);
        assert!(paper[0] < 3 && paper[1] < 3 && paper[2] < 3);
        let white_text_pixels = img
            .enumerate_pixels()
            .filter(|(x, y, pixel)| {
                (90..260).contains(x)
                    && (110..165).contains(y)
                    && pixel[0] > 220
                    && pixel[1] > 220
                    && pixel[2] > 220
            })
            .count();
        assert!(
            white_text_pixels > 30,
            "white foreground must remain visible on black paper, found {white_text_pixels} pixels"
        );
    }

    #[test]
    fn raster_neutral_ink_uses_foreground_without_recolouring_blue_artwork() {
        let mut before = image::RgbaImage::from_pixel(6, 1, image::Rgba([255, 255, 255, 255]));
        before.put_pixel(4, 0, image::Rgba([32, 32, 32, 255]));
        before.put_pixel(5, 0, image::Rgba([10, 80, 160, 255]));
        let mut output = before.clone();

        recolour_background_with_foreground_mask(&mut output, &before, [0, 0, 0], [255, 255, 255]);

        assert_eq!(output.get_pixel(0, 0).0, [0, 0, 0, 255]);
        let ink = output.get_pixel(4, 0);
        assert!(ink[0] > 210 && ink[1] > 210 && ink[2] > 210);
        let artwork = output.get_pixel(5, 0);
        assert!(artwork[2] > artwork[1] && artwork[1] > artwork[0]);
    }

    #[test]
    fn foreground_recolors_light_text_without_recoloring_light_shapes() {
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dark_substrate.pdf");
        pdfreader_testkit::single_page_text_on_dark(&path, "Hello PDF").unwrap();

        let doc = Document::open(&path).unwrap();
        let magenta = pdfreader_core::types::Color::new("#FF40FF".to_string());
        let rendered = doc
            .render_page(PageNumber::new(1), 1.0, None, Some(&magenta))
            .unwrap();
        let img = image::load_from_memory_with_format(&rendered.bytes, image::ImageFormat::Png)
            .unwrap()
            .to_rgb8();

        let paper = img.get_pixel(2, 2);
        assert!(
            paper[0] < 25 && paper[1] < 30 && paper[2] < 35,
            "foreground must not recolor the paper, got rgb({}, {}, {})",
            paper[0],
            paper[1],
            paper[2]
        );

        let magenta_text_pixels = img
            .enumerate_pixels()
            .filter(|(x, y, pixel)| {
                (90..260).contains(x)
                    && (110..165).contains(y)
                    && pixel[0] > 220
                    && pixel[1] < 110
                    && pixel[2] > 220
            })
            .count();
        assert!(
            magenta_text_pixels > 30,
            "expected magenta text pixels, found {magenta_text_pixels}"
        );

        let shape = img.get_pixel(450, 140);
        assert!(
            shape[0] > 245 && shape[1] > 245 && shape[2] > 245,
            "non-text white shape must stay white, got rgb({}, {}, {})",
            shape[0],
            shape[1],
            shape[2]
        );
    }

    #[test]
    fn background_recolors_dark_substrate_without_dimming_light_text() {
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dark_substrate.pdf");
        pdfreader_testkit::single_page_text_on_dark(&path, "Hello PDF").unwrap();

        let doc = Document::open(&path).unwrap();
        let black = pdfreader_core::types::Color::new("#000000".to_string());
        let rendered = doc
            .render_page(PageNumber::new(1), 1.0, Some(&black), None)
            .unwrap();
        let img = image::load_from_memory_with_format(&rendered.bytes, image::ImageFormat::Png)
            .unwrap()
            .to_rgb8();

        let paper = img.get_pixel(2, 2);
        assert!(
            paper[0] < 3 && paper[1] < 3 && paper[2] < 3,
            "dark substrate must become black, got rgb({}, {}, {})",
            paper[0],
            paper[1],
            paper[2]
        );

        let light_text_pixels = img
            .enumerate_pixels()
            .filter(|(x, y, pixel)| {
                (90..260).contains(x)
                    && (110..165).contains(y)
                    && pixel[0] > 220
                    && pixel[1] > 220
                    && pixel[2] > 220
            })
            .count();
        assert!(
            light_text_pixels > 30,
            "light text must remain readable, found {light_text_pixels} pixels"
        );
    }

    #[test]
    fn background_recolors_unpainted_margins_around_a_dark_canvas() {
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("inset_dark_canvas.pdf");
        pdfreader_testkit::single_page_text_on_inset_dark(&path, "Canvas text").unwrap();

        let doc = Document::open(&path).unwrap();
        let black = pdfreader_core::types::Color::new("#000000".to_string());
        let magenta = pdfreader_core::types::Color::new("#FF40FF".to_string());

        for (foreground, expected_text) in
            [(None, [255, 255, 255]), (Some(&magenta), [255, 64, 255])]
        {
            let rendered = doc
                .render_page(PageNumber::new(1), 1.0, Some(&black), foreground)
                .unwrap();
            let img = image::load_from_memory(&rendered.bytes).unwrap().to_rgba8();
            let (width, height) = img.dimensions();

            for (x, y) in [
                (width / 2, 20),
                (20, height / 2),
                (width - 20, height / 2),
                (width / 2, height - 20),
                (width / 2, height / 2),
            ] {
                assert_eq!(img.get_pixel(x, y).0, [0, 0, 0, 255], "paper at ({x}, {y})");
            }
            assert_eq!(img.get_pixel(450, 140).0, [255, 255, 255, 255]);
            let text_pixels = img
                .enumerate_pixels()
                .filter(|(x, y, pixel)| {
                    (90..260).contains(x) && (110..165).contains(y) && pixel.0[..3] == expected_text
                })
                .count();
            assert!(
                text_pixels > 30,
                "expected visible text, found {text_pixels} pixels"
            );
        }
    }

    #[test]
    fn background_recolors_embedded_white_canvas_but_preserves_small_white_shape() {
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("embedded_canvas.pdf");
        pdfreader_testkit::single_page_with_embedded_white_canvas(&path, "Canvas text").unwrap();

        let doc = Document::open(&path).unwrap();
        let black = pdfreader_core::types::Color::new("#000000".to_string());
        let white = pdfreader_core::types::Color::new("#FFFFFF".to_string());
        let rendered = doc
            .render_page(PageNumber::new(1), 1.0, Some(&black), Some(&white))
            .unwrap();
        let img = image::load_from_memory_with_format(&rendered.bytes, image::ImageFormat::Png)
            .unwrap()
            .to_rgb8();

        let canvas = img.get_pixel(50, 400);
        assert!(
            canvas[0] < 3 && canvas[1] < 3 && canvas[2] < 3,
            "embedded canvas must follow the black background, got rgb({}, {}, {})",
            canvas[0],
            canvas[1],
            canvas[2]
        );

        let white_text_pixels = img
            .enumerate_pixels()
            .filter(|(x, y, pixel)| {
                (90..260).contains(x)
                    && (410..465).contains(y)
                    && pixel[0] > 220
                    && pixel[1] > 220
                    && pixel[2] > 220
            })
            .count();
        assert!(
            white_text_pixels > 30,
            "foreground text on the canvas must stay white, found {white_text_pixels} pixels"
        );

        let shape = img.get_pixel(450, 140);
        assert!(
            shape[0] > 245 && shape[1] > 245 && shape[2] > 245,
            "small white artwork must stay white, got rgb({}, {}, {})",
            shape[0],
            shape[1],
            shape[2]
        );
    }

    #[test]
    fn foreground_and_background_remain_independent_on_dark_pdf() {
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dark_substrate.pdf");
        pdfreader_testkit::single_page_text_on_dark(&path, "Hello PDF").unwrap();

        let doc = Document::open(&path).unwrap();
        let black = pdfreader_core::types::Color::new("#000000".to_string());
        let magenta = pdfreader_core::types::Color::new("#FF40FF".to_string());
        let rendered = doc
            .render_page(PageNumber::new(1), 1.0, Some(&black), Some(&magenta))
            .unwrap();
        let img = image::load_from_memory_with_format(&rendered.bytes, image::ImageFormat::Png)
            .unwrap()
            .to_rgb8();

        let paper = img.get_pixel(2, 2);
        assert!(paper[0] < 3 && paper[1] < 3 && paper[2] < 3);
        let magenta_text_pixels = img
            .enumerate_pixels()
            .filter(|(x, y, pixel)| {
                (90..260).contains(x)
                    && (110..165).contains(y)
                    && pixel[0] > 220
                    && pixel[1] < 110
                    && pixel[2] > 220
            })
            .count();
        assert!(
            magenta_text_pixels > 30,
            "expected magenta text on black paper, found {magenta_text_pixels} pixels"
        );
        let shape = img.get_pixel(450, 140);
        assert!(shape[0] > 245 && shape[1] > 245 && shape[2] > 245);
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
    fn text_characters_preserve_individual_glyph_geometry() {
        if !pdfium_available() {
            eprintln!("skipping: no PDFium library available");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("characters.pdf");
        pdfreader_testkit::single_page_text(&path, "select this text").unwrap();

        let doc = Document::open(&path).unwrap();
        let characters = doc.text_characters(PageNumber::new(1)).unwrap();
        let extracted: String = characters
            .iter()
            .map(|character| character.text.as_str())
            .collect();
        assert_eq!(extracted, "select this text");
        assert_eq!(characters.len(), "select this text".chars().count());
        for (index, character) in characters.iter().enumerate() {
            assert_eq!(character.char_start, index);
            assert_eq!(character.char_end, index + 1);
            assert!(character.right > character.left);
            assert!(character.top > character.bottom);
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
