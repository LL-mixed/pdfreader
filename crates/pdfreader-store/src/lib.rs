//! PDF reader store: persistence under `~/.pdfreader/`, indexing, migrations.

pub mod paths;
pub mod schema;
pub mod settings;

pub use settings::{load, save};
