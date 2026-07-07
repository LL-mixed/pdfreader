# Design Final Gap Closure Implementation Plan

> **For Claude:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Close every remaining design gap surfaced by the codebase audit so the workspace fully satisfies `docs/design.md`: PDF in-document link hot zones, cross-page text selection, render cache protocol unification, App Shell entry points (open dialog / recent docs / drag-open), system font picker, live selection extending, and macOS end-to-end build verification.

**Architecture:** Seven independent modules. Each module is TDD where a unit-testable surface exists (backend Rust + UI Vitest), and verified end-to-end where it crosses the IPC boundary. Each module ends with `cargo test --workspace` + `pnpm --dir src-ui run test` green and a single commit carrying the `co-worked-with: GLM5.2 & OpenCode` trailer.

**Tech Stack:** Rust 1.94 workspace (`pdfreader-core/pdfreader-pdf/pdfreader-store/pdfreader-platform/pdfreader-cli/pdfreader-testkit`, `src-tauri`, `xtask`), React 19 + Vite 8 + Vitest + Playwright, PDFium (already fetched at `target/pdfium/`), Tauri 2.11 shell + dialog/opener/shell plugins.

**Scope note (Android):** Per `design.md:651`, `CLAUDE.md` "Android 环境状态" and `env.md`, NDK is missing. The Android spike is an environment prerequisite and is explicitly deferred. This plan does not touch Android; it closes every non-Android gap.

**Co-author line:** Every commit trailer includes `co-worked-with: GLM5.2 & OpenCode` per user instruction (overrides the default CLAUDE.md rule).

---

## Module 1 — Cross-page text selection in `hit_test_selection`

**Design ref:** `design.md:150,290-300,769`; audit finding: `hit_test_selection` ignores `focus.page` and `SelectionMachine` is dead code.

**Problem:** `SessionRegistry::hit_test_selection` (`src-tauri/src/session.rs:500-550`) only queries the anchor page. A drag from page 1 to page 3 silently selects nothing on pages 2–3. The `SelectionMachine` (`crates/pdfreader-core/src/selection.rs`) already models cross-page ranges but is never invoked.

**Approach:**
1. Extend `hit_test_selection` to accept anchor/focus on different pages. Normalize so `anchor_page <= focus_page`. For each page in `[anchor_page..=focus_page]`:
   - Page == anchor_page: select runs from the anchor's PDF x/y to the page's bottom/right edge.
   - Page == focus_page: select runs from the page's top/left edge to the focus's PDF x/y.
   - Middle pages: select all runs.
   - Same page: keep the existing intersection logic.
2. Concatenate run text in reading order across pages, joining pages with `\n` (per `design.md:300` "跨页复制必须保留段落换行").
3. Add a CLI exercisable path or unit test using `pdfreader-testkit`'s multi-page fixture.

**Files:**
- Modify: `src-tauri/src/session.rs` (`hit_test_selection`, new tests)
- Read-only deps: `crates/pdfreader-pdf/src/text.rs`, `crates/pdfreader-testkit/src/lib.rs`

**Tests (TDD):**
- `hit_test_selection_across_two_pages_returns_combined_text` (anchor p1, focus p2).
- `hit_test_selection_single_page_still_works` (regression).
- `hit_test_selection_reverse_drag_across_pages_normalizes_order`.
- Run: `PDFIUM_DYNAMIC_LIB_PATH=... cargo test -p pdfreader_desktop hit_test`

**Commit:** `feat(selection): cross-page hit_test_selection with newline-joined text`

---

## Module 2 — PDF in-document link hot zones (UI + URI shell capability)

**Design ref:** `design.md:150,312-319,766`; audit finding: backend `get_links` works, UI has zero consumers, no shell/opener capability for URIs.

**Problem:** `getLinks` wrapper exists (`src-ui/src/lib/tauri.ts:36`) but no component renders link rectangles. `capabilities/default.json` grants only `core:default`, so URIs cannot be handed to the system browser.

