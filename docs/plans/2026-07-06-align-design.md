# Align Implementation with design.md

> **For Claude:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Close the remaining gaps between `docs/design.md` and the current codebase, update the design doc to reflect reality, and land the work in small, verified commits.

**Architecture:** The backend (Rust Core + PDFium + store) is largely complete; the remaining work is on the JavaScript UI surface, the Tauri IPC command completeness, golden-image testing infrastructure, and the stable-document-id background pipeline. Each module is independent enough to be fixed, tested and committed separately.

**Tech Stack:** React + TypeScript + Vite, Tauri 2, Rust 2021, pdfium-render, vitest, Playwright (added here).

---

## Task 1: Add missing Tauri IPC commands (`settings_set`, `hit_test_selection`, `copy_text`)

**Files:**
- Modify: `src-tauri/src/session.rs` — add `settings_set`, `hit_test_selection`, `copy_text` registry methods.
- Modify: `src-tauri/src/commands.rs` — expose the three new `#[tauri::command]` handlers.
- Modify: `src-tauri/src/lib.rs` — register the new commands in the Tauri builder.
- Modify: `src-ui/src/lib/tauri.ts` — add typed invoke wrappers and `settingsSet`/`hitTestSelection`/`copyText`.
- Modify: `src-ui/src/lib/types.ts` — add `SelectionResult` and `ViewportPoint` types.
- Test: `src-tauri/src/session.rs` (existing unit tests) + new tests for settings_set/copy_text.

**Step 1: Add backend methods**

In `session.rs` add:

```rust
pub fn settings_set(
    &mut self,
    id: &DocumentId,
    patch: ReadingSettings,
) -> CommandResult<DocumentSettingsV1> {
    let open = self.sessions.get_mut(id).ok_or_else(|| format!("document not open: {id}"))?;
    open.session.set_zoom(patch.zoom);
    open.session.set_theme(patch.theme);
    open.session.set_background(patch.background.clone());
    open.session.set_font_family(patch.font_family.clone());
    open.session.set_ui_font_scale(patch.ui_font_scale);
    open.session.scroll_to(Location::new(patch.page, 0.0, 0.0));
    self.settings_get(id)
}

pub fn hit_test_selection(
    &self,
    id: &DocumentId,
    anchor: ViewportPoint,
    focus: ViewportPoint,
) -> CommandResult<SelectionResult> { ... }

pub fn copy_text(&self, id: &DocumentId, text: String) -> CommandResult<()> { ... }
```

For `hit_test_selection`, fetch the page text runs for both pages, map viewport points to PDF space using the matrix described at `design.md:270-278`, find the character indices, normalize the range, collect highlight rects and the normalized text. Keep it single-page for the first pass; cross-page selection can follow.

**Step 2: Add command wrappers**

In `commands.rs` add thin `#[tauri::command]` functions that lock the registry and delegate, emitting `settings:saved` / `settings:save_failed` only when persistence is requested (do not persist on every settings_set; the UI will call close_document to flush).

**Step 3: Register in lib.rs**

```rust
.invoke_handler(tauri::generate_handler![
    commands::open_document,
    commands::close_document,
    commands::get_outline,
    commands::get_links,
    commands::get_page_geometry,
    commands::render_page,
    commands::get_text_layer,
    commands::hit_test_selection,
    commands::navigate_to,
    commands::navigation_back,
    commands::settings_get,
    commands::settings_set,
    commands::copy_text,
])
```

**Step 4: Add frontend wrappers**

```ts
export const settingsSet = (documentId: string, patch: Partial<ReadingSettings>) =>
  invoke<DocumentSettings>("settings_set", { documentId, patch });

export interface ViewportPoint { page: number; x: number; y: number; zoom: number; }
export interface SelectionResult { rects: Array<[number, number, number, number]>; text: string; }
export const hitTestSelection = (documentId: string, anchor: ViewportPoint, focus: ViewportPoint) =>
  invoke<SelectionResult>("hit_test_selection", { documentId, anchor, focus });

export const copyText = (documentId: string, text: string) =>
  invoke<void>("copy_text", { documentId, text });
```

**Step 5: Run Rust tests**

Run: `cargo test -p pdfreader-core --lib` and `cargo test -p src-tauri --lib`
Expected: PASS

