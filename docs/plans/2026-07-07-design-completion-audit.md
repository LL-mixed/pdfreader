# Design Completion (Audit-Driven) Implementation Plan

> **For Claude:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Close every code-level gap surfaced by the three-layer audit (Rust backend, React UI, CLI/xtask/fixtures) so the workspace fully satisfies `docs/design.md`. Environment-blocked targets (Android build per `design.md:651` / `env.md` missing NDK+JRE; Linux build needing a Linux host per `design.md:577`) stay deferred with their documented reasons.

**Architecture:** 23 independent modules. Each module is TDD where a unit-testable surface exists, ends with the full verification gate green, and produces one commit carrying the `co-worked-with: GLM5.2 & OpenCode` trailer (user-mandated, overrides default CLAUDE.md rule).

**Tech Stack:** Rust 1.94 workspace (`pdfreader-core/pdfreader-pdf/pdfreader-store/pdfreader-platform/pdfreader-cli/pdfreader-testkit`, `src-tauri`, `xtask`), React 19 + Vite 8 + Vitest + Playwright, PDFium (already at `target/pdfium/7763/lib/libpdfium.dylib`).

**Baseline status (verified before plan):** `PDFIUM_DYNAMIC_LIB_PATH=$(pwd)/target/pdfium/7763/lib cargo test --workspace` → all green. `pnpm --dir src-ui run test` → 29/29 green.

**Scope note (out of scope):**
- Android APK build — `design.md:651` + `env.md`: NDK missing, JRE stub-only. Environment prerequisite, not a code task.
- Linux AppImage build — `design.md:577`: must run on Linux host/CI. `xtask build --target linux` correctly returns `Err` on macOS; logic is intentionally deferred to a Linux runner.
- Continuous-scroll / virtualized page list — `design.md:262` accepts single-page view ("虚拟化页面列表或单页连续滚动，按性能决定默认模式"). Deferred until a perf requirement forces it.
- Prerender / low-res cache replacement — `design.md:642-643` performance targets; kept as lower-priority follow-up, not acceptance-blocking.

**Verification gate (run after every module, mandatory before commit):**
```bash
export PDFIUM_DYNAMIC_LIB_PATH="$(pwd)/target/pdfium/7763/lib"
cargo fmt --all
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run lint
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test
```

**Commit trailer (every commit):**
```
co-worked-with: GLM5.2 & OpenCode
```

---

## Backend modules (B1–B10)

### B6 — Logging infrastructure
**Design ref:** `design.md:391`; audit: `paths.logs_dir()` exists, no writer/rotation.
**Deliverable:** `crates/pdfreader-store/src/logging.rs` — append-only writer, 5 MB rotation cap, max 5 archived files, 14-day retention, atomic per-line write. Public `Logger::new(store_paths)` + `log(line)`. Tests assert rotation at cap and expiry of files older than retention. Wire a `tracing`/manual log call from store write failures.
**Commit:** `feat(store): rotating log writer (5MB×5×14d) for ~/.pdfreader/logs`

### B7 — Wire schema migration into load paths
**Design ref:** `design.md:519`; audit: `migrate::migrate` defined but never called by `settings::load` / `config::load`.
**Deliverable:** `settings::load` and `config::load` parse `serde_json::Value` first, call `migrate::migrate`, then deserialize. Tests: a legacy v0 document settings file (missing `schema_version`) loads through migration instead of failing.
**Commit:** `feat(store): invoke schema migration on settings and config load`

### B8 — Background cache cleanup on close
**Design ref:** `design.md:201`; audit: `close_document` never queues cleanup; `CacheCleanupFailed` is dead code.
**Deliverable:** On `close_document`, after flush, spawn a background task that deletes `cache_dir().join(document_id)` and emits nothing on success (or a diagnostic log on failure). Non-blocking. Test asserts cache dir for the id is gone after close and that close returns immediately.
**Commit:** `feat(session): background cache cleanup on document close`

### B1 — Typed IPC errors + encrypted/corrupt detection
**Design ref:** `design.md:249-254`; audit: `CommandResult<T> = Result<T, String>` flattens everything; `PdfError` has no encrypted variant; `FileOpenFailed.suggestion` never produced.
**Deliverable:** (1) Add `PdfError::Encrypted` + `PdfError::Corrupt` variants; detect via pdfium error mapping in `Document::open`. (2) Add `CommandError` enum in `src-tauri` with `FileOpen{path,reason,suggestion}`, `PdfEncrypted{path}`, `PdfCorrupt{path}`, `RenderFailed{page,reason}`, `SettingsWriteFailed{reason}`, `Internal`. (3) Replace `CommandResult<T> = Result<T, CommandError>` and `.map_err(|e| e.to_string())` → structured mapping. Serialize to a typed JSON object so UI can branch. Tests: opening an encrypted fixture yields `PdfEncrypted`; opening a corrupt fixture yields `PdfCorrupt`.
**Commit:** `feat(core): typed actionable errors with encrypted/corrupt PDF detection`

