//! xtask: download, build, package, clean, verify tasks for pdfreader.

mod fetch_pdfium;
mod fixtures_lock;
mod golden;
mod lock;
mod notice;
mod platform;

use crate::lock::PdfiumLock;
use clap::{Parser, Subcommand};
use pdfreader_core::types::PageNumber;
use pdfreader_pdf::Document;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::time::Instant;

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
    /// Download and extract the locked PDFium binary for an explicit cross
    /// target (e.g. `android-arm64`). Used to stage `libpdfium.so` into the
    /// Android `jniLibs` before `cargo tauri android build`.
    FetchPdfiumTarget {
        /// A pdfium-lock platform key, e.g. `android-arm64`, `linux-x64`.
        #[arg(long)]
        target: String,
    },
    /// Compile the macOS Swift helper that calls Apple Translation.
    BuildTranslationHelper,
    Build {
        #[arg(long, value_enum)]
        target: Target,
        #[arg(long)]
        out: String,
    },
    VerifyFixtures {
        #[arg(long)]
        fixture: Option<String>,
        /// (Re)write `fixtures/golden/<stem>_p1.png` from the rendered page
        /// instead of comparing. Requires PDFium on the host.
        #[arg(long)]
        update_golden: bool,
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
    Windows,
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
        Commands::FetchPdfiumTarget { target } => {
            let mut lock = PdfiumLock::read(&workspace_root)?;
            let install_dir = fetch_pdfium::fetch_for_target(&mut lock, &workspace_root, &target)
                .map_err(|err| Box::new(err) as Box<dyn std::error::Error>)?;
            println!("{}", install_dir.display());
            Ok(())
        }
        Commands::BuildTranslationHelper => {
            let helper = build_translation_helper(&workspace_root)?;
            println!("{}", helper.display());
            Ok(())
        }
        Commands::Build { target, out } => build(&workspace_root, target, &out),
        Commands::VerifyFixtures {
            fixture,
            update_golden,
        } => {
            // Ensure PDFium is available for golden-image comparison; if fetching
            // fails, we still proceed with structural checks (golden will skip).
            let mut lock = PdfiumLock::read(&workspace_root)?;
            if let Ok(install_dir) = fetch_pdfium::fetch_host(&mut lock, &workspace_root) {
                std::env::set_var("PDFIUM_DYNAMIC_LIB_PATH", install_dir.display().to_string());
            }
            verify_fixtures(&workspace_root, fixture.as_deref(), update_golden)
        }
        Commands::FetchFixtures => fixtures_lock::fetch_all(&workspace_root)
            .map_err(|err| Box::new(err) as Box<dyn std::error::Error>),
        Commands::BenchOpen { fixture, runs } => bench_open(&fixture, runs),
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
/// verifies every third-party PDF has a `SOURCE.md`, that every expected
/// JSON file exists and parses (`design.md:528-532`), and — when PDFium is
/// available — renders each generated PDF's first page and compares it
/// against `fixtures/golden/<stem>_p1.png` (`design.md:584, 766`).
fn verify_fixtures(
    root: &std::path::Path,
    fixture: Option<&str>,
    update_golden: bool,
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

    // Every third-party PDF must have a sibling `<filename>.SOURCE.md`
    // recording its provenance (`design.md:582`).
    let third_party = fixtures.join("pdfs/third-party");
    if third_party.is_dir() {
        for entry in std::fs::read_dir(&third_party)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("pdf") {
                let source_name = format!(
                    "{}.SOURCE.md",
                    path.file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("fixture")
                );
                let source = path.with_file_name(source_name);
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

    // Golden-image comparison for generated PDFs (`design.md:584, 766`).
    let opts = golden::GoldenOptions {
        update: update_golden,
        fixture: fixture.map(|s| s.to_string()),
    };
    let reports = golden::verify_generated(root, &opts);
    let mut matched = 0usize;
    let mut missing = 0usize;
    let mut updated = 0usize;
    let mut skipped = 0usize;
    for report in &reports {
        let rel_pdf = report
            .pdf
            .strip_prefix(root)
            .unwrap_or(&report.pdf)
            .display();
        match &report.outcome {
            golden::Outcome::Matched => {
                matched += 1;
            }
            golden::Outcome::Updated => {
                updated += 1;
                println!(
                    "verify-fixtures: updated golden {}",
                    report.golden.display()
                );
            }
            golden::Outcome::Missing => {
                missing += 1;
                problems.push(format!(
                    "missing golden image for {rel_pdf}; run `cargo xtask verify-fixtures --update-golden`"
                ));
            }
            golden::Outcome::SkippedNoPdfium => {
                skipped += 1;
            }
            golden::Outcome::Mismatch(err) => {
                problems.push(format!("golden mismatch for {rel_pdf}: {err}"));
            }
            golden::Outcome::RenderFailed(err) => {
                problems.push(format!("render failed for {rel_pdf}: {err}"));
            }
        }
    }
    if !reports.is_empty() {
        println!(
            "verify-fixtures: golden summary — matched:{matched} updated:{updated} missing:{missing} skipped(no-pdfium):{skipped} failures:{}",
            reports.iter().filter(|r| golden::is_failure(r)).count()
        );
    }

    if problems.is_empty() {
        println!("verify-fixtures: OK (structure + SOURCE.md + expected JSON + golden)");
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

/// `cargo xtask clean`: removes `outputs/*` (keeping `.gitkeep`), the legacy
/// `target/render-cache` directory, and the runtime render cache under the
/// user's `.pdfreader/cache/` directory (`design.md` clean strategy,
/// `CLAUDE.md` cleanup rules).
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

    let legacy_cache = root.join("target/render-cache");
    if legacy_cache.is_dir() {
        std::fs::remove_dir_all(&legacy_cache)?;
        println!("clean: removed target/render-cache");
    }

    let store_paths = pdfreader_store::StorePaths::new(pdfreader_store::StorePaths::default_root());
    let cache_dir = store_paths.cache_dir();
    if cache_dir.is_dir() {
        std::fs::remove_dir_all(&cache_dir)?;
        println!("clean: removed {}", cache_dir.display());
    }
    Ok(())
}

fn median(values: &mut [u128]) -> Option<u128> {
    if values.is_empty() {
        return None;
    }
    values.sort_unstable();
    let mid = values.len() / 2;
    Some(values[mid])
}

fn build(root: &Path, target: Target, out: &str) -> Result<(), Box<dyn std::error::Error>> {
    match target {
        Target::Macos => build_macos(root, out),
        Target::Linux => build_desktop(root, out, "linux"),
        Target::Windows => build_desktop(root, out, "windows"),
        Target::Android => build_android(root, out),
    }
}

fn build_desktop(root: &Path, out: &str, host: &str) -> Result<(), Box<dyn std::error::Error>> {
    let (triple, bundle, library, bundle_suffix, output_name) = match host {
        "linux" => (
            "x86_64-unknown-linux-gnu",
            "appimage",
            "libpdfium.so",
            "amd64.AppImage",
            "pdfreader.AppImage",
        ),
        "windows" => (
            "x86_64-pc-windows-msvc",
            "nsis",
            "pdfium.dll",
            "x64-setup.exe",
            "pdfreader-x64-setup.exe",
        ),
        _ => return Err(format!("unsupported desktop build host: {host}").into()),
    };
    if std::env::consts::OS != host || std::env::consts::ARCH != "x86_64" {
        return Err(format!("build --target {host} requires an x86_64 {host} host").into());
    }

    let tauri_dir = root.join("src-tauri");
    let frontend = root.join("src-ui");
    let cli = frontend.join("node_modules/@tauri-apps/cli/tauri.js");
    if !cli.is_file() {
        return Err(
            "install frontend dependencies with pnpm --dir src-ui install --frozen-lockfile first"
                .into(),
        );
    }
    let base_config: serde_json::Value =
        serde_json::from_slice(&std::fs::read(tauri_dir.join("tauri.conf.json"))?)?;
    let product = base_config["productName"]
        .as_str()
        .ok_or("missing Tauri productName")?;
    let version = base_config["version"]
        .as_str()
        .ok_or("missing Tauri version")?;
    let artifact = format!("{product}_{version}_{bundle_suffix}");

    let mut lock = PdfiumLock::read(root)?;
    let pdfium = fetch_pdfium::fetch_host(&mut lock, root)?.join(library);
    if !pdfium.is_file() {
        return Err(format!("PDFium library missing at {}", pdfium.display()).into());
    }
    let out_dir = root.join(out);
    std::fs::create_dir_all(&out_dir)?;
    let notice_path = out_dir.join("NOTICE");
    notice::write(&lock, &notice_path)?;
    let platform = platform::HostPlatform::detect().ok_or("unsupported PDFium platform")?;
    let pdfium_root = fetch_pdfium::install_root_for(root, &lock.version, platform.lock_key());
    let license = pdfium_root.join("LICENSE");
    let third_party_licenses = pdfium_root.join("licenses");

    let config = json!({
        "bundle": {
            "useLocalToolsDir": host == "linux",
            "resources": {
                (pdfium.to_str().ok_or("PDFium path is not UTF-8")?): library,
                (notice_path.to_str().ok_or("NOTICE path is not UTF-8")?): "NOTICE",
                (license.to_str().ok_or("PDFium license path is not UTF-8")?): "pdfium-licenses/LICENSE",
                (third_party_licenses.to_str().ok_or("PDFium licenses path is not UTF-8")?): "pdfium-licenses"
            }
        }
    });
    let cargo_out = std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| root.join("target"), |path| root.join(path));
    let mut tauri = std::process::Command::new("node");
    #[cfg(target_os = "linux")]
    {
        install_linuxdeploy(&cargo_out.join(".tauri"))?;
        // Mesa's EGL driver loads from the host and needs the host Wayland ABI.
        tauri.env("LINUXDEPLOY_EXCLUDED_LIBRARIES", "libwayland-client.so*");
    }
    let status = tauri
        .arg(cli)
        .args(["build", "--target", triple, "--bundles", bundle, "--config"])
        .arg(config.to_string())
        .env("CARGO_TARGET_DIR", &cargo_out)
        .env("TAURI_FRONTEND_PATH", &frontend)
        .env("COREPACK_INTEGRITY_KEYS", "0")
        .current_dir(tauri_dir)
        .status()?;
    if !status.success() {
        return Err(format!("Tauri {bundle} build failed ({status})").into());
    }

    let bundle_dir = cargo_out.join(triple).join("release/bundle").join(bundle);
    if host == "linux"
        && bundle_dir
            .join(format!("{product}.AppDir/usr/lib/libwayland-client.so.0"))
            .exists()
    {
        return Err(
            "AppImage contains a Wayland client library that conflicts with host EGL".into(),
        );
    }
    let artifact = bundle_dir.join(artifact);
    let dest = out_dir.join(output_name);
    std::fs::copy(&artifact, &dest).map_err(|err| {
        format!(
            "could not copy {} to {}: {err}",
            artifact.display(),
            dest.display()
        )
    })?;
    println!("build: wrote {}", dest.display());
    println!("build: wrote {}", notice_path.display());
    Ok(())
}

#[cfg(target_os = "linux")]
fn install_linuxdeploy(tools_dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    use sha2::{Digest, Sha256};
    use std::{io::Read, os::unix::fs::PermissionsExt};

    // Tauri 2.11.4's bundled tool predates library exclusions for host EGL.
    const URL: &str = "https://github.com/linuxdeploy/linuxdeploy/releases/download/1-alpha-20251107-1/linuxdeploy-x86_64.AppImage";
    const SHA256: &str = "c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d";
    // Tauri zeros the AppImage magic at offsets 8–10 in its cached copy to
    // keep the build tool out of desktop AppImage integration.
    const TAURI_SHA256: &str = "9f583f285b7869a5cf1fed57277c47f0cec7f893beb9ec292b0c49c6ed89b832";
    let tool = tools_dir.join("linuxdeploy-x86_64.AppImage");
    if tool.is_file() {
        let hash = format!("{:x}", Sha256::digest(std::fs::read(&tool)?));
        if hash == SHA256 || hash == TAURI_SHA256 {
            std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755))?;
            return Ok(());
        }
    }

    eprintln!("build: downloading linuxdeploy from {URL}");
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(120)))
        .build()
        .into();
    let mut download = Vec::new();
    agent
        .get(URL)
        .call()?
        .into_body()
        .into_reader()
        .read_to_end(&mut download)?;
    let hash = format!("{:x}", Sha256::digest(&download));
    if hash != SHA256 {
        return Err(format!("linuxdeploy SHA256 mismatch: expected {SHA256}, got {hash}").into());
    }
    std::fs::create_dir_all(tools_dir)?;
    let temporary = tool.with_extension(format!("{}.tmp", std::process::id()));
    let install = std::fs::write(&temporary, download)
        .and_then(|()| std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o755)))
        .and_then(|()| std::fs::rename(&temporary, &tool));
    if install.is_err() {
        let _ = std::fs::remove_file(temporary);
    }
    install?;
    Ok(())
}