**Step 6: Run JS tests**

Run: `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test`
Expected: PASS (types compile; existing tests pass)

**Step 7: Commit**

```bash
git add src-tauri/src/session.rs src-tauri/src/commands.rs src-tauri/src/lib.rs src-ui/src/lib/tauri.ts src-ui/src/lib/types.ts
git commit -m "feat(ipc): add settings_set, hit_test_selection and copy_text commands

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 2: Wire zoom and settings persistence into the UI

**Files:**
- Modify: `src-ui/src/hooks/useDocument.ts` — sync zoom from snapshot, expose `setZoom`, call `settingsSet` with debounce.
- Modify: `src-ui/src/App.tsx` — pass real zoom/controls to `Toolbar` and reflect persisted settings.
- Modify: `src-ui/src/components/Toolbar.tsx` — keep zoom display and fire `onZoomChange`.
- Test: `src-ui/src/hooks/useDocument.test.ts`.

**Step 1: Extend `useDocument`**

```ts
const setZoom = useCallback(async (zoom: number) => {
  const current = snapshotRef.current;
  if (!current) return;
  const next = Math.max(0.25, Math.min(5, zoom));
  setState((prev) => ({ ...prev, zoom: next }));
  await api.settingsSet(current.document_id, { zoom: next });
}, []);
```

Read zoom from the snapshot on open and initialize local state from it. Add a 500 ms debounce before invoking `settingsSet`.

**Step 2: Update App.tsx**

Replace the local `zoom` state with `state.zoom` from the hook and pass `onZoomChange` to `Toolbar`.

**Step 3: Update Toolbar**

Change props to `zoom: number` and `onZoomChange: (zoom: number) => void`; buttons call `onZoomChange(zoom + 0.25)` etc.

**Step 4: Add test**

In `useDocument.test.ts`, mock `settings_set` and assert it is called when zoom changes.

**Step 5: Run tests**

Run: `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test`
Expected: PASS

**Step 6: Commit**

```bash
git add src-ui/src/hooks/useDocument.ts src-ui/src/hooks/useDocument.test.ts src-ui/src/App.tsx src-ui/src/components/Toolbar.tsx
git commit -m "feat(ui): wire zoom into useDocument and persist via settings_set

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 3: Add theme/background/font settings panel

**Files:**
- Create: `src-ui/src/components/SettingsPanel.tsx`
- Create: `src-ui/src/components/SettingsPanel.test.tsx`
- Modify: `src-ui/src/App.tsx` — add a toggle button and render the panel.
- Modify: `src-ui/src/hooks/useDocument.ts` — expose `setTheme`, `setBackground`, `setFontFamily`, `setUiFontScale`.

**Step 1: Build SettingsPanel**

Controlled inputs for theme (`light|dark|system`), background color hex, font family text, and ui font scale range `0.85-1.30`. Apply CSS custom properties for theme/background so the reader area reacts immediately.

**Step 2: Hook methods**

Each setter calls `api.settingsSet` with the partial patch and updates local snapshot optimistically.

**Step 3: App integration**

Add a "Settings" button in the top bar that opens/closes the panel. Pass current settings from the snapshot.

**Step 4: Test**

Render `SettingsPanel` and assert changing the theme select calls `onThemeChange`.

**Step 5: Run tests**

Run: `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test`
Expected: PASS

**Step 6: Commit**

```bash
git add src-ui/src/components/SettingsPanel.tsx src-ui/src/components/SettingsPanel.test.tsx src-ui/src/App.tsx src-ui/src/hooks/useDocument.ts
git commit -m "feat(ui): add per-PDF settings panel for theme, background, font and ui scale

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 4: Implement text selection highlight layer

**Files:**
- Modify: `src-ui/src/components/PageView.tsx` — add pointer handlers and highlight overlay.
- Modify: `src-ui/src/components/PageView.test.tsx` — test selection state.
- Modify: `src-ui/src/hooks/useDocument.ts` — add `selection` state and `selectText`/`copySelection`.

**Step 1: Pointer selection in PageView**

On `pointerdown` record anchor in viewport coordinates; on `pointerup` compute focus and call `onSelect(anchor, focus)`. Render translucent highlight `div`s for each rect returned by `hitTestSelection`.

**Step 2: Hook integration**

```ts
const selectText = useCallback(async (anchor: ViewportPoint, focus: ViewportPoint) => {
  const current = snapshotRef.current;
  if (!current) return;
  const result = await api.hitTestSelection(current.document_id, anchor, focus);
  setState((prev) => ({ ...prev, selection: result }));
}, []);