### B2 — CloseDocumentResult + flush-failure recovery
**Design ref:** `design.md:198-202,521-530`; audit: close discards session on flush failure; no retry; `CloseWarning` dead.
**Deliverable:** (1) `CloseDocumentResult { settings_flushed: bool, warning: Option<CloseWarning> }` typed. (2) On flush failure, retain an in-memory snapshot + spawn background retry that re-attempts and emits `settings:saved` / `settings:save_failed`. (3) `close_document` returns `settings_flushed: false, warning: Some(...)` immediately while retry runs. Test injects a failing store (poisoned atomic rename via temp dir permission) and asserts: close returns warning, retry eventually emits `settings:saved` after store recovers.
**Commit:** `feat(session): close keeps snapshot + background retry on flush failure`

### B3 — Wire SelectionMachine + header/footer filter
**Design ref:** `design.md:297,321-329`; audit: `SelectionMachine` dead; `hit_test_selection` uses ad-hoc loop; no header/footer filter.
**Deliverable:** Refactor `hit_test_selection` to drive `SelectionMachine` (Idle→Anchored→Extending→Committed). Add a fixture-pinned exclusion rule: runs whose bounding box sits in the top/bottom N% of page height OR is empty/whitespace-only are excluded from copy (configurable threshold, default 6%). Test with a testkit fixture that has a header/footer line: assert excluded from copied text.
**Commit:** `feat(selection): wire SelectionMachine and exclude header/footer from copy`

### B4 — SelectionRange → copied text mapping
**Design ref:** `design.md:597,313-319`; audit: no `SelectionRange + pages → String` function; CLI `copy` slices by char index.
**Deliverable:** `SelectionMachine::extract_text(range, page_runs) -> String` in core; CLI `copy` uses it. Cross-page joins with `\n`. Tests: single-page partial, cross-page with newline join, reverse-drag normalizes order.
**Commit:** `feat(selection): SelectionRange→text extraction with cross-page newline join`

### B5 — Stable-id reopen recovery + dedup index
**Design ref:** `design.md:287-292,368-372`; audit: open never consults stable index; no stable-id dedup; migrate empty on existing target.
**Deliverable:** (1) `SessionRegistry` keeps `stable_index: HashMap<StableDocumentId, SessionId>`. (2) `open_document` checks stable index (for ids already computed) before transient fallback. (3) On `identity_changed`, register stable id; if it matches another open tab AND the new tab has had no user interaction, merge + close duplicate; else leave both and merge settings by `updated_at` on close. Test: open same content via two paths; after stable resolution the registry has one stable-id entry.
**Commit:** `feat(session): stable-id reopen recovery and dedup index`

### B9 — Platform fullscreen module + CLI `open --fullscreen`
**Design ref:** `design.md:230,374-380,444`; audit: no fullscreen module in platform crate; `open --fullscreen` parsed and discarded.
**Deliverable:** (1) `crates/pdfreader-platform/src/fullscreen.rs` abstraction (`FullscreenDriver` with macOS/Linux stubs). Desktop shell wires Tauri window fullscreen. (2) CLI `open --fullscreen` for desktop launches the Tauri window in fullscreen state. Since CLI `open` doesn't currently spawn a window, document the path: `open` is non-GUI in CLI today; the flag is honored when wired through the Tauri shell (and tests assert the flag propagates to the open intent rather than being discarded). Test: `open --fullscreen` produces an open intent with `fullscreen: true`.
**Commit:** `feat(platform): fullscreen driver and CLI --fullscreen intent`

### B10 — Outline/link in-page position
**Design ref:** `design.md:341,346`; audit: `OutlineNode`/`LinkTarget::GoTo` only carry page, no x/y.
**Deliverable:** Extend `OutlineNode { .., x: Option<f32>, y: Option<f32> }` and `LinkTarget::GoTo { page, x: Option<f32>, y: Option<f32> }`. Populate from pdfium where available (dest xyz). `navigate_to` accepts the position and pushes a `Location { page, x, y }` onto `NavigationStack`. Tests: outline/link fixtures with xyz dest carry coordinates.
**Commit:** `feat(pdf): outline and GoTo link in-page position`