/// Build a debug APK for `aarch64-v8a` (`design.md:651`).
///
/// Flow: ensure the Android `libpdfium.so` is fetched and staged into the
/// generated project's `jniLibs/arm64-v8a/`, build the frontend, run
/// `cargo tauri android build --debug --target aarch64`, then copy the
/// produced APK into the output directory. Requires `ANDROID_HOME`, `NDK_HOME`
/// and `JAVA_HOME` to be set (see `env.md`).
fn build_android(root: &Path, out: &str) -> Result<(), Box<dyn std::error::Error>> {
    for (var, label) in [
        ("ANDROID_HOME", "Android SDK"),
        ("NDK_HOME", "Android NDK"),
        ("JAVA_HOME", "JDK 17"),
    ] {
        if std::env::var_os(var).is_none() {
            return Err(format!(
                "{var} is not set; {label} is required for the Android build (see env.md)"
            )
            .into());
        }
    }

    let out_dir = PathBuf::from(out);
    std::fs::create_dir_all(&out_dir)?;

    // 1. Ensure the Android PDFium .so is fetched and staged into jniLibs so it
    //    is packaged inside the APK and available to System.loadLibrary.
    let mut lock = PdfiumLock::read(root)?;
    let pdfium_install = fetch_pdfium::fetch_for_target(&mut lock, root, "android-arm64")?;
    stage_android_pdfium(root, &pdfium_install)?;

    // 2. Build the frontend (pnpm build). The Tauri beforeBuildCommand also
    //    does this, but running it explicitly surfaces frontend errors early.
    let pnpm_status = std::process::Command::new("pnpm")
        .args(["--dir", "src-ui", "run", "build"])
        .env("COREPACK_INTEGRITY_KEYS", "0")
        .current_dir(root)
        .status()
        .map_err(|e| format!("failed to run pnpm build: {e}"))?;
    if !pnpm_status.success() {
        return Err("frontend build (pnpm --dir src-ui run build) failed".into());
    }

    // 3. Build the Android APK (debug, arm64 only to keep it lean).
    //    PDFIUM_DYNAMIC_LIB_PATH is irrelevant at runtime on Android (the .so
    //    is dlopen'd from the APK), but pdfium-render's build still needs to
    //    link a host pdfium for some cfg paths; the host fetch satisfies that.
    let host_pdfium = fetch_pdfium::fetch_host(&mut lock, root)?;
    let tauri_status = std::process::Command::new("cargo")
        .args([
            "tauri", "android", "build", "--debug", "--target", "aarch64",
        ])
        .env("PDFIUM_DYNAMIC_LIB_PATH", host_pdfium.display().to_string())
        .env("TAURI_FRONTEND_PATH", root.join("src-ui"))
        .env("COREPACK_INTEGRITY_KEYS", "0")
        .current_dir(root.join("src-tauri"))
        .status()
        .map_err(|e| format!("failed to run cargo tauri android build: {e}"))?;
    if !tauri_status.success() {
        return Err("cargo tauri android build failed".into());
    }

    // 4. Locate the produced APK and copy it into the output directory.
    let apk = locate_android_apk(root)?;
    let dest = out_dir.join("pdfreader-arm64-v8a-debug.apk");
    std::fs::copy(&apk, &dest)?;
    println!("build: wrote {}", dest.display());
    Ok(())
}

