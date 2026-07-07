# Align implementation with docs/design.md

> **For Claude:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or manual execution to implement this plan task-by-task.

**Goal:** Close the remaining gaps between the current implementation and `docs/design.md`, especially the items listed in design.md's "立即下一步" section.

**Architecture:** Backend (Rust Core + Tauri IPC) already covers most of P0-P4. The remaining work is small protocol completions (rotation in render, cache cleanup, exit flush, viewport-space highlight rects) and one UI surface (PDF link hot-zones). Each module is independently committable.

**Tech Stack:** Rust (Tauri 2, pdfium-render), TypeScript/React/Vite, cargo test, pnpm test/e2e.

---

### Task 1: Add rotation parameter to `render_page`

**Design reference:** `docs/design.md:148` — `render_page` input includes `rotation`; output includes `rotation`.

**Files:**
- Modify: `crates/pdfreader-pdf/src/document.rs:252-300` (add `rotation: f64` to `RenderedPage` and `render_page`, use `PdfRenderConfig` rotation)
- Modify: `src-tauri/src/session.rs:41-51` (add `rotation: f64` to `RenderResult`)
- Modify: `src-tauri/src/session.rs:362-396` (forward rotation from caller)
- Modify: `src-tauri/src/commands.rs:112-140` (accept `rotation: f64` argument)
- Modify: `src-ui/src/lib/types.ts:41-48` (add `rotation` to `RenderResult`)
- Modify: `src-ui/src/lib/tauri.ts` (add `rotation` argument to `renderPage`)
- Modify: `src-ui/src/hooks/useTabs.ts:77-83,101-103,150-157,196-200,211-217` (pass active page rotation)

**Tests:**
- Update `src-tauri/src/session.rs:692-711` to assert `rotation` is persisted in `RenderResult`.
- Add `crates/pdfreader-pdf/src/document.rs` test rendering a rotated page at 90° and verifying `RenderedPage.rotation`.

**Verification:**
```bash
cargo test --workspace
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test
```

**Commit:**
```bash
git add crates/pdfreader-pdf/src/document.rs src-tauri/src/session.rs src-tauri/src/commands.rs src-ui/src/lib/types.ts src-ui/src/lib/tauri.ts src-ui/src/hooks/useTabs.ts
git commit -m "feat(render): forward page rotation through render_page IPC" -m "co-worked-with: KiMi 2.7 & OpenCode"
```

---

### Task 2: Clean up render cache on document close

**Design reference:** `docs/design.md:137` — cache can be deleted on document close.

**Files:**
- Modify: `src-tauri/src/session.rs:302-334` (delete `self.paths.cache_dir().join(id.to_string())` after removing session)

**Tests:**
- Update `src-tauri/src/session.rs:622-641` to render a page, close document, and assert cache directory is removed.

**Verification:**
```bash
cargo test -p src-tauri
```

**Commit:**
```bash
git add src-tauri/src/session.rs
git commit -m "fix(session): remove render cache directory on document close" -m "co-worked-with: KiMi 2.7 & OpenCode"
```

---

### Task 3: Flush all open sessions on window/exit close

**Design reference:** `docs/design.md:173` — window exit must synchronously flush per-PDF settings; failure logs diagnostics.

**Files:**
- Modify: `src-tauri/src/lib.rs` (add `RunEvent::ExitRequested` / `WindowEvent::CloseRequested` handler that calls `close_document` for all open sessions)
- Modify: `src-tauri/src/session.rs:113-130` (expose `close_all` or iterate sessions)

**Tests:**
- Add `src-tauri/src/session.rs` unit test that opens two sessions, calls a new `flush_all` method, and asserts settings files are written.

**Verification:**
```bash
cargo test -p src-tauri
```

**Commit:**
```bash
git add src-tauri/src/lib.rs src-tauri/src/session.rs
git commit -m "fix(tauri): flush per-pdf settings when window or app exits" -m "co-worked-with: KiMi 2.7 & OpenCode"
```

---

### Task 4: Return viewport-space highlight rects from `hit_test_selection`

**Design reference:** `docs/design.md:282-289` — backend returns highlight rectangles; UI draws them. UI must not hand-roll coordinate math.

**Files:**
- Modify: `src-tauri/src/session.rs:98-103` (document that `rects` are CSS viewport pixels)
- Modify: `src-tauri/src/session.rs:500-550` (convert selected run PDF rects to viewport CSS rects using the same matrix/zoom/rotation)
- Modify: `src-ui/src/components/PageView.tsx:96-115` (use returned CSS pixel rects directly without scaling)

**Tests:**
- Update `src-tauri/src/session.rs:813-851` to assert returned rect coordinates are in CSS pixels and non-negative.

**Verification:**
```bash
cargo test -p src-tauri
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test
```

**Commit:**
```bash
git add src-tauri/src/session.rs src-ui/src/components/PageView.tsx
git commit -m "fix(selection): return viewport-space highlight rects from backend" -m "co-worked-with: KiMi 2.7 & OpenCode"
```

---

### Task 5: Render PDF link hot-zones and wire navigation

**Design reference:** `docs/design.md:314-318` — support GoTo links; URI links show confirmation and open in system browser; every click pushes navigation stack.

**Files:**
- Modify: `src-ui/src/lib/tauri.ts` (add `getLinks`, `openExternal` helpers)
- Modify: `src-ui/src/hooks/useTabs.ts` (fetch links after render, store per-tab links, expose `navigateToLink(id, annotation)`)
- Create: `src-ui/src/components/LinkLayer.tsx` (render clickable rects over the page bitmap)
- Modify: `src-ui/src/components/PageView.tsx` (accept `links` prop and render `LinkLayer`)
- Modify: `src-ui/src/App.tsx` (pass links to `PageView`; handle external link confirmation)

**Tests:**
- Add Playwright E2E or unit test that a PDF with an internal link can be clicked and the current page changes.

**Verification:**
```bash
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run e2e
```

**Commit:**
```bash
git add src-ui/src/lib/tauri.ts src-ui/src/hooks/useTabs.ts src-ui/src/components/LinkLayer.tsx src-ui/src/components/PageView.tsx src-ui/src/App.tsx
git commit -m "feat(ui): render PDF link hot-zones and wire GoTo/URI navigation" -m "co-worked-with: KiMi 2.7 & OpenCode"
```

---

### Task 6: Update docs/design.md

**Files:**
- Modify: `docs/design.md:762-770` (mark completed items, move Android spike and cross-page selection to active backlog)

**Commit:**
```bash
git add docs/design.md
git commit -m "docs: update design.md with completed alignment fixes" -m "co-worked-with: KiMi 2.7 & OpenCode"
```

---

### Final verification

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run lint
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test
```