---

## CLI / xtask / fixtures / tests (X1–X5)

### X1 — xtask NOTICE generation
**Design ref:** `design.md:561,821`; audit: `build_macos` never writes NOTICE.
**Deliverable:** `build_macos` (and the linux/android paths when implemented) writes `outputs/<target>/NOTICE` composed from `pdfium-lock.json` (`license`, `notice_url` fetched-or-embedded text) + first-party notice. Test asserts NOTICE exists in out dir and contains the pdfium license name.
**Commit:** `feat(xtask): emit NOTICE alongside build artifacts`

### X2 — bench-open device info + cold_start
**Design ref:** `design.md:652`; audit: report lacks os/arch/cpu/memory/cold_start/pdfium_version.
**Deliverable:** `bench-open` JSON report gains `os`, `arch`, `cpu_brand`, `memory_mb`, `pdfium_version` (read from `pdfium-lock.json`), and each sample carries `cold_start: bool` (true only for the first run). Tests assert the fields are present.
**Commit:** `feat(xtask): bench-open records device info and cold-start signal`

### X3 — Generated fixtures suite
**Design ref:** `design.md:612`; audit: only `single_page_text.pdf` committed; testkit generators for blank/outline/link/rotated exist but unused.
**Deliverable:** (1) Add testkit generators: `two_column_pdf`, `transparent_pdf`, `corrupt_pdf` (raw invalid bytes), `encrypted_pdf` if pdf-writer supports; otherwise document and add a hand-crafted minimal encrypted sample with SOURCE. (2) Generate the full set into `fixtures/pdfs/generated/` via a one-shot xtask/test that writes them, and commit. (3) Add expected JSON where stable (outline/links/text for the new samples).
**Commit:** `feat(fixtures): full generated suite (blank/outline/link/rotated/2col/transparent/corrupt)`

### X4 — CLI test coverage
**Design ref:** `design.md:603-606`; audit: only 2/5 settings tested; render checks magic bytes only; outline is substring match.
**Deliverable:** (1) `settings_set_then_get_roundtrips` extended to cover `--font`, `--background`, `--ui-font-scale`. (2) `render_writes_valid_png` asserts pixel dimensions + compares against `fixtures/golden/single_page_text_p1.png` with a small perceptual tolerance. (3) `inspect_outline_outputs_json_tree` parses JSON and asserts full structure (sorted-key canonical JSON compared to expected file).
**Commit:** `test(cli): full settings/render/outline coverage with golden comparison`

### X5 — Atomic-write crash recovery test
**Design ref:** `design.md:592`; audit: only missing-dir error path tested.
**Deliverable:** Test that simulates a failed rename (inject a non-empty target whose parent is made read-only mid-write, or use a mock writer that fails after temp write) and asserts the original settings file is byte-identical to the pre-write state.
**Commit:** `test(store): atomic write preserves original on mid-write failure`

---

## UI modules (U1–U9)

### U1 — Global CSS + theme system
**Design ref:** `design.md:266-272,667`; audit: no CSS file exists; `data-theme` set but unconsumed; theme radios unstyled; no background palette.
**Deliverable:** (1) Create `src-ui/src/styles.css` imported from main, defining `:root[data-theme="light"]` / `[data-theme="dark"]` color variables (`--bg`, `--chrome`, `--text`, `--accent`, `--border`). (2) `prefers-color-scheme` media query for `system`. (3) Theme control becomes a styled segmented control. (4) Background: preset swatches (white/cream/gray/dark) + existing `<input type="color">` custom. (5) Apply variables to chrome (toolbar, outline, settings, page area). Vitest: theme switch toggles `data-theme`; swatch click applies background.
**Commit:** `feat(ui): theme system, segmented control and background palette`

### U2 — Apply ui_font_scale via CSS variable
**Design ref:** `design.md:269`; audit: value captured/persisted but never affects any text.
**Deliverable:** Set `--ui-font-scale` on `:root` from `activeTab.uiFontScale`; chrome elements (toolbar, outline, page number, overlays, settings) use `font-size: calc(<base>rem * var(--ui-font-scale))`. Vitest: changing ui_font_scale updates the CSS var.
**Commit:** `feat(ui): ui_font_scale drives chrome font-size via CSS variable`

### U3 — Floating status overlay + copy-success feedback
**Design ref:** `design.md:263,790`; audit: page/zoom/back are top-toolbar (not floating); copy returns silently.
**Deliverable:** (1) New `FloatingStatus.tsx` rendered over the reading area: current page / total, zoom %, back button (conditionally hidden when no history). (2) `copySelection` sets a transient `copySuccess` state → toast "Copied" that fades after 2s. Vitest: overlay renders page+zoom; toast appears after copy and disappears.
**Commit:** `feat(ui): floating status overlay and copy-success feedback`