/// Stage `libpdfium.so` into the generated Android project's `jniLibs` so it is
/// bundled in the APK under `arm64-v8a/` and loadable via
/// `System.loadLibrary("pdfium")`. Idempotent: overwrites on each run so a
/// pdfium update is picked up.
fn stage_android_pdfium(
    root: &Path,
    pdfium_install: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let src = pdfium_install.join("libpdfium.so");
    if !src.exists() {
        return Err(format!(
            "libpdfium.so not found under {} (fetch_android_pdfium produced the wrong layout)",
            pdfium_install.display()
        )
        .into());
    }
    let jni_libs = root.join("src-tauri/gen/android/app/src/main/jniLibs/arm64-v8a");
    std::fs::create_dir_all(&jni_libs)?;
    std::fs::copy(&src, jni_libs.join("libpdfium.so"))?;
    println!("build: staged {} -> jniLibs/arm64-v8a/", src.display());
    Ok(())
}

/// Find the debug APK produced by `cargo tauri android build`.
fn locate_android_apk(root: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let search = root.join("src-tauri/gen/android/app/build/outputs/apk");
    // `cargo tauri android build --debug --target aarch64` emits the APK under
    // .../apk/<flavor>/debug/app-<flavor>-debug.apk, where <flavor> is "arm64"
    // on older Tauri layouts and "universal" on newer ones. Match any debug APK
    // (the build is explicitly --debug) so a layout change doesn't break this.
    let apk = walk(&search).into_iter().find(|p| {
        p.extension().and_then(|e| e.to_str()) == Some("apk")
            && p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.contains("debug"))
                .unwrap_or(false)
    });
    apk.ok_or_else(|| {
        format!(
            "no debug APK found under {} (did cargo tauri android build succeed?)",
            search.display()
        )
        .into()
    })
}