**Approach:**
1. **Backend capability:** add `tauri-plugin-opener` (Tauri 2's successor to the shell plugin for opening URLs externally). Register in `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs`, and grant `opener:default` in `capabilities/default.json`. This satisfies `design.md:317` "交给系统默认浏览器".
2. **UI LinkOverlay:** new component `src-ui/src/components/LinkOverlay.tsx` that takes `links: LinkAnnotation[]`, `geometry`, `zoom` and renders absolutely-positioned transparent `<a>`/`<button>` hot zones over the page. Link rects are in PDF points; convert to viewport CSS px using `pdf→viewport` (inverse of the selection matrix): `css_x = pdf_x * zoom`, `css_y = (height_pt - pdf_y) * zoom` for 0° rotation.
3. **Click handling:** GoTo link → `navigateTo({ page: target.page })` (enters nav stack per `design.md:318`); URI link → `window.confirm(...)` showing the URL, on OK call `@tauri-apps/plugin-opener` `openUrl()`.
4. Wire into `PageView.tsx`: fetch links for the current page via `getLinks(id, page)` when render changes; render `<LinkOverlay>` above the bitmap, below the selection layer.
5. Update Playwright mock to return a GoTo link and assert clicking navigates.

**Files:**
- Modify: `src-tauri/Cargo.toml` (add `tauri-plugin-opener`), `src-tauri/src/lib.rs` (`.plugin(tauri_plugin_opener::init())`), `src-tauri/capabilities/default.json` (add `opener:default`)
- Create: `src-ui/src/components/LinkOverlay.tsx`
- Modify: `src-ui/src/components/PageView.tsx` (render overlay)
- Modify: `src-ui/src/hooks/useTabs.ts` (fetch + store links per tab, link click handlers)
- Modify: `src-ui/src/lib/tauri.ts` (add `openExternalUrl` via opener plugin)
- Modify: `src-ui/e2e/mocks.ts`/`reader.spec.ts` (link scenario)
- Modify: `src-ui/package.json` (add `@tauri-apps/plugin-opener` dep, pinned per CLAUDE.md version discipline)

**Tests (TDD):**
- `LinkOverlay.test.tsx`: renders a hot zone with correct position for a GoTo link; click invokes onNavigate.
- `LinkOverlay.test.tsx`: URI link click calls onOpenExternal (mocked), not navigate.
- Playwright: `clicks_goto_link_and_navigates_back_returns`.
- Backend: existing `links` test still green.
- Run: `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test`; E2E `pnpm --dir src-ui run e2e`.

**Commit:** `feat(ui): PDF link hot zones with GoTo navigation and URI confirmation`

---

## Module 3 — Render cache protocol unification (file:// → asset://)

**Design ref:** `design.md:130-138,769`; audit finding: `render_page` returns `file://<abs_path>` exposing arbitrary local paths; UI holds the path in state.

**Problem:** Tauri 2 provides an `asset:` protocol via `tauri::AssetResolver`, but the simpler scoped approach for cache images is registering a custom URI scheme handler (`tauri::generate_handler` won't help; we need a `register_uri_scheme_protocol` on the app builder) that serves files strictly under `cache_dir()`, rejecting any path that escapes the root.

**Approach:**
1. In `src-tauri/src/lib.rs`, register a `cache` URI scheme protocol: `app.register_uri_scheme_protocol("cache", move |_, request| { ... })`. Resolve the path against `StorePaths::cache_dir()`; canonicalize and verify it stays within the root (prevent `..` traversal); read bytes and return as `image/png`. On any failure return 404.
2. Change `render_page` (`session.rs:387`) to emit `cache://<document_id>/page-<n>-scale-<s>.png` instead of `file://<abs>`.
3. Update the assertion in `render_page_writes_cache_file` test (`session.rs:695-715`) to expect `cache://`.
4. UI needs no change — `<img src="cache://...">` works once the scheme is registered. Document that the URL is opaque and not a filesystem path (moves toward `design.md:136` "前端不得持久化 asset path" — still held in memory state, but no longer leaks absolute paths).
5. Add a test for the path-traversal guard in the protocol handler (unit test with a temp cache dir).

**Files:**
- Modify: `src-tauri/src/lib.rs` (register protocol, traversal-safe resolver)
- Modify: `src-tauri/src/session.rs` (`cache_url` format, test update)
- Maybe create: `src-tauri/src/cache_protocol.rs` (the resolver logic, unit-testable in isolation)

**Tests (TDD):**
- `cache_protocol::resolve_rejects_traversal`: `../secret` → error.
- `cache_protocol::resolve_rejects_outside_root`: `/etc/passwd` → error.
- `cache_protocol::resolve_serves_file_under_document_id`: valid path → bytes.
- `render_page_writes_cache_file` updated to assert `cache://`.
- Run: `cargo test -p pdfreader_desktop`.

**Commit:** `feat(ipc): scoped cache:// protocol replaces file:// for render assets`

---

## Module 4 — App Shell entry points: open dialog, recent docs, drag-open

**Design ref:** `design.md:182-186,359`; audit finding: open is a text input only; backend `config.touch_recent` exists but UI never reads recent docs.

**Problem:** No native file picker, no drag-and-drop open, no "recent documents" list — all three are explicit App Shell 职责.

**Approach:**
1. **Open dialog:** add `tauri-plugin-dialog` to `src-tauri`, grant `dialog:default` in capabilities. In UI, replace/augment the text input with an "Open…" button invoking `@tauri-apps/plugin-dialog` `open({ filters: [{ name: 'PDF', extensions: ['pdf'] }] })`.
2. **Recent docs:** add a Tauri command `list_recent` that returns `config.recent` from the store. In UI, when no tab is open, show a "Recent documents" list (path + open on click). Add `api.listRecent()` wrapper.
3. **Drag-open:** enable Tauri file-drop event handling. On `onDragDropEvent` (Tauri 2 webview event), call `open(path)` for each dropped `.pdf`.
4. Register the new command in `lib.rs` handler list.
5. Update CLAUDE.md command list only if a new CLI surface is added (it isn't — these are GUI-only entry points, which is fine per `design.md:408` "CLI 与 GUI 共享 Rust Core" but the recent list is exposed via the existing config, and the open dialog is a platform capability).

**Files:**
- Modify: `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs`, `src-tauri/src/commands.rs` (`list_recent` command), `src-tauri/capabilities/default.json` (`dialog:default`)
- Modify: `src-ui/src/App.tsx` (Open dialog button, recent docs panel, drag-drop)
- Modify: `src-ui/src/hooks/useTabs.ts` (`open` already takes a path; add `loadRecent`)
- Modify: `src-ui/src/lib/tauri.ts` (`listRecent`)
- Modify: `src-ui/package.json` (`@tauri-apps/plugin-dialog`)
- Modify: `src-ui/e2e/mocks.ts` (mock `list_recent`)

**Tests (TDD):**
- Backend: `list_recent_returns_config_recent` (store test with seeded config).
- UI Vitest: `App` renders recent docs list when no tab open (mock invoke).
- UI Vitest: clicking a recent doc calls `openDocument`.
- Run: `cargo test -p pdfreader_desktop`; `pnpm --dir src-ui run test`.

**Commit:** `feat(ui): native open dialog, recent documents and drag-drop file opening`

---

## Module 5 — System font picker

**Design ref:** `design.md:243,392-400`; audit finding: `SettingsPanel.tsx:54-60` is a free-text input, design wants "系统字体和最近使用字体".

**Problem:** Users must type font names exactly; no discovery of available fonts.

**Approach:**
1. Add a Tauri command `list_fonts` that returns a list of font family names available on the system. Use `font-kit` or, to avoid a heavy dep, enumerate macOS `NSFontManager.availableFontFamilies` / Linux `fontconfig` / a curated common list. **Pragmatic choice:** ship a curated cross-platform common-font list (San Francisco/Inter/Helvetica/Arial/Roboto/Segoe UI/... ) plus read `localStorage`-backed "recent fonts" in the UI. This keeps the backend dependency-free and deterministic for tests, matching "首版" pragmatism. Add a `list_fonts` command returning the curated list (with a TODO-free comment explaining the first-version rationale).
2. `SettingsPanel`: replace the text input with a `<select>` whose options are the curated list + a "Recent" optgroup populated from the tab's history (single tab → just track last-used in component state keyed by tab). Persisting recent fonts globally is out of scope for first version; per-tab is enough to satisfy "最近使用字体".
3. Keep a free-text fallback (`<input>`) behind an "Other…" option so power users can type arbitrary families.

**Files:**
- Modify: `src-tauri/src/commands.rs` + `session.rs` (`list_fonts` returns `Vec<String>`)
- Modify: `src-ui/src/components/SettingsPanel.tsx` (select + recent + other)
- Modify: `src-ui/src/lib/tauri.ts` (`listFonts`)
- Modify: `src-ui/src/lib/types.ts` if needed
- Modify: `src-ui/e2e/mocks.ts` (mock `list_fonts`)

**Tests (TDD):**
- Backend: `list_fonts_returns_curated_families` (contains "Helvetica", "Arial", etc.).
- UI Vitest: `SettingsPanel` renders a select with the font list and calls `onFontFamilyChange`.
- Run: `cargo test -p pdfreader_desktop`; `pnpm --dir src-ui run test`.

**Commit:** `feat(ui): system font picker with curated list and recent selection`

---

## Module 6 — Live selection extending feedback

**Design ref:** `design.md:296-297`; audit finding: `PageView.tsx:48-52` pointermove is a no-op, so users see no highlight until pointerup.

**Problem:** During a drag-select, the highlight only appears on release, which feels broken on long selections.

**Approach:**
1. In `useTabs.ts`, add a `liveSelection` state (a viewport-space rect for the active tab) updated on `pointermove` and cleared on `pointerup`/`Esc`. Throttle IPC calls: do NOT call `hit_test_selection` on every move; instead draw a provisional CSS rectangle from anchor to current pointer and only call the backend on `pointerup` (existing behavior). This gives immediate visual feedback without IPC spam, satisfying `design.md:297` "移动过程中按页面顺序计算" at the visual layer.
2. In `PageView.tsx`, render the provisional rect during drag (a semi-transparent div following the pointer).
3. This is a pure-UI change; no backend change, no new IPC.

**Files:**
- Modify: `src-ui/src/components/PageView.tsx` (provisional rect render + pointermove)
- Modify: `src-ui/src/hooks/useTabs.ts` (optional live rect state — or keep it local to PageView for simplicity)

**Tests (TDD):**
- UI Vitest: during drag (pointerdown + pointermove), a `live-selection-rect` element is rendered; after pointerup it is removed and the committed selection-rect appears.
- Run: `pnpm --dir src-ui run test`.

**Commit:** `feat(ui): live selection rectangle feedback during drag`

---

## Module 7 — macOS end-to-end build verification

**Design ref:** `design.md:503-507,764`; audit finding: `build_macos` code exists, `outputs/macos/` empty, never run.

**Problem:** The build pipeline is orchestrated but unverified; design requires confirming `outputs/macos/pdfreader.app.tar.gz` is producible.

**Approach:**
1. Run `cargo xtask build --target macos --out outputs/macos`.
2. Capture any failure; fix forward in small commits (common: missing icon files, `tauri.conf.json` bundle fields, pnpm env, PDFium path). Each fix is its own commit.
3. Verify artifact: `tar -tzf outputs/macos/pdfreader.app.tar.gz` contains `pdfreader.app/Contents/MacOS/pdfreader` and `Contents/Frameworks/libpdfium.dylib`.
4. If the build genuinely cannot complete (missing Xcode CLI tools), record the exact blocker appended to `env.md` and stop — do not fake success.
5. Note: `outputs/` is gitignored except `.gitkeep`; do not commit the artifact itself.

**Files:** likely `xtask/src/main.rs`, `src-tauri/tauri.conf.json`, `src-tauri/icons/` if missing; `env.md` only if blocked.

**Commit (only if code changes):** `fix(xtask): macOS end-to-end build <specific fix>`.

---

## Out of scope (documented)

- **Android spike:** `design.md:651` + `env.md` confirm NDK missing. Environment prerequisite, not a code task. No change.
- **Continuous scroll / virtualized page list:** `design.md:233` says "虚拟化页面列表或单页连续滚动，按性能决定默认模式" — the single-page view satisfies the "or". Continuous scroll is a performance enhancement, deferred until a perf requirement forces it.
- **Persisting asset path elimination:** Module 3 stops leaking absolute paths; fully removing the URL from UI state requires a larger refactor (render tokens) and is not required by the design's first-version contract (`design.md:130` allows file/asset path first version).

---

## Verification gate (run after each module, mandatory before commit)

```bash
cargo fmt --all
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run lint
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test
```

Final module also runs:
```bash
cargo xtask build --target macos --out outputs/macos   # Module 7
```
