use pdfreader_core::types::DocumentId;
use std::env;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct StorePaths {
    root: PathBuf,
}

impl StorePaths {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn default_root() -> PathBuf {
        // Explicit override always wins (used by tests / CLI).
        if let Ok(home) = env::var("PDFREADER_HOME") {
            return PathBuf::from(home);
        }
        // Desktop convention: ~/.pdfreader/
        if let Ok(home) = env::var("HOME") {
            return PathBuf::from(home).join(".pdfreader");
        }
        // Android: the process has no HOME env var. Fall back to the app's
        // private files directory (/data/data/<pkg>/files), which is the
        // conventional, always-writable per-app storage location. The package
        // name matches the identifier in tauri.conf.json.
        #[cfg(target_os = "android")]
        {
            return PathBuf::from("/data/data/com.pdfreader/files");
        }
        #[cfg(not(target_os = "android"))]
        {
            panic!("HOME environment variable not set")
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config_path(&self) -> PathBuf {
        self.root.join("config.json")
    }

    pub fn vocabulary_path(&self) -> PathBuf {
        self.root.join("vocabulary.json")
    }

    pub fn documents_dir(&self) -> PathBuf {
        self.root.join("documents")
    }

    pub fn document_path(&self, id: &DocumentId) -> PathBuf {
        self.documents_dir().join(format!("{}.json", id))
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.root.join("cache")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("logs")
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.root)?;
        std::fs::create_dir_all(self.documents_dir())?;
        std::fs::create_dir_all(self.cache_dir())?;
        std::fs::create_dir_all(self.logs_dir())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_root_respects_pdfreader_home() {
        let original = env::var("PDFREADER_HOME").ok();
        env::set_var("PDFREADER_HOME", "/tmp/pdfreader-test-home");
        let root = StorePaths::default_root();
        assert_eq!(root, PathBuf::from("/tmp/pdfreader-test-home"));
        match original {
            Some(v) => env::set_var("PDFREADER_HOME", v),
            None => env::remove_var("PDFREADER_HOME"),
        }
    }

    #[test]
    fn ensure_dirs_creates_subdirectories() {
        let tmp = std::env::temp_dir().join(format!("pdfreader-store-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let paths = StorePaths::new(tmp.clone());
        paths.ensure_dirs().unwrap();
        assert!(paths.documents_dir().exists());
        assert!(paths.cache_dir().exists());
        assert!(paths.logs_dir().exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn document_path_format() {
        let paths = StorePaths::new(PathBuf::from("/home/user/.pdfreader"));
        let id = DocumentId::new("abc123".to_string());
        assert_eq!(
            paths.document_path(&id),
            PathBuf::from("/home/user/.pdfreader/documents/abc123.json")
        );
    }

    #[test]
    fn vocabulary_path_is_global_store_file() {
        let paths = StorePaths::new(PathBuf::from("/home/user/.pdfreader"));
        assert_eq!(
            paths.vocabulary_path(),
            PathBuf::from("/home/user/.pdfreader/vocabulary.json")
        );
    }
}
