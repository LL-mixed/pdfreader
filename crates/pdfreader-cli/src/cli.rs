use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "pdfreader")]
#[command(version = env!("CARGO_PKG_VERSION"))]
#[command(about = "PDF Reader CLI")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand)]
pub enum Commands {
    Open {
        file: PathBuf,
        #[arg(long)]
        page: Option<usize>,
        #[arg(long)]
        fullscreen: bool,
    },
    Inspect {
        file: PathBuf,
        #[arg(long)]
        outline: bool,
        #[arg(long)]
        links: bool,
        #[arg(long)]
        page: Option<usize>,
    },
    Text {
        file: PathBuf,
        #[arg(long)]
        page: Option<usize>,
    },
    Copy {
        file: PathBuf,
        #[arg(long)]
        page: Option<usize>,
        #[arg(long)]
        range: Option<String>,
    },
    Settings {
        #[command(subcommand)]
        action: SettingsAction,
    },
    Render {
        file: PathBuf,
        #[arg(long)]
        page: Option<usize>,
        #[arg(long)]
        scale: Option<f64>,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
pub enum SettingsAction {
    Get {
        file: PathBuf,
    },
    Set {
        file: PathBuf,
        #[arg(long)]
        zoom: Option<f64>,
        #[arg(long)]
        theme: Option<String>,
        #[arg(long)]
        background: Option<String>,
        #[arg(long)]
        font: Option<String>,
        #[arg(long = "ui-font-scale")]
        ui_font_scale: Option<f64>,
    },
}

pub fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Some(Commands::Open { .. }) => bail!("not implemented in P0"),
        Some(Commands::Inspect { .. }) => bail!("not implemented in P0"),
        Some(Commands::Text { .. }) => bail!("not implemented in P0"),
        Some(Commands::Copy { .. }) => bail!("not implemented in P0"),
        Some(Commands::Settings { .. }) => bail!("not implemented in P0"),
        Some(Commands::Render { .. }) => bail!("not implemented in P0"),
        None => bail!("no subcommand provided"),
    }
}