### U4 — Keyboard navigation
**Design ref:** `design.md:665`; audit: no PageUp/Down/arrow/Alt+Left handlers.
**Deliverable:** Global key handler in `App.tsx` (skipped when typing in input): `PageDown`/`ArrowRight`/`Space` → next page; `PageUp`/`ArrowLeft` → prev; `Alt+Left` → back; `F11` or `Cmd+Ctrl+F` → toggle fullscreen; `Esc` cancels selection (and exits fullscreen). Vitest: each key triggers expected action.
**Commit:** `feat(ui): keyboard navigation for pages, back, fullscreen, cancel`

### U5 — Fullscreen hover/auto-hide controls + enter shortcut
**Design ref:** `design.md:378`; audit: controls always-on in fullscreen; no enter shortcut.
**Deliverable:** In fullscreen, `FullscreenControls` shows on mousemove and auto-hides after 2.5s of inactivity; always shows on focus. Enter-shortcut wired in U4. Vitest: after mousemove controls visible; after timeout hidden.
**Commit:** `feat(ui): fullscreen controls auto-hide with mousemove wake`

### U6 — Wire 5 backend events + save-failure feedback
**Design ref:** `design.md:187-196,790`; audit: only 1/6 events subscribed.
**Deliverable:** Subscribe to `document:rendered` (refresh render), `document:render_failed` (in-page error badge), `document:navigation_changed` (update `canGoBack`), `settings:saved` (clear saving indicator), `settings:save_failed` (show "设置未保存，正在后台重试" toast with retry status). Vitest: each event updates the relevant UI state.
**Commit:** `feat(ui): subscribe to render/navigation/settings events with failure feedback`

### U7 — Tab close warning + window-exit flush + stable-id dedup UI
**Design ref:** `design.md:202,363,368-372,417`; audit: `CloseDocumentResult.warning` discarded; no `beforeunload` flush; no stable-id dedup.
**Deliverable:** (1) `closeTab` reads `warning` → shows toast. (2) `beforeunload` triggers `closeDocument` on all open tabs. (3) `identity_changed` handler checks other tabs for matching stable id and dedups per B5 policy. Vitest: warning renders toast; beforeunload calls close for each tab.
**Commit:** `feat(ui): tab close warning, window-exit flush and stable-id dedup`

### U8 — Outline lazy expand + position jump + panel collapse
**Design ref:** `design.md:340-341`; audit: nodes always expanded; jump hard-codes `{x:0,y:0}`.
**Deliverable:** (1) Outline nodes start collapsed with a disclosure toggle; children fetch on expand. (2) Click navigates to `{page, x, y}` from B10 backend. (3) Outline panel has a collapse toggle. Vitest: collapsed node click expands; navigate receives x/y.
**Commit:** `feat(ui): outline lazy expansion, position jump and panel collapse`

### U9 — External link intent display + conditional back button
**Design ref:** `design.md:346-348`; audit: link hot zones transparent with no intent affordance; back button always visible-disabled.
**Deliverable:** (1) URI link hot zones get a subtle underline/icon hint and an in-app confirmation sheet showing the URL (replaces `window.confirm`). (2) Back button hidden entirely when `!canGoBack` (per design "只在有历史时出现"). Vitest: external link renders intent affordance; back button absent when no history.
**Commit:** `feat(ui): external-link intent affordance and conditional back button`

---

## Out of scope (documented)

- **Android build** — `design.md:651`, `env.md`: NDK missing, JRE stub-only. Deferred until env ready.
- **Linux build** — `design.md:577`: must run on Linux host. Deferred.
- **Continuous scroll / virtualization** — `design.md:262` accepts single-page view.
- **Prerender / low-res cache replacement** — performance targets (`design.md:642-643`), follow-up.
- **fetch-fixtures curated entries** — mechanism exists; curating specific third-party PDFs is a content task, not a code gap.

---

## Execution order rationale

Backend B6→B7→B8 first (independent, low-risk, unblock nothing but build confidence). Then B1→B2 (error + close-recovery contract, foundation for U6/U7). Then B3→B4 (selection). B5 (stable id, needed by U7). B9→B10 (platform + outline position, needed by U8). X-series next (test/fixture depth). UI modules U1→U9 last because several depend on the backend contracts (B2, B5, B10). Within UI, U1 (CSS) unblocks U2/U3 visually.
