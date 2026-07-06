# PDF Reader Design Alignment Plan

> **For Claude:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Align the current P0/P1 implementation with `docs/design.md` by implementing the missing CLI commands, core models, and store operations that are already specified in the design, and update `design.md` to reflect the new status.

**Architecture:** Keep all new logic in the existing crate boundaries (`pdfreader-core` for models, `pdfreader-pdf` for PDF operations, `pdfreader-store` for persistence, `pdfreader-cli` for commands, `xtask` for build/fixture tasks). Each module is implemented with tests and committed independently.

**Tech Stack:** Rust 1.94.0, `pdfium-render` 0.9.2, `serde`, `chrono`, `clap`, React/TypeScript/Vite (UI skeleton left untouched in this plan).

---

## Task 1: Implement `pdfreader text` CLI and PDF text extraction

**Files:**
- Modify: `crates/pdfreader-pdf/src/document.rs`
- Modify: `crates/pdfreader-pdf/src/text.rs`
- Modify: `crates/pdfreader-cli/src/cli.rs`
- Modify: `crates/pdfreader-cli/tests/cli.rs`

**Step 1: Add text extraction API to `pdfreader-pdf`**

Add to `crates/pdfreader-pdf/src/document.rs`:

```rust
pub fn text_for_page(&self, page: PageNumber) -> Result<String, PdfError> {
    self.with_pdfium(|doc| {
        let page_index = Self::page_index(doc, page)?;
        let pdf_page = doc.pages().get(page_index as i32).map_err(|err| PdfError::RenderFailed {
            page: page.get(),
            reason: err.to_string(),
        })?;
        pdf_page.text().map_err(|err| PdfError::RenderFailed {
            page: page.get(),
            reason: err.to_string(),
        }).map(|t| t.to_string())
    })
}
```

Add a `TextRun` extraction API to `crates/pdfreader-pdf/src/text.rs` later if needed; for the CLI `text` command, the raw page text string is sufficient.

**Step 2: Implement `pdfreader text` CLI**

In `crates/pdfreader-cli/src/cli.rs`, in `run`:

```rust
Some(Commands::Text { file, page }) => text(file, page),
```

Add function:

```rust
fn text(file: PathBuf, page: Option<usize>) -> Result<()> {
    let page = PageNumber::new(page.unwrap_or(1));
    let doc = Document::open(&file).map_err(|err| anyhow::anyhow!("{err}"))?;
    let extracted = doc.text_for_page(page).map_err(|err| anyhow::anyhow!("{err}"))?;
    println!("{}", extracted.trim());
    Ok(())
}
```

**Step 3: Add CLI tests**

In `crates/pdfreader-cli/tests/cli.rs`:

```rust
#[test]
fn text_extracts_page_content() {
    if std::env::var("PDFIUM_DYNAMIC_LIB_PATH").is_err() {
        eprintln!("skipping: PDFIUM_DYNAMIC_LIB_PATH not set");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let pdf_path = dir.path().join("sample.pdf");
    pdfreader_testkit::single_page_text(&pdf_path, "Hello PDF").unwrap();

    let mut cmd = Command::cargo_bin("pdfreader").unwrap();
    cmd.env("PDFIUM_DYNAMIC_LIB_PATH", std::env::var("PDFIUM_DYNAMIC_LIB_PATH").unwrap())
        .args(["text", pdf_path.to_str().unwrap(), "--page", "1"]);
    let output = cmd.assert().success();
    let stdout = String::from_utf8(output.get_output().stdout.clone()).unwrap();
    assert!(stdout.contains("Hello PDF"), "stdout={}", stdout);
}
```

**Step 4: Run tests**

```bash
PDFIUM_DYNAMIC_LIB_PATH=$(cargo xtask fetch-pdfium | tail -n1 | cut -d= -f2) cargo test -p pdfreader-cli
```

Expected: PASS.

**Step 5: Commit**

