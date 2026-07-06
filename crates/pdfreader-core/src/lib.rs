//! PDF reader core: document state, settings model, command handling, error types.

pub mod error;
pub mod types;

pub use error::{CloseWarning, Error, Result};
