# Design Completion Implementation Plan

> **For Claude:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Close every remaining gap listed in `docs/design.md` "立即下一步" (lines 760-768) plus the `fetch-fixtures` stub, so the workspace fully satisfies the design contract.

**Architecture:** Five independent code modules + one verification run. Each module is TDD (failing test → implementation → green → commit). No module touches another's files, so order is flexible; we go highest-value first.

**Tech Stack:** Rust 1.94 workspace (`pdfreader-core/pdf/pdfreader-store/pdfreader-platform/pdfreader-cli/pdfreader-testkit`, `src-tauri`, `xtask`), React 19 + Vite 8 + Vitest + Playwright (new), PDFium 7763 (already fetched at `target/pdfium/`).

**Scope note (Android):** `design.md:651` + `CLAUDE.md` explicitly defer the Android spike until NDK/JRE are installed. `env.md` confirms both are missing. This plan does **not** attempt Android; it documents why and leaves `src-tauri/gen/android/` as the registered placeholder.

**Co-author line:** Every commit trailer includes `co-worked-with: GLM5.2 & OpenCode` per user instruction (overrides the default CLAUDE.md rule).

---

## Module 1 — Rotation-aware selection matrix in `hit_test_selection`

**Design ref:** `design.md:267-280, 767`.

**Problem:** `SessionRegistry::hit_test_selection` (`src-tauri/src/session.rs:482-532`) calls `viewport_rect_to_pdf` (`session.rs:547-560`) which (a) ignores `geometry.rotation`, (b) ignores `zoom`, (c) uses a proportional ratio. Rotated pages (90/180/270) hit-test wrong. Additionally, `pdfreader-core::geometry::viewport_to_pdf` hardcodes `page_left=0, page_top=0`, which is incorrect for 90/270 rotations — the rotated page would land in negative viewport space.

**Approach:**
1. In `crates/pdfreader-core/src/geometry.rs`, extend `viewport_to_pdf` to compute rotation-dependent `page_left`/`page_top` so the forward transform keeps the rotated page in the positive quadrant. Add `page_viewport_size(rotation, width_pt, height_pt, zoom) -> (vw, vh)` helper. Update existing tests + add forward-mapping sanity tests for each rotation (e.g. the four corners of the PDF page map to the four corners of the viewport rectangle).
2. In `src-tauri/src/session.rs`, replace `viewport_rect_to_pdf` with a function that: maps each UI viewport point to "matrix viewport space" (accounting for `viewport_width`/`viewport_height` CSS scaling), then calls core's `viewport_to_pdf` with the page's rotation. Delete the old helper.
3. Add a `rotated_page_pdf` fixture via `pdfreader-testkit::rotated_page_pdf` and a test that selects text on a 90°/180°/270° page and recovers the expected runs.

**Files:**
- Modify: `crates/pdfreader-core/src/geometry.rs` (signature + tests)
- Modify: `src-tauri/src/session.rs` (`hit_test_selection`, remove `viewport_rect_to_pdf`, add new tests)
- Read-only deps: `crates/pdfreader-testkit/src/lib.rs` (`rotated_page_pdf`), `crates/pdfreader-pdf/src/text.rs` (`TextRun`)

**Tests (TDD):**
- `geometry.rs`: `forward_maps_pdf_corners_to_viewport_corners` for 0/90/180/270.
- `session.rs`: `hit_test_selection_on_rotated_page_returns_text` for 90 and 270 (180 is symmetric).
- Run: `cargo test -p pdfreader-core geometry && PDFIUM_DYNAMIC_LIB_PATH=... cargo test -p pdfreader_desktop hit_test`

**Commit:** `feat(selection): rotation-aware viewport_to_pdf matrix in hit_test_selection`

---

## Module 2 — Golden image comparator in `verify-fixtures`

**Design ref:** `design.md:528-532, 584, 766`.

