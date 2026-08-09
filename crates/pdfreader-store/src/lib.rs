//! PDF reader store: persistence under `~/.pdfreader/`, indexing, migrations.

pub mod config;
pub mod identity;
pub mod logging;
pub mod migrate;
pub mod paths;
pub mod schema;
pub mod settings;
pub mod vocabulary;

pub use config::{
    load as load_config, save as save_config, DefaultSettings, GlobalConfig, RecentDocument,
};
pub use identity::{
    normalize_path, stable_id_from_bytes, stable_id_from_file, transient_id, transient_id_for_path,
};
pub use logging::{Level, Logger};
pub use migrate::{migrate, migrate_config, MigrationError};
pub use paths::StorePaths;
pub use settings::{load, migrate_document_id, save};
pub use vocabulary::{
    list_vocabulary, load_vocabulary, lookup_vocabulary, normalize_vocabulary_term,
    remove_vocabulary, upsert_vocabulary, VocabularyBook, VocabularyEntry,
};
