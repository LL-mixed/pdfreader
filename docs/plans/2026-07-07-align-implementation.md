# Align Implementation with design.md

> **For Claude:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Close the highest-priority gaps between the current implementation and `docs/design.md`, in small, independently testable and committable modules.

**Architecture:** Each task touches one conceptual module (PDFium lock, SessionRegistry dedup, outline geometry, link overlay, Tauri close flush, JS test). Tests are run after each module; `design.md` is updated at the end to reflect the new state.

**Tech Stack:** Rust (Tauri 2, pdfium-render), TypeScript/React/Vite, Playwright, cargo xtask.

---

## Task 1: Fix failing JS unit test in PageView

**Files:**
- Modify: `src-ui/src/components/PageView.tsx`
- Test: `src-ui/src/components/PageView.test.tsx`

**Step 1: Reproduce the failure**

Run: `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test -- PageView.test.tsx`
Expected: 1 failing test (`shows a live selection rect during drag and removes it on pointerup`).

**Step 2: Fix the live-rect state update**

The test uses `fireEvent.pointerMove` with `clientX: 20, clientY: 30`. The current handler likely does not read `clientX`/`clientY` from the React synthetic event correctly in jsdom, or the live-rect update is batched. Update `PageView.tsx` to compute the live rect from the pointer event coordinates and flush it synchronously (e.g., using a functional setState or a ref-backed update). Keep the production behavior unchanged.

**Step 3: Verify the fix**

Run: `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test -- PageView.test.tsx`
Expected: all tests pass.

**Step 4: Commit**

```bash
git add src-ui/src/components/PageView.tsx src-ui/src/components/PageView.test.tsx
git commit -m "fix(ui): PageView live selection rect updates during drag

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 2: Complete pdfium-lock.json SHA256 for macOS x64

**Files:**
- Modify: `xtask/pdfium-lock.json`
- Test: `cargo xtask fetch-pdfium` (or `cargo xtask verify-fixtures`)

**Step 1: Inspect current lockfile**

Read: `xtask/pdfium-lock.json`
Expected: `linux-x64`, `macos-x64`, `android-arm64` entries have `"sha256": "TBD"`.

**Step 2: Fetch macOS x64 binary and compute SHA256**

Run: `cargo xtask fetch-pdfium --platform macos-x64` (or equivalent command) and capture the SHA256. If no subcommand exists, download the `bblanchon/pdfium-binaries` V8-less build for the locked version from the URL pattern in `xtask/src/fetch_pdfium.rs`, compute SHA256, and update the lockfile.

**Step 3: Update lockfile**

Set the `macos-x64` SHA256 to the computed value. Leave `linux-x64` and `android-arm64` as `TBD` if they cannot be verified locally, but add a comment explaining why. Alternatively, if the URL is known, compute it via curl + shasum.

**Step 4: Verify**

Run: `cargo xtask verify-fixtures` (which checks pdfium-lock structure) and `cargo test -p xtask` if available.

**Step 5: Commit**

```bash
git add xtask/pdfium-lock.json
git commit -m "chore(xtask): lock macOS x64 PDFium SHA256

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 3: Path-based tab deduplication before transient ID

**Files:**
- Modify: `src-tauri/src/session.rs`
- Test: `src-tauri/src/session.rs` (existing tests), add new unit test

**Step 1: Read SessionRegistry::open**

Read: `src-tauri/src/session.rs:158-170`
Expected: dedup only checks `TransientDocumentId`.

**Step 2: Add path dedup lookup**

Before generating the transient ID, normalize the input path to an absolute path and check if any existing session has the same path. If yes, return that session's snapshot. Then generate the transient ID and check again. Update `SessionRegistry` to index sessions by path as well as by transient ID.

**Step 3: Add test**

Add a test opening the same path twice returns the same session without incrementing the tab count, even if mtime changes.

**Step 4: Verify**

Run: `cargo test -p pdfreader-tauri` (or `cargo test --workspace` if the crate is named differently)
Expected: all tests pass, including the new one.

**Step 5: Commit**