**Problem:** `pdfreader-testkit::golden::compare_images` exists and is tested, but `cargo xtask verify-fixtures` (`xtask/src/main.rs:102-172`) only does structural checks. No rendered page is ever compared against `fixtures/golden/`.

**Approach:**
1. Add `pdfreader-testkit` as a dev/normal dependency of `xtask` (it already depends on `pdfreader-pdf`? verify). Add `pdfreader-pdf` too if needed for rendering.
2. New module `xtask/src/golden.rs`: iterate `fixtures/pdfs/generated/*.pdf`, for each, render page 1 at scale 1.0 (via `pdfreader_pdf::Document`), compare against `fixtures/golden/<stem>_p1.png` using `testkit::golden::compare_images`. If the golden file is absent, optionally regenerate it (gate behind `--update-golden` flag, off by default — fail if missing). Skip gracefully when PDFium lib isn't available (print warning, don't fail) so `verify-fixtures` stays runnable in CI without PDFium — but DO compare when lib is present.
3. Wire into `verify_fixtures` after structural checks. Make `--fixture <name>` scope the golden comparison to a single PDF stem.

**Files:**
- Modify: `xtask/Cargo.toml` (add deps)
- Create: `xtask/src/golden.rs`
- Modify: `xtask/src/main.rs` (call golden check, thread `--update-golden`)
- Maybe add: `fixtures/golden/blank_pages_p1.png` etc. (regenerate via the flag)

**Tests (TDD):**
- `golden.rs` unit test: feed two identical PNGs → ok; feed divergent → err. (Already covered in testkit; here test the orchestration: a temp dir with one pdf + one golden compares clean.)
- Run: `cargo test -p xtask`, then `cargo xtask verify-fixtures` (with PDFium env) end-to-end.

**Commit:** `feat(xtask): wire golden image comparator into verify-fixtures`

---

## Module 3 — `fetch-fixtures` implementation

**Design ref:** `design.md:532, 586`.

**Problem:** `cargo xtask fetch-fixtures` (`xtask/src/main.rs:78`) prints a stub message and returns Ok. The design contract: "锁定的 URL + SHA256 清单 → 下载到受控 cache，再复制到 `fixtures/pdfs/third-party/`；SHA256 不匹配即删除并失败".

**Approach:**
1. Create `xtask/fixtures-lock.json`: a locked manifest of third-party fixture PDFs (URL, SHA256, filename, license). Seed it with 1-2 well-known public-domain PDFs (e.g. a small PDF from a stable GNU/W3C/Alice-in-Wonderland public-domain source) — or leave the list empty-but-valid if no network certainty; the mechanism is what matters. Prefer 1 real entry to prove the path.
2. Implement `fetch_fixtures(root)` in `xtask/src/main.rs`: read manifest, for each entry download via `ureq` to a cache under `target/fixture-cache/`, verify SHA256 (delete + error on mismatch), copy to `fixtures/pdfs/third-party/<filename>`, and ensure a `SOURCE.md` is present (generate from manifest fields if absent).
3. Mirror the `fetch-pdfium` SHA256-backfill pattern: if an entry's sha is `"TBD"`, compute and print it (for first-time locking).

**Files:**
- Create: `xtask/fixtures-lock.json`
- Modify: `xtask/src/main.rs` (replace stub, add `fetch_fixtures`)
- Modify: `xtask/Cargo.toml` if `sha2`/`ureq` not already deps (likely present via fetch-pdfium)

