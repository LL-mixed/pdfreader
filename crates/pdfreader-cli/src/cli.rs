use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use pdfreader_core::selection::{SelectionMachine, SelectionRange, TextPosition};
use pdfreader_core::types::{Color, DocumentId, FontScale, PageNumber, Theme, ZoomLevel};
use pdfreader_pdf::Document;
use pdfreader_store::schema::{DocumentSettingsV1, ReadingSettings};
use pdfreader_store::{self as store, StorePaths};
use std::path::{Path, PathBuf};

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
    /// Manage the global vocabulary book.
    Vocab {
        #[command(subcommand)]
        action: VocabAction,
    },
    Render {
        file: PathBuf,
        #[arg(long)]
        page: Option<usize>,
        #[arg(long)]
        scale: Option<f64>,
        #[arg(long)]
        background: Option<String>,
        #[arg(long)]
        foreground: Option<String>,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// List recently opened documents from the global config.
    Recent {},
    /// List curated UI font families available on this platform.
    Fonts {},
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
        #[arg(long = "pdf-font")]
        pdf_font: Option<String>,
        #[arg(long = "ui-font-scale")]
        ui_font_scale: Option<f64>,
    },
}

#[derive(Subcommand)]
pub enum VocabAction {
    /// Add or update a term, using macOS system translation when omitted.
    Add {
        text: String,
        #[arg(long)]
        translation: Option<String>,
        #[arg(long, default_value = "en")]
        source_language: String,
        #[arg(long, default_value = "zh-Hans")]
        target_language: String,
    },
    /// Look up a term using the same normalization as the reader UI.
    Lookup { text: String },
    /// List every entry in normalized-term order.
    List,
    /// Remove a term from the global vocabulary book.
    Remove { text: String },
}

pub fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Some(Commands::Open {
            file,
            page,
            fullscreen,
        }) => open(file, page, fullscreen),
        Some(Commands::Inspect {
            file,
            outline,
            links,
            page,
        }) => inspect(file, outline, links, page),
        Some(Commands::Text { file, page }) => text(file, page),
        Some(Commands::Copy { file, page, range }) => copy(file, page, range),
        Some(Commands::Settings { action }) => match action {
            SettingsAction::Get { file } => settings_get(file),
            SettingsAction::Set {
                file,
                zoom,
                theme,
                background,
                font,
                pdf_font,
                ui_font_scale,
            } => settings_set(file, zoom, theme, background, font, pdf_font, ui_font_scale),
        },
        Some(Commands::Vocab { action }) => vocabulary(action),
        Some(Commands::Render {
            file,
            page,
            scale,
            background,
            foreground,
            out,
        }) => render(file, page, scale, background, foreground, out),
        Some(Commands::Recent {}) => list_recent(),
        Some(Commands::Fonts {}) => list_fonts(),
        None => bail!("no subcommand provided"),
    }
}

fn vocabulary(action: VocabAction) -> Result<()> {
    let paths = StorePaths::new(StorePaths::default_root());
    match action {
        VocabAction::Add {
            text,
            translation,
            source_language,
            target_language,
        } => {
            let (translation, source_language, target_language) = match translation {
                Some(value) => (value, source_language, target_language),
                None => {
                    let translated = pdfreader_platform::SystemTranslator::new()
                        .translate(&text, &target_language)
                        .map_err(|err| anyhow::anyhow!(err))?;
                    (
                        translated.translation,
                        translated.source_language,
                        translated.target_language,
                    )
                }
            };
            let entry = store::upsert_vocabulary(
                &paths,
                &text,
                &translation,
                &source_language,
                &target_language,
            )?;
            println!("{}", serde_json::to_string_pretty(&entry)?);
        }
        VocabAction::Lookup { text } => {
            let entry = store::lookup_vocabulary(&paths, &text)?;
            println!("{}", serde_json::to_string_pretty(&entry)?);
        }
        VocabAction::List => {
            let entries = store::list_vocabulary(&paths)?;
            println!("{}", serde_json::to_string_pretty(&entries)?);
        }
        VocabAction::Remove { text } => {
            let removed = store::remove_vocabulary(&paths, &text)?;
            println!("{}", serde_json::to_string_pretty(&removed)?);
        }
    }
    Ok(())
}

fn list_recent() -> Result<()> {
    let paths = StorePaths::new(StorePaths::default_root());
    let config = pdfreader_store::load_config(&paths).unwrap_or_default();
    println!("{}", serde_json::to_string_pretty(&config.recent)?);
    Ok(())
}