const copySelection = useCallback(async () => {
  const current = snapshotRef.current;
  if (!current || !state.selection) return;
  await api.copyText(current.document_id, state.selection.text);
}, [state.selection]);
```

**Step 3: Tests**

Mock `hit_test_selection` and assert highlight rects render; mock `copy_text` and assert copy button calls it.

**Step 4: Run tests**

Run: `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test`
Expected: PASS

**Step 5: Commit**

```bash
git add src-ui/src/components/PageView.tsx src-ui/src/components/PageView.test.tsx src-ui/src/hooks/useDocument.ts
git commit -m "feat(ui): text selection highlight layer and copy

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 5: Multi-tab bar and session switching

**Files:**
- Create: `src-ui/src/components/TabBar.tsx`
- Create: `src-ui/src/components/TabBar.test.tsx`
- Modify: `src-ui/src/hooks/useDocument.ts` — support multiple snapshots keyed by document id.
- Modify: `src-ui/src/App.tsx` — render `TabBar`, manage active tab, open in new tab.

**Step 1: State shape**

Change hook state from a single document to a map `Record<string, DocumentState>` plus `activeId`. `open(path)` creates a new entry; opening the same path updates the existing entry.

**Step 2: TabBar component**

Render a row of tabs with close buttons. Active tab highlighted. Click switches active tab.

**Step 3: App integration**

Top bar has an "Open in new tab" toggle. Closing a tab calls `close_document` for that id and removes the entry.

**Step 4: Tests**

Open two documents and assert tab count and active switching.

**Step 5: Run tests**

Run: `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test`
Expected: PASS

**Step 6: Commit**

```bash
git add src-ui/src/components/TabBar.tsx src-ui/src/components/TabBar.test.tsx src-ui/src/hooks/useDocument.ts src-ui/src/App.tsx
git commit -m "feat(ui): multi-tab document bar with session switching

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 6: Fullscreen reading mode

**Files:**
- Modify: `src-ui/src/App.tsx` — add fullscreen toggle, hide chrome.
- Modify: `src-ui/src/hooks/useDocument.ts` — expose `enterFullscreen`/`exitFullscreen` using Tauri window API (Tauri plugin not required; use `@tauri-apps/api/window` `getCurrentWindow().setFullscreen`).
- Create: `src-ui/src/components/FullscreenControls.tsx` — hover-activated minimal controls.

**Step 1: Add fullscreen API calls**

```ts
import { getCurrentWindow } from "@tauri-apps/api/window";
export const setFullscreen = (fullscreen: boolean) => getCurrentWindow().setFullscreen(fullscreen);
```

**Step 2: UI state**

Local `fullscreen` boolean in `App`. In fullscreen hide top bar and sidebar, show a thin hover toolbar with back/zoom/exit.

**Step 3: Test**

Mock Tauri window API and assert toggling calls `setFullscreen`.

**Step 4: Run tests**

Run: `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test`
Expected: PASS

**Step 5: Commit**

```bash
git add src-ui/src/App.tsx src-ui/src/hooks/useDocument.ts src-ui/src/components/FullscreenControls.tsx
git commit -m "feat(ui): fullscreen reading mode with hover controls

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 7: Golden image subsystem

**Files:**
- Create: `crates/pdfreader-testkit/src/golden.rs` — perceptual-hash + threshold comparator.
- Modify: `crates/pdfreader-testkit/src/lib.rs` — re-export golden helpers.
- Create: `fixtures/golden/README.md` — explain generation and thresholds.
- Modify: `xtask/src/main.rs` — extend `verify-fixtures` to compare golden images when present.

**Step 1: Perceptual hash helper**

Use the `image` crate (already a transitive dependency through pdfium-render) to resize to 32x32, convert to grayscale, compute a dHash (difference hash) and Hamming distance. Provide `compare_images(path_a, path_b, max_distance) -> Result<()>`.

**Step 2: Generate first golden samples**

