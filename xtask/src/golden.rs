//! Golden-image verification for `cargo xtask verify-fixtures`
//! (`design.md:528-532, 584, 766`).
//!
//! For every PDF in `fixtures/pdfs/generated/`, render page 1 at scale 1.0 and
//! compare the result against a sibling PNG in `fixtures/golden/` using the
//! perceptual-hash comparator from `pdfreader-testkit`. Cross-platform render
//! drift is tolerated up to `THRESHOLD` bits of dHash distance.
//!
//! The comparator is only exercised when PDFium is available on the host
//! (`PDFIUM_DYNAMIC_LIB_PATH`). Otherwise we emit a notice and skip — the
//! structural checks in `verify_fixtures` still run, so the command stays
//! useful in CI without PDFium.

use std::path::{Path, PathBuf};

use pdfreader_core::types::PageNumber;
use pdfreader_pdf::Document;
use pdfreader_testkit::golden::{compare_bytes_against_file, GoldenError};

/// Maximum acceptable perceptual-hash distance between a rendered page and its
/// golden image. 961-bit dHash → ~5% of bits; tuned for anti-aliasing and
/// font-hinting drift across macOS/Linux without accepting layout changes.
const THRESHOLD: u32 = 48;

/// Options threaded from the `verify-fixtures` CLI.
#[derive(Debug, Clone, Default)]
pub struct GoldenOptions {
    /// When true, write/overwrite the golden PNG from the rendered page
    /// instead of comparing. Used to (re)generate `fixtures/golden/`.
    pub update: bool,
    /// When set, only the generated PDF whose stem matches is processed.
    pub fixture: Option<String>,
}

/// Outcome of a single golden check, for reporting.
#[derive(Debug)]
pub struct GoldenReport {
    pub pdf: PathBuf,
    pub golden: PathBuf,
    pub outcome: Outcome,
}

#[derive(Debug)]
pub enum Outcome {
    /// Rendered page matched the golden within the threshold.
    Matched,
    /// Golden was (re)written from the rendered page (`--update-golden`).
    Updated,
    /// Golden file was missing and not created (no `--update-golden`).
    Missing,
    /// Comparison failed.
    Mismatch(GoldenError),
    /// PDFium not available — skipped.
    SkippedNoPdfium,
    /// The PDF could not be opened or rendered.
    RenderFailed(String),
}

/// Run golden checks over every `fixtures/pdfs/generated/*.pdf`.
///
/// Returns one [`GoldenReport`] per PDF so the caller can print a summary and
/// decide whether any hard failure should propagate.
pub fn verify_generated(root: &Path, opts: &GoldenOptions) -> Vec<GoldenReport> {
    let generated = root.join("fixtures/pdfs/generated");
    let golden_dir = root.join("fixtures/golden");

    if !generated.is_dir() {
        return Vec::new();
    }

    let pdfium_ready = std::env::var("PDFIUM_DYNAMIC_LIB_PATH").is_ok();

    let mut pdfs: Vec<PathBuf> = std::fs::read_dir(&generated)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("pdf"))
                .collect()
        })
        .unwrap_or_default();
    pdfs.sort();

    if let Some(filter) = &opts.fixture {
        pdfs.retain(|p| p.file_stem().and_then(|s| s.to_str()).map(|s| s == filter) == Some(true));
    }

    pdfs.into_iter()
        .map(|pdf| check_one(&pdf, &golden_dir, opts, pdfium_ready))
        .collect()
}

fn check_one(
    pdf: &Path,
    golden_dir: &Path,
    opts: &GoldenOptions,
    pdfium_ready: bool,
) -> GoldenReport {
    let stem = pdf
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("page")
        .to_string();
    let golden = golden_dir.join(format!("{stem}_p1.png"));

    let outcome = if !pdfium_ready {
        Outcome::SkippedNoPdfium
    } else {
        match render_first_page(pdf) {
            Ok(bytes) => {
                if opts.update {
                    match std::fs::write(&golden, &bytes) {
                        Ok(()) => Outcome::Updated,
                        Err(e) => Outcome::RenderFailed(format!("write golden: {e}")),
                    }
                } else if !golden.exists() {
                    Outcome::Missing
                } else {
                    match compare_bytes_against_file(&bytes, &golden, THRESHOLD) {
                        Ok(()) => Outcome::Matched,
                        Err(e) => Outcome::Mismatch(e),
                    }
                }
            }
            Err(e) => Outcome::RenderFailed(e),
        }
    };

    GoldenReport {
        pdf: pdf.to_path_buf(),
        golden,
        outcome,
    }
}

fn render_first_page(pdf: &Path) -> Result<Vec<u8>, String> {
    let doc = Document::open(pdf).map_err(|e| e.to_string())?;
    let rendered = doc
        .render_page(PageNumber::new(1), 1.0, None, None)
        .map_err(|e| e.to_string())?;
    Ok(rendered.bytes)
}

/// Whether the report represents a hard failure (mismatch or render error).
/// Skips and missing-goldens are soft: missing goldens are reported so the
/// user knows to run `--update-golden`, but do not fail structural verification.
pub fn is_failure(report: &GoldenReport) -> bool {
    matches!(
        report.outcome,
        Outcome::Mismatch(_) | Outcome::RenderFailed(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_golden_is_not_a_hard_failure() {
        let report = GoldenReport {
            pdf: PathBuf::from("a.pdf"),
            golden: PathBuf::from("a_p1.png"),
            outcome: Outcome::Missing,
        };
        assert!(!is_failure(&report));
    }

    #[test]
    fn skipped_is_not_a_failure() {
        let report = GoldenReport {
            pdf: PathBuf::from("a.pdf"),
            golden: PathBuf::from("a_p1.png"),
            outcome: Outcome::SkippedNoPdfium,
        };
        assert!(!is_failure(&report));
    }

    #[test]
    fn mismatch_is_a_failure() {
        let report = GoldenReport {
            pdf: PathBuf::from("a.pdf"),
            golden: PathBuf::from("a_p1.png"),
            outcome: Outcome::Mismatch(GoldenError::SizeMismatch(1, 1, 2, 2)),
        };
        assert!(is_failure(&report));
    }
}