fn list_fonts() -> Result<()> {
    let fonts: Vec<String> = pdfreader_platform::curated_fonts()
        .iter()
        .map(|s| s.to_string())
        .collect();
    println!("{}", serde_json::to_string_pretty(&fonts)?);
    Ok(())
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

fn inspect(file: PathBuf, outline: bool, links: bool, page: Option<usize>) -> Result<()> {
    let doc = Document::open(&file).map_err(|err| anyhow::anyhow!("{err}"))?;
    if links {
        let page = PageNumber::new(page.unwrap_or(1));
        let links = doc
            .links(page)
            .map_err(|err| anyhow::anyhow!("{err}"))
            .with_context(|| {
                format!(
                    "extract links from page {} of '{}'",
                    page.get(),
                    file.display()
                )
            })?;
        println!("{}", serde_json::to_string_pretty(&links)?);
        return Ok(());
    }
    // Default to outline when neither flag is given.
    let _ = outline;
    let outline_tree = doc
        .outline()
        .map_err(|err| anyhow::anyhow!("{err}"))
        .with_context(|| format!("extract outline from '{}'", file.display()))?;
    println!("{}", serde_json::to_string_pretty(&outline_tree)?);
    Ok(())
}

fn copy(file: PathBuf, page: Option<usize>, range: Option<String>) -> Result<()> {
    let page = PageNumber::new(page.unwrap_or(1));
    let doc = Document::open(&file).map_err(|err| anyhow::anyhow!("{err}"))?;
    let full = doc
        .text_for_page(page)
        .map_err(|err| anyhow::anyhow!("{err}"))
        .with_context(|| {
            format!(
                "extract text from page {} of '{}'",
                page.get(),
                file.display()
            )
        })?;

    let char_count = full.chars().count();
    let (start, end) = parse_range(&range, char_count)?;
    // Route through the shared SelectionMachine::extract_text so the CLI's
    // copy path and the GUI's selection path produce identical text for the
    // same range (`design.md:313-319,597`).
    let sel_range = SelectionRange {
        anchor: TextPosition {
            page,
            char_index: start,
        },
        focus: TextPosition {
            page,
            char_index: end,
        },
    };
    let text = SelectionMachine::extract_text(&sel_range, &[full.as_str()]);
    let trimmed = text.trim();
    println!("{trimmed}");

    // Best-effort OS clipboard write; stdout above is the test/automation
    // surface so headless environments stay deterministic.
    if let Ok(cb) = pdfreader_platform::OsClipboard::new() {
        let _ = pdfreader_platform::Clipboard::set_text(&cb, trimmed);
    }
    Ok(())
}

fn parse_range(range: &Option<String>, total: usize) -> Result<(usize, usize)> {
    let clamp_end = |v: usize| v.min(total);
    match range {
        None => Ok((0, total)),
        Some(spec) => {
            let (s, e) = spec
                .split_once(':')
                .ok_or_else(|| anyhow::anyhow!("range must be START:END"))?;
            let start: usize = s.parse().context("range START must be an integer")?;
            let end: usize = e.parse().context("range END must be an integer")?;
            if end < start {
                bail!("range END must be >= START");
            }
            Ok((start, clamp_end(end)))
        }
    }
}

fn open(file: PathBuf, page: Option<usize>, fullscreen: bool) -> Result<()> {
    let current_page = PageNumber::new(page.unwrap_or(1));
    let doc = Document::open(&file).map_err(|err| anyhow::anyhow!("{err}"))?;
    let page_count = doc
        .page_count()
        .map_err(|err| anyhow::anyhow!("{err}"))
        .context("count pages")?;
    let geometry = doc
        .page_geometry(current_page)
        .map_err(|err| anyhow::anyhow!("{err}"))
        .with_context(|| format!("read geometry of page {}", current_page.get()))?;
    let document_id = transient_id_for_file(&file)?;

    // Surface the open intent so testharness and the future desktop launcher
    // can verify `--fullscreen` propagates rather than being silently
    // discarded (`design.md:230,374-380,444`).
    let snapshot = serde_json::json!({
        "document_id": document_id.to_string(),
        "path": file,
        "page_count": page_count,
        "current_page": current_page.get(),
        "geometry": geometry,
        "open_intent": {
            "fullscreen": fullscreen,
            "page": current_page.get(),
        }
    });
    println!("{}", serde_json::to_string_pretty(&snapshot)?);
    Ok(())
}

fn settings_get(file: PathBuf) -> Result<()> {
    let paths = StorePaths::new(StorePaths::default_root());
    let id = transient_id_for_file(&file)?;
    let settings = store::load(&paths, &id).ok().or_else(|| {
        let stable = store::stable_id_from_file(&file).ok()?;
        store::load(&paths, &stable).ok()
    });
    match settings {
        Some(settings) => {
            println!("{}", serde_json::to_string_pretty(&settings)?);
            Ok(())
        }
        None => {
            println!("no settings for {}", file.display());
            Ok(())
        }
    }
}

fn settings_set(
    file: PathBuf,
    zoom: Option<f64>,
    theme: Option<String>,
    background: Option<String>,
    font: Option<String>,
    pdf_font: Option<String>,
    ui_font_scale: Option<f64>,
) -> Result<()> {
    if zoom.is_none()
        && theme.is_none()
        && background.is_none()
        && font.is_none()
        && pdf_font.is_none()
        && ui_font_scale.is_none()
    {
        bail!("settings set needs at least one of --zoom/--theme/--background/--font/--pdf-font/--ui-font-scale");
    }
    let paths = StorePaths::new(StorePaths::default_root());
    paths.ensure_dirs().ok();
    let id = transient_id_for_file(&file)?;
    let mut settings = load_or_default(&paths, &id, &file);

    if let Some(z) = zoom {
        settings.reading.zoom = ZoomLevel::new(z);
    }
    if let Some(t) = theme {
        settings.reading.theme = parse_theme(&t)?;
    }
    if let Some(bg) = background {
        if !Color::is_valid(&bg) {
            bail!("invalid background color '{bg}' (expected #RRGGBB)");
        }
        settings.reading.background = Color::new(bg);
    }
    if let Some(f) = font {
        settings.reading.font_family = Some(f);
    }
    if let Some(f) = pdf_font {
        settings.reading.pdf_font_family = Some(f);
    }
    if let Some(scale) = ui_font_scale {
        settings.reading.ui_font_scale = FontScale::new(scale);
    }
    settings.updated_at = chrono::Utc::now();

    store::save(&paths, &settings).map_err(|err| anyhow::anyhow!("{err}"))?;
    println!("{}", serde_json::to_string_pretty(&settings)?);
    Ok(())
}

fn load_or_default(paths: &StorePaths, id: &DocumentId, file: &Path) -> DocumentSettingsV1 {
    if let Ok(settings) = store::load(paths, id) {
        return settings;
    }
    DocumentSettingsV1 {
        schema_version: DocumentSettingsV1::SCHEMA_VERSION,
        document_id: id.clone(),
        path_hint: Some(file.to_path_buf()),
        reading: ReadingSettings {
            page: PageNumber::new(1),
            zoom: ZoomLevel::new(1.0),
            theme: Theme::System,
            background: Color::new("#FFFFFF".to_string()),
            font_family: None,
            pdf_font_family: None,
            foreground: None,
            ui_font_scale: FontScale::new(1.0),
        },
        updated_at: chrono::Utc::now(),
    }
}

fn parse_theme(value: &str) -> Result<Theme> {
    match value.to_ascii_lowercase().as_str() {
        "light" => Ok(Theme::Light),
        "dark" => Ok(Theme::Dark),
        "system" => Ok(Theme::System),
        other => bail!("invalid theme '{other}' (expected light|dark|system)"),
    }
}

fn transient_id_for_file(file: &Path) -> Result<DocumentId> {
    store::transient_id_for_path(file)
        .map_err(|err| anyhow::anyhow!("identify '{}': {err}", file.display()))
}

fn render(
    file: PathBuf,
    page: Option<usize>,
    scale: Option<f64>,
    background: Option<String>,
    foreground: Option<String>,
    out: Option<PathBuf>,
) -> Result<()> {
    let page = PageNumber::new(page.unwrap_or(1));
    let scale = scale.unwrap_or(1.0);
    if !(0.0..=10.0).contains(&scale) {
        bail!("scale must be between 0.0 and 10.0");
    }
    let bg = match background.as_deref() {
        Some(hex) => {
            if !pdfreader_core::types::Color::is_valid(hex) {
                bail!("invalid background color '{hex}' (expected #RRGGBB)");
            }
            Some(pdfreader_core::types::Color::new(hex.to_string()))
        }
        None => None,
    };
    let fg = match foreground.as_deref() {
        Some(hex) => {
            if !pdfreader_core::types::Color::is_valid(hex) {
                bail!("invalid foreground color '{hex}' (expected #RRGGBB)");
            }
            Some(pdfreader_core::types::Color::new(hex.to_string()))
        }
        None => None,
    };
    let doc = Document::open(&file).map_err(|err| anyhow::anyhow!("{err}"))?;
    let rendered = doc
        .render_page(page, scale, bg.as_ref(), fg.as_ref())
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