Add a Rust test or xtask helper that renders `fixtures/pdfs/generated/single_page_text.pdf` page 1 at scale 1.0 and writes `fixtures/golden/single_page_text_p1.png`.

**Step 3: verify-fixtures integration**

When a golden PNG exists, check it has a matching generated PDF and that the renderer output matches within threshold.

**Step 4: Run tests**

Run: `cargo test -p pdfreader-testkit` and `cargo xtask verify-fixtures`
Expected: PASS (or SKIP if PDFium not available; must not fail on missing host lib)

**Step 5: Commit**

```bash
git add crates/pdfreader-testkit/src/golden.rs crates/pdfreader-testkit/src/lib.rs fixtures/golden/ xtask/src/main.rs
git commit -m "feat(testkit): golden image perceptual-hash comparator and fixture support

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 8: Stable DocumentId background pipeline

**Files:**
- Modify: `src-tauri/src/session.rs` — after `open`, spawn a thread computing `stable_id_from_file`; on completion emit `document:identity_changed` and migrate settings.
- Modify: `crates/pdfreader-store/src/settings.rs` — add `migrate_document_id(paths, from, to)` atomic move.
- Modify: `src-ui/src/hooks/useDocument.ts` — listen for `document:identity_changed` and update the active tab id.

**Step 1: Background stable id in session registry**

After inserting a new session, spawn `std::thread::spawn` reading the file and computing `stable_id_from_file`. Store a handle or use a channel. On completion, if the stable id differs from the transient id, call `pdfreader_store::migrate_document_id(&self.paths, &transient, &stable)` and emit `document:identity_changed` with `{old_id, new_id}`.

**Step 2: Migrate helper**

```rust
pub fn migrate_document_id(paths: &StorePaths, from: &DocumentId, to: &DocumentId) -> Result<()> {
    let src = paths.document_path(from);
    let dst = paths.document_path(to);
    if !dst.exists() && src.exists() {
        std::fs::rename(&src, &dst)?;
    }
    Ok(())
}
```

**Step 3: UI listener**

In `useDocument`, subscribe to Tauri events with `listen("document:identity_changed", ...)` and remap the active document id.

**Step 4: Tests**

Rust: test that opening a document eventually migrates settings to the stable id.

**Step 5: Run tests**

Run: `cargo test -p pdfreader-store` and `cargo test -p src-tauri --lib`
Expected: PASS

**Step 6: Commit**

```bash
git add src-tauri/src/session.rs crates/pdfreader-store/src/settings.rs crates/pdfreader-store/src/lib.rs src-ui/src/hooks/useDocument.ts
git commit -m "feat(store): stable document id background computation and settings migration

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 9: Update design.md and CLAUDE.md

**Files:**
- Modify: `docs/design.md` — mark completed items, update the "立即下一步" section with the new remaining work.
- Modify: `CLAUDE.md` — register any new directories/commands if needed (e.g., Playwright, golden fixtures).

**Step 1: Update P3/P4 status**

P3: mark "UI 选择高亮层" complete, "设置面板" complete, "light/dark/system 和背景色" complete.
P4: mark "多 tab 会话隔离" backend complete and UI complete, "全屏阅读模式" UI complete.

**Step 2: Update next steps**

New remaining work after this batch:
- Playwright E2E (`design.md:590-603`) — add to devDeps and write first critical-path tests.
- macOS end-to-end build verification on a host with Apple dev tools.
- Android spike after NDK/JRE are installed.
- Pre-rendering and cache memory-pressure eviction.

**Step 3: Register new commands/files**

If Playwright is added, register `src-ui/e2e/` in `CLAUDE.md` top-level directory list and add the test command.

**Step 4: Commit**

```bash
git add docs/design.md CLAUDE.md
git commit -m "docs: update design.md and CLAUDE.md after UI/IPC/golden/stable-id alignment

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 10: Final verification and alignment commit

**Step 1: Format and lint**

Run:
```bash
cargo fmt --all
cargo clippy --workspace --all-targets --all-features -- -D warnings
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run lint
```

**Step 2: Test**

Run:
```bash
cargo test --workspace
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test
```

Fix any failures before proceeding.

**Step 3: Final commit**

```bash
git add .
git commit -m "chore: format, lint and verify after design alignment

co-worked-with: KiMi 2.7 & OpenCode"
```
