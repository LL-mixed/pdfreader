# Align P0 Skeleton with design.md

> **For Claude:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Bring the current repository into compliance with `docs/design.md` and `CLAUDE.md` for the P0 engineering skeleton, fixing gaps in project structure, dependency versions, Tauri shell, and fixture/output directories.

**Architecture:** The repository already has the Rust workspace crates, xtask, and a Vite/React/TS UI. The missing pieces are the root `package.json`, the `src-tauri/` desktop shell with Android placeholder, the `fixtures/` and `outputs/` directories, and correct UI dependency versions/test setup. We add these in small, independently verifiable modules.

**Tech Stack:** Rust 1.94, Tauri 2.11, React 19, Vite 8, TypeScript 6, pnpm 11, Vitest 4, ESLint 10, clap 4, serde 1.

---

### Task 1: Remove unregistered `aflow/` directory and update `.gitignore`

**Files:**
- Delete: `aflow/big-flow.json`, `aflow/impl_loop.json` (directory becomes empty and removed)
- Modify: `.gitignore`

**Step 1: Remove unregistered directory**

`aflow/` is not listed in `CLAUDE.md` top-level directory registry and contains flow-tool state that should not be committed. Delete it.

**Step 2: Update `.gitignore`**

Add ignores for:
- `/outputs/*` (keep `!outputs/.gitkeep`)
- `/src-ui/node_modules`
- `/src-ui/dist`
- `/aflow/`
- `*.log`, `*.tsbuildinfo`
- Keep `/target` and `req.md` as before.

**Step 3: Verify**

```bash
git status --short
```

Expected: `aflow/` files shown as deleted; `.gitignore` modified.

**Step 4: Commit**

```bash
git add .gitignore
git rm -r aflow
git commit -m "chore: remove unregistered aflow/ state and update .gitignore

co-worked-with: KiMi 2.7 & OpenCode"
```

---

### Task 2: Create root `package.json` and align UI dependency versions

**Files:**
- Create: `package.json`
- Modify: `src-ui/package.json`
- Modify: `src-ui/pnpm-lock.yaml`

**Step 1: Create root `package.json`**

A root `package.json` is required by `CLAUDE.md` as the UI workspace and script entry. It should delegate to `src-ui`.

```json
{
  "name": "pdfreader-monorepo",
  "private": true,
  "version": "0.1.0",
  "packageManager": "pnpm@11.10.0",
  "scripts": {
    "dev": "pnpm --dir src-ui run dev",
    "build": "pnpm --dir src-ui run build",
    "lint": "pnpm --dir src-ui run lint",
    "typecheck": "pnpm --dir src-ui run typecheck",
    "test": "pnpm --dir src-ui run test",
    "tauri:dev": "pnpm --dir src-ui run tauri:dev"
  }
}
```

**Step 2: Align `src-ui/package.json` to `CLAUDE.md` version baseline**

Update to exact pinned versions:
- `eslint`: `==10.6.0`
- `@eslint/js`: `==10.6.0`
- `typescript-eslint`: choose a version compatible with ESLint 10 and TS 6, pin exactly (e.g. `==8.32.0` or the latest that works).
- Remove `jsdom` or keep it; if Vitest works with `jsdom`, keep `jsdom` and do not add `happy-dom`.
- Keep React 19.2.7, Vite 8.1.3, Vitest 4.1.9, TypeScript 6.0.3, @types/react 19.2.17, @types/react-dom 19.2.3.

**Step 3: Regenerate lockfile**

```bash
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui install
```

**Step 4: Verify**

```bash
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run lint
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run typecheck
```

Expected: both pass.

**Step 5: Commit**

```bash
git add package.json src-ui/package.json src-ui/pnpm-lock.yaml
git commit -m "chore: add root package.json and align UI deps to CLAUDE.md baseline

co-worked-with: KiMi 2.7 & OpenCode"
```

---

### Task 3: Fix UI test setup so `pnpm test` passes

**Files:**
- Modify: `src-ui/vite.config.ts`
- Create or restore: `src-ui/src/test-setup.ts`
- Modify: `src-ui/src/App.test.tsx` if needed

**Step 1: Choose a working test environment**

Use `jsdom` (already in devDependencies). Avoid `happy-dom` because the pinned version 15.11.7 fails to resolve `/src/App.test.tsx` with Vitest 4.1.9.

**Step 2: Restore `src-ui/src/test-setup.ts`**

```typescript
import "@testing-library/jest-dom";
```

**Step 3: Update `src-ui/vite.config.ts`**

```typescript
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  test: {
    environment: "jsdom",
    globals: true,
    setupFiles: ["./src/test-setup.ts"],
  },
});
```

**Step 4: Update `src-ui/src/App.test.tsx` to import matcher in setup file only**

Remove the inline `import "@testing-library/jest-dom";` since it is in `test-setup.ts`.

**Step 5: Verify**

```bash
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test
```

Expected: App test passes.

**Step 6: Commit**

```bash
git add src-ui/vite.config.ts src-ui/src/test-setup.ts src-ui/src/App.test.tsx
git commit -m "fix(ui): restore jsdom test setup and make pnpm test pass

co-worked-with: KiMi 2.7 & OpenCode"
```

---

### Task 4: Scaffold `src-tauri` desktop shell and Android placeholder