```bash
git add crates/pdfreader-pdf/src/document.rs crates/pdfreader-pdf/src/text.rs crates/pdfreader-cli/src/cli.rs crates/pdfreader-cli/tests/cli.rs
git commit -m "feat(cli): implement pdfreader text command with PDFium text extraction

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 2: Implement `pdfreader inspect --outline` and `--links`

**Files:**
- Modify: `crates/pdfreader-pdf/src/document.rs`
- Create: `crates/pdfreader-pdf/src/outline.rs`
- Modify: `crates/pdfreader-pdf/src/lib.rs`
- Modify: `crates/pdfreader-cli/src/cli.rs`
- Modify: `crates/pdfreader-cli/tests/cli.rs`

**Step 1: Add outline model and extraction**

Create `crates/pdfreader-pdf/src/outline.rs`:

```rust
use pdfreader_core::types::PageNumber;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OutlineItem {
    pub title: String,
    pub page: Option<PageNumber>,
    pub children: Vec<OutlineItem>,
}
```

Expose from `crates/pdfreader-pdf/src/lib.rs`.

Add `outline(&self) -> Result<Vec<OutlineItem>, PdfError>` to `Document`. Use `doc.outlines()` from `pdfium-render` if available; if the API differs, map recursively.

**Step 2: Add link model and extraction**

Add to `crates/pdfreader-pdf/src/text.rs` or create `crates/pdfreader-pdf/src/links.rs`:

```rust
use pdfreader_core::types::PageNumber;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageLink {
    pub rect: [f64; 4],
    pub destination: LinkDestination,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LinkDestination {
    Page { page: PageNumber, x: f64, y: f64 },
    Uri { uri: String },
}
```

Add `links_for_page(&self, page: PageNumber) -> Result<Vec<PageLink>, PdfError>` to `Document`.

**Step 3: Implement CLI `inspect`**

In `crates/pdfreader-cli/src/cli.rs`:

```rust
Some(Commands::Inspect { file, outline, links, page }) => inspect(file, outline, links, page),
```

```rust
fn inspect(file: PathBuf, outline: bool, links: bool, page: Option<usize>) -> Result<()> {
    let doc = Document::open(&file).map_err(|err| anyhow::anyhow!("{err}"))?;
    if outline {
        let items = doc.outline().map_err(|err| anyhow::anyhow!("{err}"))?;
        println!("{}", serde_json::to_string_pretty(&items)?);
    }
    if links {
        let page = PageNumber::new(page.unwrap_or(1));
        let page_links = doc.links_for_page(page).map_err(|err| anyhow::anyhow!("{err}"))?;
        println!("{}", serde_json::to_string_pretty(&page_links)?);
    }
    Ok(())
}
```

Add `serde_json` to `pdfreader-cli` dev-dependencies if needed for tests.

**Step 4: Add tests**

- `inspect_outline_outputs_json` generates a PDF with outline (if `pdf-writer` supports it; otherwise test with a fixture or skip when no PDFium).
- `inspect_links_outputs_json` for a page with an internal link.

**Step 5: Run tests and commit**

```bash
PDFIUM_DYNAMIC_LIB_PATH=$(cargo xtask fetch-pdfium | tail -n1 | cut -d= -f2) cargo test -p pdfreader-cli
```

```bash
git add crates/pdfreader-pdf/src/document.rs crates/pdfreader-pdf/src/outline.rs crates/pdfreader-pdf/src/links.rs crates/pdfreader-pdf/src/lib.rs crates/pdfreader-cli/src/cli.rs crates/pdfreader-cli/tests/cli.rs
git commit -m "feat(cli): implement inspect --outline and inspect --links

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 3: Implement settings persistence and `pdfreader settings get/set`

**Files:**
- Modify: `crates/pdfreader-store/src/lib.rs`
- Modify: `crates/pdfreader-store/src/paths.rs`
- Create: `crates/pdfreader-store/src/settings.rs`
- Modify: `crates/pdfreader-cli/src/cli.rs`
- Modify: `crates/pdfreader-cli/Cargo.toml`
- Modify: `crates/pdfreader-cli/tests/cli.rs`

**Step 1: Add store settings read/write**

Create `crates/pdfreader-store/src/settings.rs`:

```rust
use crate::paths::StorePaths;
use crate::schema::{DocumentSettingsV1, ReadingSettings};
use pdfreader_core::types::{Color, DocumentId, FontScale, PageNumber, Theme, ZoomLevel};
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

pub struct SettingsStore {
    paths: StorePaths,
}

impl SettingsStore {
    pub fn new(root: PathBuf) -> Self {
        Self {
            paths: StorePaths::new(root),
        }
    }

    pub fn default_with_pdfreader_home() -> Self {
        Self::new(StorePaths::default_root())
    }

    pub fn ensure_dirs(&self) -> Result<(), StoreError> {
        self.paths.ensure_dirs()?;
        Ok(())
    }

    pub fn read(&self, id: &DocumentId) -> Result<Option<DocumentSettingsV1>, StoreError> {
        let path = self.paths.document_path(id);
        if !path.exists() {
            return Ok(None);
        }
        let bytes = std::fs::read(&path)?;
        let settings: DocumentSettingsV1 = serde_json::from_slice(&bytes)?;
        Ok(Some(settings))
    }

    pub fn write(&self, settings: &DocumentSettingsV1) -> Result<(), StoreError> {
        self.ensure_dirs()?;
        let path = self.paths.document_path(&settings.document_id);
        let tmp = path.with_extension("tmp");
        let bytes = serde_json::to_vec_pretty(settings)?;
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }
}
```

Expose from `crates/pdfreader-store/src/lib.rs`.

**Step 2: Implement CLI settings get/set**

In `crates/pdfreader-cli/src/cli.rs`:

```rust
Some(Commands::Settings { action }) => settings(action),
```

```rust
fn settings(action: SettingsAction) -> Result<()> {
    use pdfreader_store::settings::SettingsStore;
    use pdfreader_store::schema::DocumentSettingsV1;
    let store = SettingsStore::default_with_pdfreader_home();
    match action {
        SettingsAction::Get { file } => {
            let doc = Document::open(&file)?;
            // Use a transient document id based on canonical path for CLI settings demo.
            let id = DocumentId::new(file.canonicalize()?.to_string_lossy().to_string());
            match store.read(&id)? {
                Some(s) => println!("{}", serde_json::to_string_pretty(&s)?),
                None => println!("{{}}"),
            }
        }
        SettingsAction::Set { file, zoom, theme, background, font, ui_font_scale } => {
            let doc = Document::open(&file)?;
            let id = DocumentId::new(file.canonicalize()?.to_string_lossy().to_string());
            let mut settings = store.read(&id)?.unwrap_or_else(|| DocumentSettingsV1 {
                schema_version: 1,
                document_id: id.clone(),
                path_hint: Some(file.clone()),
                reading: ReadingSettings {
                    page: PageNumber::new(1),
                    zoom: ZoomLevel::new(1.0),
                    theme: Theme::System,
                    background: Color::new("#ffffff".to_string()),
                    font_family: None,
                    ui_font_scale: FontScale::new(1.0),
                },
                updated_at: chrono::Utc::now(),
            });
            if let Some(z) = zoom { settings.reading.zoom = ZoomLevel::new(z); }
            if let Some(t) = theme { settings.reading.theme = parse_theme(&t)?; }
            if let Some(b) = background { settings.reading.background = Color::new(b); }
            if let Some(f) = font { settings.reading.font_family = Some(f); }
            if let Some(s) = ui_font_scale { settings.reading.ui_font_scale = FontScale::new(s); }
            settings.updated_at = chrono::Utc::now();
            store.write(&settings)?;
            println!("settings saved");
        }
    }
    Ok(())
}

fn parse_theme(s: &str) -> Result<Theme> {
    match s.to_lowercase().as_str() {
        "light" => Ok(Theme::Light),
        "dark" => Ok(Theme::Dark),
        "system" => Ok(Theme::System),
        _ => bail!("theme must be light, dark, or system"),
    }
}
```

Add `pdfreader-store` and `chrono` to `pdfreader-cli/Cargo.toml`.

**Step 3: Add tests**

In `crates/pdfreader-cli/tests/cli.rs`:

```rust
#[test]
fn settings_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let pdf_path = dir.path().join("sample.pdf");
    pdfreader_testkit::single_page_text(&pdf_path, "Hello PDF").unwrap();
    let home = dir.path().join(".pdfreader");
    std::env::set_var("PDFREADER_HOME", &home);

    let mut set = Command::cargo_bin("pdfreader").unwrap();
    set.args([
        "settings", "set", pdf_path.to_str().unwrap(),
        "--zoom", "1.5",
        "--theme", "dark",
        "--background", "#111111",
        "--font", "Inter",
        "--ui-font-scale", "1.1",
    ]);
    set.assert().success();

    let mut get = Command::cargo_bin("pdfreader").unwrap();
    get.args(["settings", "get", pdf_path.to_str().unwrap()]);
    let output = get.assert().success();
    let stdout = String::from_utf8(output.get_output().stdout.clone()).unwrap();
    assert!(stdout.contains("1.5"));
    assert!(stdout.contains("dark"));
    assert!(stdout.contains("#111111"));
    assert!(stdout.contains("Inter"));
    assert!(stdout.contains("1.1"));
}
```

**Step 4: Run tests and commit**

```bash
cargo test -p pdfreader-store -p pdfreader-cli
```

```bash
git add crates/pdfreader-store/src/lib.rs crates/pdfreader-store/src/settings.rs crates/pdfreader-store/src/paths.rs crates/pdfreader-cli/src/cli.rs crates/pdfreader-cli/Cargo.toml crates/pdfreader-cli/tests/cli.rs
git commit -m "feat(store,cli): implement per-PDF settings persistence and settings get/set

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 4: Implement `NavigationStack` and `DocumentSession` in core

**Files:**
- Modify: `crates/pdfreader-core/src/types.rs`
- Modify: `crates/pdfreader-core/src/lib.rs`
- Modify: `crates/pdfreader-core/src/error.rs`

**Step 1: Add NavigationStack**

In `crates/pdfreader-core/src/types.rs`:

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavigationStack {
    back: Vec<Location>,
    current: Location,
}

impl NavigationStack {
    pub fn new(current: Location) -> Self {
        Self { back: Vec::new(), current }
    }

    pub fn current(&self) -> Location {
        self.current
    }

    pub fn push(&mut self, location: Location) {
        self.back.push(self.current);
        self.current = location;
    }

    pub fn back(&mut self) -> Option<Location> {
        self.back.pop().map(|prev| {
            self.current = prev;
            prev
        })
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }
}
```

**Step 2: Add DocumentSession**

In `crates/pdfreader-core/src/types.rs`:

```rust
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentSession {
    pub document_id: DocumentId,
    pub path: PathBuf,
    pub current_page: PageNumber,
    pub zoom: ZoomLevel,
    pub theme: Theme,
    pub background: Color,
    pub font_family: Option<String>,
    pub ui_font_scale: FontScale,
    pub navigation: NavigationStack,
}
```

**Step 3: Add tests**

```rust
#[test]
fn navigation_stack_push_and_back() {
    let mut stack = NavigationStack::new(Location::new(PageNumber::new(1), 0.0, 0.0));
    stack.push(Location::new(PageNumber::new(5), 0.0, 0.0));
    assert_eq!(stack.current().page.get(), 5);
    assert!(stack.can_go_back());
    stack.back();
    assert_eq!(stack.current().page.get(), 1);
    assert!(!stack.can_go_back());
}
```

**Step 4: Run tests and commit**

```bash
cargo test -p pdfreader-core
```

```bash
git add crates/pdfreader-core/src/types.rs crates/pdfreader-core/src/lib.rs crates/pdfreader-core/src/error.rs
git commit -m "feat(core): add NavigationStack and DocumentSession models

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 5: Implement `xtask verify-fixtures` and `xtask fetch-fixtures` scaffolding

**Files:**
- Create: `fixtures/pdfs/generated/.gitkeep`
- Create: `fixtures/pdfs/third-party/.gitkeep`
- Create: `fixtures/expected/.gitkeep`
- Create: `fixtures/golden/.gitkeep`
- Modify: `xtask/src/main.rs`
- Create: `xtask/src/fixtures.rs`

**Step 1: Add fixture manifest model**

Create `xtask/src/fixtures.rs`:

```rust
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FixtureManifest {
    pub third_party: HashMap<String, ThirdPartyFixture>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThirdPartyFixture {
    pub url: String,
    pub sha256: String,
    pub source: String,
    pub license: String,
}

impl FixtureManifest {
    pub fn read(workspace_root: &Path) -> Result<Self, String> {
        let path = workspace_root.join("fixtures").join("manifest.json");
        let text = fs::read_to_string(&path)
            .map_err(|err| format!("failed to read {}: {}", path.display(), err))?;
        serde_json::from_str(&text)
            .map_err(|err| format!("failed to parse {}: {}", path.display(), err))
    }
}

pub fn verify(workspace_root: &Path, _fixture: Option<&str>) -> Result<(), String> {
    let generated = workspace_root.join("fixtures").join("pdfs").join("generated");
    let third_party = workspace_root.join("fixtures").join("pdfs").join("third-party");
    let expected = workspace_root.join("fixtures").join("expected");
    let golden = workspace_root.join("fixtures").join("golden");

    for dir in [&generated, &third_party, &expected, &golden] {
        if !dir.exists() {
            return Err(format!("fixture directory missing: {}", dir.display()));
        }
    }

    let manifest = FixtureManifest::read(workspace_root)?;
    for (name, entry) in &manifest.third_party {
        let path = third_party.join(name);
        if !path.exists() {
            return Err(format!("third-party fixture missing: {}", path.display()));
        }
        let bytes = fs::read(&path).map_err(|e| e.to_string())?;
        let actual = sha256(&bytes);
        if entry.sha256 != actual {
            return Err(format!(
                "sha256 mismatch for {}: expected {}, got {}",
                name, entry.sha256, actual
            ));
        }
    }

    Ok(())
}

pub fn fetch(workspace_root: &Path) -> Result<(), String> {
    let manifest = FixtureManifest::read(workspace_root)?;
    let third_party = workspace_root.join("fixtures").join("pdfs").join("third-party");
    fs::create_dir_all(&third_party).map_err(|e| e.to_string())?;

    for (name, entry) in &manifest.third_party {
        let path = third_party.join(name);
        if path.exists() {
            let bytes = fs::read(&path).map_err(|e| e.to_string())?;
            if sha256(&bytes) == entry.sha256 {
                eprintln!("fixture {} already present", name);
                continue;
            }
        }
        eprintln!("fetching {} from {}", name, entry.url);
        let bytes = crate::fetch_pdfium::download(&entry.url).map_err(|e| e.to_string())?;
        let actual = sha256(&bytes);
        if actual != entry.sha256 {
            return Err(format!(
                "sha256 mismatch for {}: expected {}, got {}",
                name, entry.sha256, actual
            ));
        }
        fs::write(&path, bytes).map_err(|e| e.to_string())?;
        let source_path = path.with_extension("SOURCE.md");
        fs::write(
            &source_path,
            format!(
                "# Source\n\n- URL: {}\n- License: {}\n- Source page: {}\n",
                entry.url, entry.license, entry.source
            ),
        )
        .map_err(|e| e.to_string())?;
    }

    Ok(())
}

fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finalize().iter().map(|b| format!("{:02x}", b)).collect()
}
```

**Step 2: Wire into xtask main**

In `xtask/src/main.rs`:

```rust
mod fixtures;
```

```rust
Commands::VerifyFixtures { fixture } => {
    fixtures::verify(&workspace_root, fixture.as_deref()).map_err(|e| e.into())
}
Commands::FetchFixtures => fixtures::fetch(&workspace_root).map_err(|e| e.into()),
```

**Step 3: Create fixture directories and manifest**

```bash
mkdir -p fixtures/pdfs/generated fixtures/pdfs/third-party fixtures/expected fixtures/golden
touch fixtures/pdfs/generated/.gitkeep fixtures/pdfs/third-party/.gitkeep fixtures/expected/.gitkeep fixtures/golden/.gitkeep
```

Create `fixtures/manifest.json`:

```json
{
  "third_party": {}
}
```

**Step 4: Run tests**

```bash
cargo xtask verify-fixtures
```

Expected: PASS (directories exist, empty manifest).

**Step 5: Commit**

```bash
git add fixtures/ xtask/src/fixtures.rs xtask/src/main.rs
git commit -m "feat(xtask): add verify-fixtures and fetch-fixtures scaffolding

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 6: Update `docs/design.md` to reflect implementation status

**Files:**
- Modify: `docs/design.md`

**Step 1: Update stage status table**

- P1 desktop: mark complete for `pdfreader text`, `inspect`, and `settings` CLI; keep Android spike deferred.
- P2: mark partially complete (outline/links extraction and CLI done; UI navigation and zoom pending).
- P3: mark partially complete (settings persistence done; text selection/clipboard/theme UI pending).

**Step 2: Update immediate next steps**

Replace the current "立即下一步" with the remaining work:

1. Implement text selection hit-test and `copy` CLI.
2. Implement Tauri IPC commands (`open_document`, `render_page`, etc.).
3. Build the reader UI (toolbar, sidebar, page view).
4. Android spike after NDK/JRE ready.

**Step 3: Commit**

```bash
git add docs/design.md
git commit -m "docs(design): update P1-P3 status after alignment work

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 7: Full verification

**Step 1: Run format, clippy, Rust tests, JS lint, JS tests**

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run lint
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test
```

**Expected:** All PASS.

**Step 2: Report results**

List commits and test status.