```bash
git add src-tauri/src/session.rs
git commit -m "feat(tauri): deduplicate tabs by path before transient ID

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 4: Outline destination with x/y position

**Files:**
- Modify: `crates/pdfreader-pdf/src/outline.rs`
- Modify: `crates/pdfreader-pdf/src/document.rs` (if outline conversion is there)
- Modify: `crates/pdfreader-core/src/types.rs` (Location struct)
- Modify: `src-tauri/src/session.rs` (navigate_to outline handling)
- Modify: `src-ui/src/components/OutlineTree.tsx` (pass x/y)
- Test: existing tests + new outline position test

**Step 1: Add x/y to OutlineNode**

Extend `OutlineNode` with optional `x`, `y` PDF points (f64). Update PDFium extraction to read destination coordinates from `FPDF_DEST` (`FPDFDest_GetPageIndex`, `FPDFDest_GetView`, `FPDFDest_GetLocationInPage`).

**Step 2: Update Location type**

Change `Location` to accept absolute PDF points OR normalize to [0,1] internally. If the design uses normalized coordinates, store the page-relative position. Ensure outline navigation lands at the correct x/y.

**Step 3: Wire through session and UI**

`SessionRegistry::navigate_to` for outline destinations should use the x/y. `OutlineTree` should pass the x/y when invoking `navigate_to`.

**Step 4: Verify**

Run: `cargo test --workspace`
Expected: all tests pass.

**Step 5: Commit**

```bash
git add crates/pdfreader-pdf/src/outline.rs crates/pdfreader-pdf/src/document.rs crates/pdfreader-core/src/types.rs src-tauri/src/session.rs src-ui/src/components/OutlineTree.tsx
git commit -m "feat(pdf/core): preserve outline x/y destination

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 5: Rotated link overlay hot zones

**Files:**
- Modify: `src-ui/src/components/LinkOverlay.tsx`
- Modify: `src-ui/src/components/PageView.tsx` (pass page rotation or transform)
- Test: add rotated link overlay test or extend existing e2e

**Step 1: Read current LinkOverlay**

Read: `src-ui/src/components/LinkOverlay.tsx:25-49`
Expected: comment says assumes 0° rotation.

**Step 2: Compute rotated hit boxes**

Accept `pageRotation` and `pageSize` from `PageView`. Apply the same rotation-aware transform used by `hit_test_selection` (or use a CSS transform on the overlay anchors). For each link, compute the screen-space bounding box corners and render an absolutely positioned polygon or rotated rect.

**Step 3: Verify**

Run: `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test` and `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run e2e`
Expected: all pass. If e2e does not cover rotated pages, add a fixture or note as a limitation.

**Step 4: Commit**

```bash
git add src-ui/src/components/LinkOverlay.tsx src-ui/src/components/PageView.tsx
git commit -m "fix(ui): support rotated pages in link overlay

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 6: Synchronous window-exit settings flush

**Files:**
- Modify: `src-tauri/src/commands.rs` (add flush command or change close signature)
- Modify: `src-tauri/src/session.rs` (close_document synchronous flush)
- Modify: `src-ui/src/hooks/useTabs.ts` (onBeforeUnload handler)
- Test: add Tauri close flush test if possible

**Step 1: Make close_document synchronous-flush**

Update `SessionRegistry::close_document` to call `store.flush()` before returning, and return a `CloseDocumentResult` with `settings_flushed` and optional warning. If flush fails, write a diagnostic log and return `CloseWarning::SettingsFlushFailed`.

**Step 2: Add Tauri command / event**

Expose `close_document` as returning `CloseDocumentResult`. In the UI, call it and on warning show the user a transient message. On `window.beforeunload`, invoke `close_document` synchronously via the Tauri command; because JS cannot truly block, mark closing state and request a synchronous-like close via the Tauri `onWindowEvent` Rust handler.

**Step 3: Verify**

Run: `cargo test --workspace` and `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run lint`
Expected: all pass.

**Step 4: Commit**

```bash
git add src-tauri/src/commands.rs src-tauri/src/session.rs src-ui/src/hooks/useTabs.ts
git commit -m "feat(tauri/ui): synchronous flush on document close

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Task 7: Update design.md to reflect current implementation

**Files:**
- Modify: `docs/design.md`

**Step 1: Re-read design.md sections 175–764**

Identify stale claims:
- `Location` coordinate system (now using PDF points, not just normalized).
- `SelectionMachine` exists but is not used by UI/session; document as a deferred design asset.
- Continuous scrolling / virtualized page list is not implemented; UI shows single-page mode.
- Android still deferred due to NDK/JRE; update status and next steps.
- Path dedup and outline x/y now implemented after Tasks 3 and 4.
- `cache://` custom protocol is used for render cache, which is an implementation detail of the file/cache protocol decision.

**Step 2: Update status and implementation notes**

Edit `design.md` sections:
- P2: add note that outline positions are PDF points, not just page numbers.
- P4: update multi-tab dedup to mention path-based pre-dedup.
- Data model / Location: clarify coordinate representation.
- Immediate next steps: reflect what was actually done and what remains (Android, cross-page selection, etc.).

Do not change the design intent; only synchronize the implementation status.

**Step 3: Verify markdown**

Run: `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run lint` (does not lint markdown; just sanity check). Read the changed sections.

**Step 4: Commit**

```bash
git add docs/design.md
git commit -m "docs(design): sync implementation status with design.md

co-worked-with: KiMi 2.7 & OpenCode"
```

---

## Final Verification

Run the full local verification suite from `CLAUDE.md`:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run lint
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test
```

Expected: all pass.

If any step fails, fix it before the final commit.