**Files:**
- Modify: `Cargo.toml`
- Create: `src-tauri/Cargo.toml`
- Create: `src-tauri/build.rs`
- Create: `src-tauri/tauri.conf.json`
- Create: `src-tauri/src/main.rs`
- Create: `src-tauri/src/lib.rs`
- Create: `src-tauri/capabilities/default.json`
- Create: `src-tauri/gen/android/README.md`
- Create: `src-tauri/gen/.gitkeep`
- Modify: `src-ui/package.json`

**Step 1: Add `src-tauri` to workspace**

```toml
members = [
    "crates/pdfreader-core",
    "crates/pdfreader-store",
    "crates/pdfreader-platform",
    "crates/pdfreader-pdf",
    "crates/pdfreader-cli",
    "xtask",
    "src-tauri",
]
```

**Step 2: Create `src-tauri/Cargo.toml`**

```toml
[package]
name = "pdfreader-tauri"
version.workspace = true
edition.workspace = true
rust-version.workspace = true
license.workspace = true
repository.workspace = true

[dependencies]
tauri = { version = "=2.11.5", features = [] }

[build-dependencies]
tauri-build = { version = "=2.6.3" }

[lints]
workspace = true
```

**Step 3: Create `src-tauri/build.rs`**

```rust
fn main() {
    tauri_build::build();
}
```

**Step 4: Create `src-tauri/tauri.conf.json`**

```json
{
  "productName": "pdfreader",
  "version": "0.1.0",
  "identifier": "com.pdfreader.app",
  "build": {
    "frontendDist": "../src-ui/dist",
    "devUrl": "http://localhost:5173",
    "beforeDevCommand": "COREPACK_INTEGRITY_KEYS=0 pnpm --dir ../src-ui run dev",
    "beforeBuildCommand": "COREPACK_INTEGRITY_KEYS=0 pnpm --dir ../src-ui run build"
  },
  "app": {
    "windows": [
      {
        "title": "pdfreader",
        "width": 1200,
        "height": 800,
        "resizable": true
      }
    ],
    "security": {
      "csp": null
    }
  },
  "bundle": {
    "active": true,
    "targets": ["app"],
    "icon": []
  }
}
```

**Step 5: Create `src-tauri/src/lib.rs`**

```rust
//! Tauri 2 desktop and mobile shell for pdfreader.

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
```

**Step 6: Create `src-tauri/src/main.rs`**

```rust
//! Desktop entry point for the Tauri shell.

fn main() {
    pdfreader_tauri::run();
}
```

**Step 7: Create `src-tauri/capabilities/default.json`**

```json
{
  "identifier": "default",
  "description": "Default capability for the pdfreader shell.",
  "windows": ["main"],
  "permissions": [
    "core:default"
  ]
}
```

**Step 8: Create Android placeholder**

`src-tauri/gen/android/README.md` explaining NDK/cmdline-tools/JRE are missing and `cargo tauri android init` must be run once the environment is ready.

`src-tauri/gen/.gitkeep` so the directory is tracked.

**Step 9: Update `src-ui/package.json` scripts**

Add:
```json
"tauri:dev": "tauri dev"
```

**Step 10: Verify**

```bash
cargo check -p pdfreader-tauri
cargo build -p pdfreader-tauri
```

Expected: builds successfully.

**Step 11: Commit**

```bash
git add Cargo.toml src-tauri src-ui/package.json src-ui/pnpm-lock.yaml
git commit -m "feat(tauri): scaffold Tauri 2 desktop shell and Android placeholder

co-worked-with: KiMi 2.7 & OpenCode"
```

---

### Task 5: Register `fixtures/` and `outputs/` directories

**Files:**
- Create: `fixtures/README.md`
- Create: `fixtures/pdfs/generated/.gitkeep`
- Create: `fixtures/pdfs/third-party/.gitkeep`
- Create: `fixtures/expected/.gitkeep`
- Create: `fixtures/golden/.gitkeep`
- Create: `outputs/.gitkeep`

**Step 1: Create directories and .gitkeep files**

**Step 2: Write `fixtures/README.md`**

Explain directory layout, that third-party PDFs must have a `SOURCE.md`, and that CI must not download unlocked fixtures.

**Step 3: Verify**

```bash
ls -R fixtures outputs
```

Expected: directories and `.gitkeep` files exist.

**Step 4: Commit**

```bash
git add fixtures outputs
git commit -m "chore: register fixtures and outputs directories

co-worked-with: KiMi 2.7 & OpenCode"
```

---

### Task 6: Final verification

**Step 1: Rust verification**

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
```

Expected: all pass.

**Step 2: UI verification**

```bash
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run lint
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run typecheck
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run build
```

Expected: all pass.

**Step 3: xtask and CLI smoke test**

```bash
cargo xtask --help
cargo run -p pdfreader-cli -- --help
cargo run -p pdfreader-cli -- --version
```

Expected: help/version output.

**Step 4: Summary commit if needed**

If any small fix is required, commit it; otherwise the final state is already committed module by module.

---

## Notes

- Do not add PDFium integration; that is P1.
- Do not implement actual CLI handlers beyond `--help`/`--version`; that is also P1+.
- Do not run `cargo tauri android init`; the environment lacks NDK/JRE.
- Every module must be committed with `co-worked-with: KiMi 2.7 & OpenCode` in the message body.
