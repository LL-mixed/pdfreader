//! PDF reader store: persistence under `~/.pdfreader/`, indexing, migrations.

pub mod config;
pub mod migrate;
pub mod paths;
pub mod schema;
pub mod settings;

pub use config::{
    load as load_config, save as save_config, DefaultSettings, GlobalConfig, RecentDocument,
};
pub use migrate::{migrate, MigrationError};
pub use settings::{load, save};
