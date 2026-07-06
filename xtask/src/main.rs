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
            println!("verify-fixtures: fixture={fixture:?} - to be implemented in P1+");
            Ok(())
        }
        Commands::FetchFixtures => {
            println!("fetch-fixtures - to be implemented in P1+");
            Ok(())
        }
        Commands::BenchOpen { fixture, runs } => {
            println!("bench-open: fixture={fixture}, runs={runs} - to be implemented in P1+");
            Ok(())
        }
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
