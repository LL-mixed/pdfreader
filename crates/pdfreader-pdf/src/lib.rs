//! PDF reader pdf: PDFium bindings wrapper, page rendering, text layer, links, outline.

pub mod document;
pub mod geometry;
pub mod links;
pub mod outline;
pub mod text;

pub use document::{Document, PdfError, RenderedPage};
pub use geometry::PageGeometry;
pub use links::{LinkAnnotation, LinkTarget};
pub use outline::OutlineNode;
pub use text::TextRun;
