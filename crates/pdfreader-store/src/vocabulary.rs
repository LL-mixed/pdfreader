//! Global vocabulary persistence under `~/.pdfreader/vocabulary.json`.
//!
//! Terms are keyed by a shared normalization function so the CLI and GUI
//! agree that differences in case, whitespace and surrounding punctuation do
//! not create duplicate entries. Writes use a sibling temporary file followed
//! by `fsync` and atomic rename so a crash cannot truncate the existing book.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io;
use std::path::Path;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::StorePaths;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VocabularyEntry {
    pub term: String,
    pub normalized_term: String,
    pub translation: String,
    pub source_language: String,
    pub target_language: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VocabularyBook {
    pub schema_version: u32,
    pub entries: BTreeMap<String, VocabularyEntry>,
}

impl VocabularyBook {
    pub const SCHEMA_VERSION: u32 = 1;
}

impl Default for VocabularyBook {
    fn default() -> Self {
        Self {
            schema_version: Self::SCHEMA_VERSION,
            entries: BTreeMap::new(),
        }
    }
}

/// Collapse whitespace, remove surrounding punctuation and lowercase a term.
/// Internal punctuation such as the apostrophe in `don't` remains meaningful.
pub fn normalize_vocabulary_term(term: &str) -> String {
    let collapsed = term.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .trim_matches(|ch: char| !ch.is_alphanumeric())
        .to_lowercase()
}

/// Load the global vocabulary, returning an empty book when no file exists.
/// Malformed or unsupported data is an error and is never overwritten here.
pub fn load_vocabulary(paths: &StorePaths) -> io::Result<VocabularyBook> {
    let target = paths.vocabulary_path();
    let bytes = match fs::read(&target) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok(VocabularyBook::default());
        }
        Err(err) => return Err(with_path(&target, err)),
    };
    let book: VocabularyBook = serde_json::from_slice(&bytes)
        .map_err(|err| io::Error::other(format!("{}: {err}", target.display())))?;
    if book.schema_version != VocabularyBook::SCHEMA_VERSION {
        return Err(io::Error::other(format!(
            "{}: unsupported vocabulary schema version {}",
            target.display(),
            book.schema_version
        )));
    }
    Ok(book)
}

pub fn lookup_vocabulary(paths: &StorePaths, term: &str) -> io::Result<Option<VocabularyEntry>> {
    let key = normalize_vocabulary_term(term);
    if key.is_empty() {
        return Ok(None);
    }
    Ok(load_vocabulary(paths)?.entries.get(&key).cloned())
}

pub fn list_vocabulary(paths: &StorePaths) -> io::Result<Vec<VocabularyEntry>> {
    Ok(load_vocabulary(paths)?.entries.into_values().collect())
}

pub fn upsert_vocabulary(
    paths: &StorePaths,
    term: &str,
    translation: &str,
    source_language: &str,
    target_language: &str,
) -> io::Result<VocabularyEntry> {
    let normalized_term = normalize_vocabulary_term(term);
    if normalized_term.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "vocabulary term must contain a letter or number",
        ));
    }
    let translation = translation.trim();
    if translation.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "vocabulary translation must not be empty",
        ));
    }

    let mut book = load_vocabulary(paths)?;
    let now = Utc::now();
    let created_at = book
        .entries
        .get(&normalized_term)
        .map_or(now, |entry| entry.created_at);
    let entry = VocabularyEntry {
        term: term.trim().to_string(),
        normalized_term: normalized_term.clone(),
        translation: translation.to_string(),
        source_language: source_language.to_string(),
        target_language: target_language.to_string(),
        created_at,
        updated_at: now,
    };
    book.entries.insert(normalized_term, entry.clone());
    save_vocabulary(paths, &book)?;
    Ok(entry)
}

pub fn remove_vocabulary(paths: &StorePaths, term: &str) -> io::Result<Option<VocabularyEntry>> {
    let key = normalize_vocabulary_term(term);
    if key.is_empty() {
        return Ok(None);
    }
    let mut book = load_vocabulary(paths)?;
    let removed = book.entries.remove(&key);
    if removed.is_some() {
        save_vocabulary(paths, &book)?;
    }
    Ok(removed)
}

