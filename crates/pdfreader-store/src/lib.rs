//! PDF reader store: persistence under `~/.pdfreader/`, indexing, migrations.

pub mod migrate;
pub mod paths;
pub mod schema;
pub mod settings;

pub use migrate::{migrate, MigrationError};
pub use settings::{load, save};