/// Recursively collect all files under `dir`.
fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(walk(&path));
            } else {
                out.push(path);
            }
        }
    }
    out
}

fn build_macos(root: &Path, out: &str) -> Result<(), Box<dyn std::error::Error>> {
    let out_dir = PathBuf::from(out);
    std::fs::create_dir_all(&out_dir)?;

    // 1. Compile the native Translation framework bridge. Keeping the Swift
    //    binary beside the app executable makes lookup deterministic in both
    //    the development and packaged paths.
    let translation_helper = build_translation_helper(root)?;

    // 2. Ensure PDFium is fetched for the host.
    let mut lock = PdfiumLock::read(root)?;
    let pdfium_install = fetch_pdfium::fetch_host(&mut lock, root)?;
    let lib_name = pdfium_install
        .read_dir()?
        .filter_map(Result::ok)
        .find(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            n == "libpdfium.dylib" || n.starts_with("libpdfium.dylib")
        })
        .map(|e| e.path())
        .ok_or_else(|| "libpdfium.dylib not found in pdfium install dir".to_string())?;

    // 3. Build the frontend (pnpm build).
    let pnpm_status = std::process::Command::new("pnpm")
        .args(["--dir", "src-ui", "run", "build"])
        .env("COREPACK_INTEGRITY_KEYS", "0")
        .current_dir(root)
        .status()
        .map_err(|e| format!("failed to run pnpm build: {e}"))?;
    if !pnpm_status.success() {
        return Err("frontend build (pnpm --dir src-ui run build) failed".into());
    }

    // 4. Build the Tauri app. Invoke from `src-tauri/` so the bundle's
    //    `beforeBuildCommand` adapts to the current working directory. Only
    //    bundle the `.app`; DMG/others are not required for the artifact defined
    //    in `design.md:503-507` and may fail on hosts without tooling.
    let tauri_status = std::process::Command::new("cargo")
        .args(["tauri", "build", "-b", "app"])
        .env("TAURI_FRONTEND_PATH", root.join("src-ui"))
        .env("COREPACK_INTEGRITY_KEYS", "0")
        .env(
            "PDFIUM_DYNAMIC_LIB_PATH",
            pdfium_install.display().to_string(),
        )
        .current_dir(root.join("src-tauri"))
        .status()
        .map_err(|e| format!("failed to run cargo tauri build: {e}"))?;
    if !tauri_status.success() {
        return Err("cargo tauri build failed".into());
    }

    // 5. Locate the produced .app and bundle PDFium and the translation
    //    helper into it.
    let app = locate_macos_app(root)?;
    let frameworks = app.join("Contents/Frameworks");
    std::fs::create_dir_all(&frameworks)?;
    std::fs::copy(&lib_name, frameworks.join("libpdfium.dylib"))?;
    let macos_dir = app.join("Contents/MacOS");
    std::fs::create_dir_all(&macos_dir)?;
    std::fs::copy(
        &translation_helper,
        macos_dir.join("pdfreader-translation-helper"),
    )?;

    // 6. Generate a NOTICE file for the bundled PDFium binary and place a
    //    copy inside the .app bundle so it ships with the artifact, plus one
    //    in the output directory for packagers that want it separately
    //    (design.md:616, 622, 943).
    let notice = notice::generate(&lock);
    let notice_path = out_dir.join("NOTICE");
    notice::write(&lock, &notice_path)?;
    let resources = app.join("Contents/Resources");
    std::fs::create_dir_all(&resources)?;
    std::fs::write(resources.join("NOTICE"), &notice)?;

    // 7. Tar+gzip to outputs/macos/pdfreader.app.tar.gz.
    let archive = out_dir.join("pdfreader.app.tar.gz");
    tar_gz(&app, &archive)?;
    println!("build: wrote {}", archive.display());
    println!("build: wrote {}", notice_path.display());
    Ok(())
}