**Tests (TDD):**
- Unit test on the manifest parser: valid json parses; missing field errors; bad sha format errors.
- Unit test on `copy_with_source_md`: writes PDF + SOURCE.md.
- Network test gated behind `#[ignore]` (don't run in CI without network) OR a test that uses a `file://`-served local fixture to exercise the download+verify+copy path without network. Prefer the local-path approach for determinism.

**Commit:** `feat(xtask): implement fetch-fixtures with URL+SHA256 manifest`

---

## Module 4 — Playwright E2E suite

**Design ref:** `design.md:589-597, 765`.

**Problem:** `src-ui/e2e/` does not exist; no `@playwright/test` dep; no config. Design lists 6 key-path E2E scenarios.

**Approach:**
1. Add `@playwright/test` to `src-ui/package.json` devDependencies (pin per CLAUDE.md version table — check latest compatible; if not in table, pin to a current stable and note it). Add `e2e` script.
2. Create `src-ui/playwright.config.ts`: base URL `http://localhost:1420` (Tauri dev port), `webServer` that runs `pnpm dev` (Vite preview of the React shell — NOT the full Tauri runtime, since Playwright can't drive Tauri IPC). **Key decision:** the E2E tests run against the Vite-hosted React app with a **mock Tauri invoke layer** (`window.__TAURI_INTERNALS__` stub) so we test UI behavior without the Rust backend. This matches "UI 关键路径" intent and stays deterministic.
3. Create `src-ui/e2e/mocks.ts`: a mock invoke returning fixture-shaped data (outline, geometry, a rendered page PNG served from `fixtures/golden/`, text layer, settings). 
4. Create `src-ui/e2e/reader.spec.ts` with the 6 design scenarios: open PDF shows page 1; theme switch persists; two tabs isolated; outline click navigates + back returns; drag-select enables copy; fullscreen enter/exit preserves position.

**Files:**
- Modify: `src-ui/package.json` (dep + script)
- Create: `src-ui/playwright.config.ts`
- Create: `src-ui/e2e/mocks.ts`
- Create: `src-ui/e2e/reader.spec.ts`
- Modify: `CLAUDE.md` test-strategy table to register Playwright command + `src-ui/e2e/` (per "新增目录必须先登记")

**Tests:** The spec IS the test. Run: `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui exec playwright test`. (Browser install: `pnpm exec playwright install chromium` — document in CLAUDE.md.)

**Commit:** `test(ui): Playwright E2E suite for key reading paths`

---

## Module 5 — macOS end-to-end build verification

**Design ref:** `design.md:503-505, 764`.

**Problem:** `cargo xtask build --target macos` is orchestrated but has never been run end-to-end; design demands confirming `outputs/macos/pdfreader.app.tar.gz` is producible.

**Approach:**
1. Run `cargo xtask build --target macos --out outputs/macos` on this arm64 host (PDFium already fetched; `pdfium-lock.json` has the macos-arm64 sha).
2. Capture failures; fix forward (e.g. signing/notarization disabled per CLAUDE.md P0/P1; missing `tauri.conf.json` fields; pnpm env). Each fix is a small commit.
3. Verify the artifact: `tar -tzf outputs/macos/pdfreader.app.tar.gz` contains `pdfreader.app/Contents/MacOS/pdfreader` and `Contents/Frameworks/libpdfium.dylib`.
4. If the build genuinely cannot complete on this host (e.g. Tauri bundler needs Xcode CLI tools missing), record the exact blocker in a note appended to `env.md` and stop — do not fake success.

**Files:** likely `xtask/src/main.rs` / `src-tauri/tauri.conf.json` if fixes needed; `env.md` if blocked.

**Commit (only if code changes):** `fix(xtask): macOS end-to-end build` (or skip commit if it Just Works).

---

## Out of scope (documented)

- **Android spike:** `design.md:651`, `CLAUDE.md` "Android 环境状态", and `env.md` all confirm NDK + JRE are absent. `cargo tauri android init` cannot run. This is an environment prerequisite, not a code task. No change.
- **pdfreader-platform breadth:** design.md:199 lists paths/fullscreen/file-open as eventual crate responsibilities, but the current Tauri-native implementations (Tauri `getCurrentWindow().setFullscreen`, `StorePaths`, OS file dialogs) satisfy the product behavior; expanding the crate is a refactor without user-visible value. Deferred.
