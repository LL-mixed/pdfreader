//! xtask: download, build, package, clean, verify tasks for pdfreader.

mod fetch_pdfium;
mod lock;
mod platform;

use crate::lock::PdfiumLock;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "xtask")]
#[command(about = "PDF reader build and verification tasks")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Download and extract the locked PDFium binary for the host platform.
    FetchPdfium,
    Build {
        #[arg(long, value_enum)]
        target: Target,
        #[arg(long)]
        out: String,
    },
    VerifyFixtures {
        #[arg(long)]
        fixture: Option<String>,
    },
    FetchFixtures,
    BenchOpen {
        #[arg(long)]
        fixture: String,
        #[arg(long, default_value = "5")]
        runs: u32,
    },
    /// Remove build artifacts in `outputs/` and rendered-page cache.
    Clean,
}

#[derive(Clone, Copy, Debug, clap::ValueEnum)]
enum Target {
    Macos,
    Linux,
    Android,
}

fn main() {
    if let Err(err) = run() {
        eprintln!("xtask: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let workspace_root = workspace_root()?;
    match cli.command {
        Commands::FetchPdfium => {
            let mut lock = PdfiumLock::read(&workspace_root)?;
            let install_dir = fetch_pdfium::fetch_host(&mut lock, &workspace_root)
                .map_err(|err| Box::new(err) as Box<dyn std::error::Error>)?;
            println!("PDFIUM_DYNAMIC_LIB_PATH={}", install_dir.display());
            Ok(())
        }
        Commands::Build { target, out } => {
            println!("build: target={target:?}, out={out} - to be implemented in P1+");
            Ok(())
        }
        Commands::VerifyFixtures { fixture } => {
            verify_fixtures(&workspace_root, fixture.as_deref())
        }
        Commands::FetchFixtures => {
            println!("fetch-fixtures - to be implemented in P1+");
            Ok(())
        }
        Commands::BenchOpen { fixture, runs } => {
            println!("bench-open: fixture={fixture}, runs={runs} - to be implemented in P1+");
            Ok(())
        }
        Commands::Clean => clean(&workspace_root),
    }
}

fn workspace_root() -> Result<PathBuf, std::io::Error> {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::current_dir().unwrap());
    Ok(manifest_dir
        .parent()
        .ok_or_else(|| std::io::Error::other("cannot locate workspace root"))?
        .to_path_buf())
}

/// Canonical expected-JSON files (design.md:583).
const EXPECTED_JSON: &[&str] = &["outline", "links", "text", "geometry", "settings"];

/// `cargo xtask verify-fixtures`: checks the `fixtures/` directory layout,
/// verifies every third-party PDF has a `SOURCE.md`, and that every expected
/// JSON file exists and parses (`design.md:528-532`).
fn verify_fixtures(
    root: &std::path::Path,
    fixture: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    let fixtures = root.join("fixtures");
    let mut problems: Vec<String> = Vec::new();

    let required_dirs = ["pdfs/generated", "pdfs/third-party", "expected", "golden"];
    for dir in required_dirs {
        let path = fixtures.join(dir);
        if !path.is_dir() {
            problems.push(format!("missing directory: fixtures/{dir}"));
        }
    }

    // Every third-party PDF must have a sibling SOURCE.md (design.md:582).
    let third_party = fixtures.join("pdfs/third-party");
    if third_party.is_dir() {
        for entry in std::fs::read_dir(&third_party)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("pdf") {
                let source = path.with_file_name("SOURCE.md");
                if !source.exists() {
                    problems.push(format!(
                        "third-party PDF without SOURCE.md: {}",
                        path.strip_prefix(root).unwrap_or(&path).display()
                    ));
                }
            }
        }
    }

    // Expected JSON files must exist and parse.
    for name in EXPECTED_JSON {
        let path = fixtures.join("expected").join(format!("{name}.json"));
        match std::fs::read_to_string(&path) {
            Ok(contents) => {
                if let Err(err) = serde_json::from_str::<serde_json::Value>(&contents) {
                    problems.push(format!(
                        "fixtures/expected/{name}.json: invalid JSON: {err}"
                    ));
                }
            }
            Err(_) => {
                problems.push(format!(
                    "missing expected JSON: fixtures/expected/{name}.json"
                ));
            }
        }
    }

    if let Some(name) = fixture {
        println!("verify-fixtures: scoped to '{name}' (structural checks still run)");
    }

    if problems.is_empty() {
        println!("verify-fixtures: OK (structure + SOURCE.md + expected JSON)");
        Ok(())
    } else {
        for problem in &problems {
            eprintln!("verify-fixtures: FAIL {problem}");
        }
        Err(format!(
            "verify-fixtures failed with {} problem(s): {}",
            problems.len(),
            problems.join("; ")
        )
        .into())
    }
}