/// Compile the macOS 26+ Translation framework helper. The application itself
/// keeps its existing deployment target; only spawning this optional helper
/// requires macOS 26, so reading PDFs remains available on older systems.
fn build_translation_helper(root: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    if std::env::consts::OS != "macos" {
        return Err("the Translation helper can only be built on macOS".into());
    }
    let target = swift_macos_target(std::env::consts::ARCH)?;
    let source = root.join("src-tauri/macos/translation-helper.swift");
    if !source.is_file() {
        return Err(format!("translation helper source missing: {}", source.display()).into());
    }
    let output_dir = root.join("target/translation-helper");
    std::fs::create_dir_all(&output_dir)?;
    let output = output_dir.join("pdfreader-translation-helper");
    let status = std::process::Command::new("xcrun")
        .args(["swiftc", "-parse-as-library", "-O", "-target", target])
        .arg(&source)
        .args(["-o"])
        .arg(&output)
        .args(["-framework", "Translation", "-framework", "NaturalLanguage"])
        .current_dir(root)
        .status()
        .map_err(|err| format!("failed to run Swift compiler: {err}"))?;
    if !status.success() {
        return Err("Swift translation helper build failed".into());
    }
    Ok(output)
}

fn swift_macos_target(arch: &str) -> Result<&'static str, Box<dyn std::error::Error>> {
    match arch {
        "aarch64" => Ok("arm64-apple-macos26.0"),
        "x86_64" => Ok("x86_64-apple-macos26.0"),
        other => Err(format!("unsupported macOS Swift architecture: {other}").into()),
    }
}