fn save_vocabulary(paths: &StorePaths, book: &VocabularyBook) -> io::Result<()> {
    paths.ensure_dirs()?;
    let target = paths.vocabulary_path();
    let parent = target
        .parent()
        .ok_or_else(|| io::Error::other(format!("{}: no parent", target.display())))?;
    let tmp = parent.join(format!(".vocabulary.json.{}.tmp", std::process::id()));
    let bytes = serde_json::to_vec_pretty(book).map_err(io::Error::other)?;
    let result = (|| {
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(&tmp)?;
        use std::io::Write;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, &target)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(|err| with_path(&target, err))
}

fn with_path(path: &Path, err: io::Error) -> io::Error {
    io::Error::new(err.kind(), format!("{}: {err}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_paths(label: &str) -> (std::path::PathBuf, StorePaths) {
        let root = std::env::temp_dir().join(format!(
            "pdfreader-vocabulary-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&root);
        let paths = StorePaths::new(root.clone());
        (root, paths)
    }

    #[test]
    fn normalization_matches_case_spacing_and_surrounding_punctuation() {
        assert_eq!(
            normalize_vocabulary_term("  (Geometric\n scaling). "),
            "geometric scaling"
        );
        assert_eq!(normalize_vocabulary_term("Don't"), "don't");
        assert_eq!(normalize_vocabulary_term("中文"), "中文");
        assert_eq!(normalize_vocabulary_term("..."), "");
    }

    #[test]
    fn missing_file_loads_an_empty_book() {
        let (root, paths) = test_paths("missing");
        assert_eq!(load_vocabulary(&paths).unwrap(), VocabularyBook::default());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn upsert_lookup_list_and_remove_roundtrip() {
        let (root, paths) = test_paths("roundtrip");
        let inserted =
            upsert_vocabulary(&paths, "Geometric scaling", "几何缩放", "en", "zh-Hans").unwrap();
        assert_eq!(inserted.normalized_term, "geometric scaling");
        assert!(paths.vocabulary_path().exists());

        let looked_up = lookup_vocabulary(&paths, " (GEOMETRIC   scaling). ")
            .unwrap()
            .unwrap();
        assert_eq!(looked_up.translation, "几何缩放");
        assert_eq!(list_vocabulary(&paths).unwrap(), vec![inserted.clone()]);

        let removed = remove_vocabulary(&paths, "geometric scaling")
            .unwrap()
            .unwrap();
        assert_eq!(removed, inserted);
        assert!(lookup_vocabulary(&paths, "geometric scaling")
            .unwrap()
            .is_none());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn updating_preserves_created_at() {
        let (root, paths) = test_paths("update");
        let first = upsert_vocabulary(&paths, "term", "旧", "en", "zh-Hans").unwrap();
        let second = upsert_vocabulary(&paths, "TERM", "新", "en", "zh-Hans").unwrap();
        assert_eq!(second.created_at, first.created_at);
        assert_eq!(second.translation, "新");
        assert!(second.updated_at >= first.updated_at);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn malformed_file_is_not_overwritten() {
        let (root, paths) = test_paths("malformed");
        paths.ensure_dirs().unwrap();
        let malformed = b"{not valid json";
        fs::write(paths.vocabulary_path(), malformed).unwrap();

        assert!(lookup_vocabulary(&paths, "term").is_err());
        assert!(upsert_vocabulary(&paths, "term", "词", "en", "zh-Hans").is_err());
        assert_eq!(fs::read(paths.vocabulary_path()).unwrap(), malformed);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn empty_terms_and_translations_are_rejected() {
        let (root, paths) = test_paths("invalid");
        assert_eq!(
            upsert_vocabulary(&paths, "...", "词", "en", "zh-Hans")
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            upsert_vocabulary(&paths, "term", "  ", "en", "zh-Hans")
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidInput
        );
        let _ = fs::remove_dir_all(root);
    }
}
