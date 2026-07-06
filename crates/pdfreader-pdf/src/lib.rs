//! PDF reader pdf: PDFium bindings wrapper, page rendering, text layer, links, outline.

pub mod document;
pub mod geometry;
pub mod outline;
pub mod text;

pub use document::{Document, PdfError, RenderedPage};
pub use outline::OutlineNode;