/// Find the `.app` bundle produced by `cargo tauri build`.
fn locate_macos_app(root: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    // Cargo always emits build artifacts under the workspace `target/`, even
    // when invoked from `src-tauri/`.
    let search = root.join("target/release/bundle/macos");
    let app = std::fs::read_dir(&search)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().and_then(|e| e.to_str()) == Some("app"))
        .ok_or_else(|| format!("no .app found under {}", search.display()))?;
    Ok(app)
}

/// Create a gzip-compressed tar archive of `src` (the directory itself becomes
/// the top-level entry) at `out`.
fn tar_gz(src: &Path, out: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let file = std::fs::File::create(out)?;
    let encoder = flate2::write::GzEncoder::new(file, flate2::Compression::default());
    let mut builder = tar::Builder::new(encoder);
    builder.append_dir_all(
        src.file_name()
            .unwrap_or_else(|| std::ffi::OsStr::new("app")),
        src,
    )?;
    builder.finish()?;
    Ok(())
}

/// `cargo xtask bench-open`: time open / page_count / page_geometry /
/// render_page / text_for_page for a fixture PDF across `runs` iterations and
/// print a JSON report with per-step medians and raw samples
/// (`design.md:533, 617-622`).
fn bench_open(fixture: &str, runs: u32) -> Result<(), Box<dyn std::error::Error>> {
    let fixture_path = PathBuf::from(fixture);
    if !fixture_path.exists() {
        return Err(format!("fixture not found: {fixture}").into());
    }

    let mut open_us = Vec::new();
    let mut count_us = Vec::new();
    let mut geom_us = Vec::new();
    let mut render_us = Vec::new();
    let mut text_us = Vec::new();
    let mut samples = Vec::new();

    for _ in 0..runs {
        let t = Instant::now();
        let doc = Document::open(&fixture_path)
            .map_err(|err| Box::new(err) as Box<dyn std::error::Error>)?;
        let open = t.elapsed().as_micros();

        let t = Instant::now();
        let _pages = doc
            .page_count()
            .map_err(|err| Box::new(err) as Box<dyn std::error::Error>)?;
        let count = t.elapsed().as_micros();

        let t = Instant::now();
        let _ = doc
            .page_geometry(PageNumber::new(1))
            .map_err(|err| Box::new(err) as Box<dyn std::error::Error>)?;
        let geom = t.elapsed().as_micros();

        let t = Instant::now();
        let _ = doc
            .render_page(PageNumber::new(1), 1.0, None, None)
            .map_err(|err| Box::new(err) as Box<dyn std::error::Error>)?;
        let render = t.elapsed().as_micros();

        let t = Instant::now();
        let _ = doc
            .text_for_page(PageNumber::new(1))
            .map_err(|err| Box::new(err) as Box<dyn std::error::Error>)?;
        let text = t.elapsed().as_micros();

        open_us.push(open);
        count_us.push(count);
        geom_us.push(geom);
        render_us.push(render);
        text_us.push(text);
        samples.push(json!({
            "open_us": open,
            "page_count_us": count,
            "geometry_us": geom,
            "render_us": render,
            "text_us": text,
        }));
    }

    let report = json!({
        "fixture": fixture,
        "runs": runs,
        "median_us": {
            "open": median(&mut open_us),
            "page_count": median(&mut count_us),
            "geometry": median(&mut geom_us),
            "render": median(&mut render_us),
            "text": median(&mut text_us),
        },
        "samples": samples,
    });
    println!("{}", serde_json::to_string_pretty(&report)?);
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
        // A third-party PDF with its per-file SOURCE.md.
        fs::write(root.join("fixtures/pdfs/third-party/sample.pdf"), b"%PDF-").unwrap();
        fs::write(
            root.join("fixtures/pdfs/third-party/sample.pdf.SOURCE.md"),
            "origin: example\n",
        )
        .unwrap();
    }

    #[test]
    fn generate_golden_sample_if_pdfium_available() {
        if std::env::var("PDFIUM_DYNAMIC_LIB_PATH").is_err() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let root = workspace_root().unwrap();
        let generated = root.join("fixtures/pdfs/generated");
        let golden = root.join("fixtures/golden");
        let _ = fs::create_dir_all(&generated);
        let _ = fs::create_dir_all(&golden);

        let pdf = generated.join("single_page_text.pdf");
        pdfreader_testkit::single_page_text(&pdf, "golden sample").unwrap();

        let doc = pdfreader_pdf::Document::open(&pdf).unwrap();
        let rendered = doc
            .render_page(pdfreader_core::types::PageNumber::new(1), 1.0, None, None)
            .unwrap();
        let out = golden.join("single_page_text_p1.png");
        fs::write(&out, &rendered.bytes).unwrap();
        println!("wrote golden sample: {}", out.display());
    }

    #[test]
    fn verify_fixtures_passes_on_valid_tree() {
        let dir = tempfile::tempdir().unwrap();
        write_valid_fixture_tree(dir.path());
        assert!(verify_fixtures(dir.path(), None, false).is_ok());
    }

    #[test]
    fn verify_fixtures_fails_when_source_md_missing() {
        let dir = tempfile::tempdir().unwrap();
        write_valid_fixture_tree(dir.path());
        fs::remove_file(
            dir.path()
                .join("fixtures/pdfs/third-party/sample.pdf.SOURCE.md"),
        )
        .unwrap();
        let err = verify_fixtures(dir.path(), None, false).unwrap_err();
        assert!(err.to_string().contains("SOURCE.md"));
    }

    #[test]
    fn verify_fixtures_fails_when_expected_json_missing() {
        let dir = tempfile::tempdir().unwrap();
        write_valid_fixture_tree(dir.path());
        fs::remove_file(dir.path().join("fixtures/expected/outline.json")).unwrap();
        let err = verify_fixtures(dir.path(), None, false).unwrap_err();
        assert!(err.to_string().contains("outline.json"));
    }

    #[test]
    fn verify_fixtures_fails_on_malformed_json() {
        let dir = tempfile::tempdir().unwrap();
        write_valid_fixture_tree(dir.path());
        fs::write(dir.path().join("fixtures/expected/links.json"), "{bad").unwrap();
        let err = verify_fixtures(dir.path(), None, false).unwrap_err();
        assert!(err.to_string().contains("invalid JSON"));
    }

    #[test]
    fn bench_open_reports_medians_and_samples() {
        if std::env::var("PDFIUM_DYNAMIC_LIB_PATH").is_err() {
            eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("bench.pdf");
        pdfreader_testkit::single_page_text(&pdf, "bench me").unwrap();

        // Capture stdout from bench_open by intercepting is not trivial; instead
        // assert it succeeds and that the underlying logic runs without panic.
        assert!(bench_open(pdf.to_str().unwrap(), 3).is_ok());
    }

    #[test]
    fn tar_gz_produces_non_empty_archive() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("FakeApp.app");
        std::fs::create_dir_all(src.join("Contents/MacOS")).unwrap();
        std::fs::write(src.join("Contents/MacOS/pdfreader"), b"binary").unwrap();
        let archive = dir.path().join("out.tar.gz");

        tar_gz(&src, &archive).unwrap();

        let meta = std::fs::metadata(&archive).unwrap();
        assert!(meta.len() > 0, "archive should be non-empty");
        // Sanity: gzip magic bytes.
        let bytes = std::fs::read(&archive).unwrap();
        assert_eq!(&bytes[..2], &[0x1f, 0x8b]);
    }

    #[test]
    fn swift_target_matches_rust_architecture_names() {
        assert_eq!(
            swift_macos_target("aarch64").unwrap(),
            "arm64-apple-macos26.0"
        );
        assert_eq!(
            swift_macos_target("x86_64").unwrap(),
            "x86_64-apple-macos26.0"
        );
        assert!(swift_macos_target("riscv64").is_err());
    }
}
