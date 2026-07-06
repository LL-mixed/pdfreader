use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use pdfreader_core::types::PageNumber;
use pdfreader_pdf::Document;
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
        Some(Commands::Text { file, page }) => text(file, page),
        Some(Commands::Copy { .. }) => bail!("not implemented in P0"),
        Some(Commands::Settings { .. }) => bail!("not implemented in P0"),
        Some(Commands::Render {
            file,
            page,
            scale,
            out,
        }) => render(file, page, scale, out),
        None => bail!("no subcommand provided"),
    }
}

fn text(file: PathBuf, page: Option<usize>) -> Result<()> {
    let page = PageNumber::new(page.unwrap_or(1));
    let doc = Document::open(&file).map_err(|err| anyhow::anyhow!("{err}"))?;
    let extracted = doc
        .text_for_page(page)
        .map_err(|err| anyhow::anyhow!("{err}"))
        .with_context(|| {
            format!(
                "extract text from page {} of '{}'",
                page.get(),
                file.display()
            )
        })?;
    println!("{}", extracted.trim());
    Ok(())
}

fn render(
    file: PathBuf,
    page: Option<usize>,
    scale: Option<f64>,
    out: Option<PathBuf>,
) -> Result<()> {
    let page = PageNumber::new(page.unwrap_or(1));
    let scale = scale.unwrap_or(1.0);
    if !(0.0..=10.0).contains(&scale) {
        bail!("scale must be between 0.0 and 10.0");
    }
    let doc = Document::open(&file).map_err(|err| anyhow::anyhow!("{err}"))?;
    let rendered = doc
        .render_page(page, scale)
        .map_err(|err| anyhow::anyhow!("{err}"))
        .with_context(|| format!("render page {} of '{}'", page.get(), file.display()))?;
    match out {
        Some(path) => {
            std::fs::write(&path, &rendered.bytes)
                .with_context(|| format!("write '{}'", path.display()))?;
            println!(
                "rendered page {} ({}x{}) -> {}",
                rendered.page.get(),
                rendered.width,
                rendered.height,
                path.display()
            );
        }
        None => {
            use std::io::Write;
            let stdout = std::io::stdout();
            let mut handle = stdout.lock();
            handle
                .write_all(&rendered.bytes)
                .context("write to stdout")?;
        }
    }
    Ok(())
}
