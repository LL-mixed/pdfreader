# PDF Reader — Full Design Implementation Plan (P2 → P4 desktop)

> **For Claude:** REQUIRED SUB-SKILL: superpowers:writing-plans (source of this plan); execute via superpowers:subagent-driven-development, TDD per module, commit per module.

**Goal:** Implement everything remaining in `docs/design.md` (P2 outline/links/navigation/zoom, P3 text/copy/themes/persistence, P4 desktop multi-tab/fullscreen/Tauri/UI/xtask build), deferring only the Android native build spike which `design.md:651` and `CLAUDE.md` document as environment-blocked (no NDK/JRE on host).

**Architecture:** JavaScript UI + Rust Core + PDFium, per `design.md`. Every user-facing feature ships a CLI surface (`design.md:408`) and tests (`design.md` test strategy). Modules build foundation-up: PDF capabilities → domain models → persistence → platform → CLI → fixtures/golden → xtask → Tauri wiring → React UI.

**Tech Stack:** Rust 1.94 / cargo workspace; `pdfium-render` 0.9.2; React 19 + TS + Vite; Tauri 2.11; clap 4.6. Baseline: 26 tests green with `PDFIUM_DYNAMIC_LIB_PATH=target/pdfium/7763/lib`.

**Commit trailer:** every commit includes `Co-worked-with: GLM5.2 & OpenCode` (per user instruction, distinct from the global "no Co-authored-by" rule).

---

## Module Map

Each module: write failing test → minimal impl → green → `cargo fmt && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace` → commit. PDFium tests run with `PDFIUM_DYNAMIC_LIB_PATH=$(pwd)/target/pdfium/7763/lib`.

### Phase A — PDF content capabilities (`crates/pdfreader-pdf`, `crates/pdfreader-testkit`)

| # | Module | Files | Public API | Tests |
|---|---|---|---|---|
| A1 | testkit generators | `testkit/src/lib.rs` | `outline_pdf(path, &[(title,page)])`, `internal_link_pdf(path, from_page, to_page)`, `rotated_page_pdf(path, degrees)`, `multi_page_text(path, n)` | generated `%PDF-`; reopen w/ pdfium asserts page count / rotation |
| A2 | Outline extraction | `pdf/src/outline.rs`, `pdf/src/document.rs` | `Document::outline() -> Vec<OutlineNode>`; `OutlineNode { title, page, children }` | outline PDF → 2-level tree matches |
| A3 | Link extraction | `pdf/src/links.rs`, `pdf/src/document.rs` | `Document::links(page) -> Vec<LinkAnnotation>`; `{ rect, target: LinkTarget::{GoTo(page,xy), Uri(String)} }` | link PDF → 1 GoTo + 1 URI |
| A4 | Structured text layer | `pdf/src/text.rs`, `pdf/src/document.rs` | `Document::text_runs(page) -> Vec<TextRun>` with per-run bbox (PDF coords) | multi-page text → run count, bbox in page |
| A5 | Rotation geometry | `pdf/src/geometry.rs` | (verify existing `page_geometry` on rotated page) | rotated PDF → rotation field correct |

### Phase B — Domain models (`crates/pdfreader-core`)

| # | Module | Files | Public API | Tests |
|---|---|---|---|---|
| B1 | NavigationStack | `core/src/navigation.rs` | `NavigationStack::{new, push, back, current}`; continuous-scroll no-push rule | push/back sequence; back on empty = NavigationStackEmpty |
| B2 | DocumentSession | `core/src/session.rs` | `DocumentSession { id, path, page, zoom, theme, background, font, ui_font_scale, nav }` + update fns | construct + update zoom |
| B3 | Selection state machine | `core/src/selection.rs` | `SelectionState::{Idle,Anchored,Extending,Committed,Cancelled}` + cross-page normalize | anchor→extend→commit; reverse drag |
| B4 | Viewport↔PDF matrix | `core/src/geometry.rs` | `viewport_to_pdf(point, PageGeometry, zoom) -> PdfPoint` (matrix, no 90/180/270 if-branch) | 0° and 90° mapping |

