//! PDF reader core: document state, settings model, command handling, error types.

pub mod error;
pub mod geometry;
pub mod navigation;
pub mod selection;
pub mod session;
pub mod types;

pub use error::{CloseWarning, Error, Result};
pub use geometry::{
    page_offset, page_transform, page_viewport_size, viewport_to_pdf, Affine, PdfPoint,
    ViewportPoint,
};
pub use navigation::NavigationStack;
pub use selection::{
    normalized_range, SelectionMachine, SelectionRange, SelectionState, TextPosition,
};
pub use session::DocumentSession;
