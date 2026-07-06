//! xtask: download, build, package, clean, verify tasks for pdfreader.

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "xtask")]
#[command(about = "PDF reader build and verification tasks")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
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
    let cli = Cli::parse();
    match cli.command {
        Commands::Build { target, out } => {
            println!("build: target={target:?}, out={out} - to be implemented in P1+");
        }
        Commands::VerifyFixtures { fixture } => {
            println!("verify-fixtures: fixture={fixture:?} - to be implemented in P1+");
        }
        Commands::FetchFixtures => {
            println!("fetch-fixtures - to be implemented in P1+");
        }
        Commands::BenchOpen { fixture, runs } => {
            println!("bench-open: fixture={fixture}, runs={runs} - to be implemented in P1+");
        }
    }
}