### Phase C — Persistence (`crates/pdfreader-store`)

| # | Module | Files | Public API | Tests |
|---|---|---|---|---|
| C1 | Settings IO (atomic) | `store/src/settings.rs` | `load(&StorePaths, &DocumentId)`, `save(...)` (temp+rename) | round-trip; write-fail injection |
| C2 | Migrations | `store/src/migrate.rs` | `migrate(raw_json) -> DocumentSettingsV1`; schema_version guard | v0→v1 |
| C3 | Global config | `store/src/config.rs` | `Config { defaults, recent, schema_version }` load/save | round-trip; recent cap |
| C4 | DocumentId strategies | `store/src/identity.rs` | `transient_id(path,size,mtime)`, `stable_id(content_hash)`; migration trigger | deterministic; same content → same stable |

### Phase D — Platform (`crates/pdfreader-platform`)

| # | Module | Files | Public API | Tests |
|---|---|---|---|---|
| D1 | Real clipboard | `platform/src/clipboard.rs` | `OsClipboard` (arboard) desktop / `StubClipboard` test | trait obj; stub stores |
| D2 | Path helpers | `platform/src/paths.rs` | `normalize_path`, `open_path` abstraction | normalize cases |

### Phase E — CLI surface (`crates/pdfreader-cli`)

Adds deps: `pdfreader-store`, `pdfreader-platform`. Each subcommand: golden/expected JSON or temp `PDFREADER_HOME` test.

| # | Module | Command | Tests |
|---|---|---|---|
| E1 | inspect outline | `inspect <f> --outline` | JSON matches expected |
| E2 | inspect links | `inspect <f> --links --page N` | JSON matches expected |
| E3 | copy | `copy <f> --page N --range a:b` | stdout text matches fixture |
| E4 | settings get | `settings get <f>` | reads temp home |
| E5 | settings set | `settings set <f> --zoom/--theme/--background/--font/--ui-font-scale` | round-trip via get |
| E6 | open | `open <f> [--page N]` | prints DocumentSessionSnapshot JSON |

### Phase F — Fixtures & golden (`fixtures/`)

| # | Module | Output |
|---|---|---|
| F1 | expected JSON | `fixtures/expected/{outline,links,text,geometry,settings}.json` |
| F2 | golden render | `fixtures/golden/first-page.png` + size/hash check |

### Phase G — xtask (`xtask/`)

| # | Module | Subcommand |
|---|---|---|
| G1 | verify-fixtures | structure + SHA256 + expected presence |
| G2 | fetch-fixtures | locked URL+SHA256 download |
| G3 | bench-open | open/parse/render/text timing JSON (≥5 runs, median) |
| G4 | build (macOS) | `outputs/macos/pdfreader.app.tar.gz` w/ libpdfium.dylib |
| G5 | clean | outputs + cache reclaim |

### Phase H — Tauri command wiring (`src-tauri/`)

Session registry + the 11 invoke commands from `design.md:142-154` + 6 events from `design.md:158-165`. Logic separated into testable functions; `#[tauri::command]` is a thin wrapper.

### Phase I — React UI (`src-ui/`)

invoke wrapper/types → viewer → outline tree → toolbar → settings panel → selection layer → tabs → fullscreen. Vitest component tests + Playwright key flows (`design.md:590-603`).

### Deferred (env-blocked)

Android native build spike (`design.md:86-98`). Rust-side prep (StorageProvider stub, jniLibs path) included where it doesn't need NDK/JRE; flagged in commits.

---

## Verification gate (every module)

```bash
export PDFIUM_DYNAMIC_LIB_PATH="$(pwd)/target/pdfium/7763/lib"
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run lint   # from Phase I onward
```
