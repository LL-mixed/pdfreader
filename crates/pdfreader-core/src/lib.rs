//! PDF reader core: document state, settings model, command handling, error types.

pub mod error;
pub mod navigation;
pub mod session;
pub mod types;

pub use error::{CloseWarning, Error, Result};
pub use navigation::NavigationStack;
pub use session::DocumentSession;