/// `cargo xtask clean`: removes `outputs/*` (keeping `.gitkeep`) and the
/// rendered-page cache directory (`design.md` clean strategy).
fn clean(root: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let outputs = root.join("outputs");
    if outputs.is_dir() {
        for entry in std::fs::read_dir(&outputs)? {
            let entry = entry?;
            let path = entry.path();
            if path.file_name().and_then(|n| n.to_str()) == Some(".gitkeep") {
                continue;
            }
            let meta = entry.metadata()?;
            if meta.is_dir() {
                std::fs::remove_dir_all(&path)?;
            } else {
                std::fs::remove_file(&path)?;
            }
        }
    }
    println!("clean: removed outputs/* (kept .gitkeep)");

    let cache = root.join("target/render-cache");
    if cache.is_dir() {
        std::fs::remove_dir_all(&cache)?;
        println!("clean: removed target/render-cache");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn write_valid_fixture_tree(root: &Path) {
        for dir in [
            "fixtures/pdfs/generated",
            "fixtures/pdfs/third-party",
            "fixtures/expected",
            "fixtures/golden",
        ] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        for name in EXPECTED_JSON {
            fs::write(
                root.join(format!("fixtures/expected/{name}.json")),
                "{\"sample\": {}}",
            )
            .unwrap();
        }
        // A third-party PDF with its SOURCE.md.
        fs::write(root.join("fixtures/pdfs/third-party/sample.pdf"), b"%PDF-").unwrap();
        fs::write(
            root.join("fixtures/pdfs/third-party/SOURCE.md"),
            "origin: example\n",
        )
        .unwrap();
    }

    #[test]
    fn verify_fixtures_passes_on_valid_tree() {
        let dir = tempfile::tempdir().unwrap();
        write_valid_fixture_tree(dir.path());
        assert!(verify_fixtures(dir.path(), None).is_ok());
    }

    #[test]
    fn verify_fixtures_fails_when_source_md_missing() {
        let dir = tempfile::tempdir().unwrap();
        write_valid_fixture_tree(dir.path());
        fs::remove_file(dir.path().join("fixtures/pdfs/third-party/SOURCE.md")).unwrap();
        let err = verify_fixtures(dir.path(), None).unwrap_err();
        assert!(err.to_string().contains("SOURCE.md"));
    }

    #[test]
    fn verify_fixtures_fails_when_expected_json_missing() {
        let dir = tempfile::tempdir().unwrap();
        write_valid_fixture_tree(dir.path());
        fs::remove_file(dir.path().join("fixtures/expected/outline.json")).unwrap();
        let err = verify_fixtures(dir.path(), None).unwrap_err();
        assert!(err.to_string().contains("outline.json"));
    }

    #[test]
    fn verify_fixtures_fails_on_malformed_json() {
        let dir = tempfile::tempdir().unwrap();
        write_valid_fixture_tree(dir.path());
        fs::write(dir.path().join("fixtures/expected/links.json"), "{bad").unwrap();
        let err = verify_fixtures(dir.path(), None).unwrap_err();
        assert!(err.to_string().contains("invalid JSON"));
    }
}
