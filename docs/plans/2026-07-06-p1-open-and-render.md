# P1 打开与渲染实施计划

> **For Claude:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** 按 design.md 的 P1 章节，让项目能打开 PDF 并渲染页面；CLI 提供 `pdfreader render`。

**Architecture:** 在 `crates/pdfreader-pdf` 内封装 `pdfium-render`，向上暴露与 PDFium 无关的 `Document`/`PageGeometry`/`RenderedPage` API；`pdfreader-cli` 调用该 API 实现 `render` 子命令；`xtask/pdfium-lock.json` 锁定 PDFium 二进制版本。

**Tech Stack:** Rust 1.94、`pdfium-render` 0.9.2、PDFium 7763 预编译二进制、`image` 0.25。

---

## 环境基线

- `pdfium-render` 版本：`0.9.2`（CLAUDE.md 基线表已锁定）。
- PDFium 二进制来源：`bblanchon/pdfium-binaries` release `7763`，无 V8。
- 本地运行/测试时，PDFium 动态库通过 `PDFIUM_DYNAMIC_LIB_PATH` 环境变量指定；测试不依赖网络下载。

## 模块切分

| 模块 | 目标 | 验证 |
| --- | --- | --- |
| M0 | 补全 P0 缺失的 Tauri 桌面壳 | `cargo check --workspace` 通过 |
| M1 | PDFium 版本锁定与依赖接入 | `cargo check -p pdfreader-pdf` 通过 |
| M2 | pdfreader-pdf 文档打开与页数查询 | `cargo test -p pdfreader-pdf` 通过 |
| M3 | 页面几何信息查询 | 单元测试通过 |
| M4 | 页面渲染为 PNG | 单元测试通过 |
| M5 | `pdfreader render` CLI | CLI 可渲染 fixture 到 PNG |
| M6 | 生成 fixture PDF 与渲染测试 | `cargo test --workspace` 通过 |

每个模块完成后跑相关测试，全部通过才 commit；commit message 用英文，并追加 `co-worked-with: kimi2.7 & Claude Code`。

## 通用约定

- `pdfium-render` 只允许出现在 `crates/pdfreader-pdf` 的依赖中。
- 不向 UI/Core/CLI 泄漏 `pdfium-render` 类型。
- 错误映射到 `pdfreader-core::Error`。
- Unix 换行、行末无空字符。

---

## M0：补全 P0 Tauri 桌面壳

**Files:**
- Create: `src-tauri/Cargo.toml`
- Create: `src-tauri/build.rs`
- Create: `src-tauri/tauri.conf.json`
- Create: `src-tauri/src/main.rs`
- Create: `src-tauri/src/lib.rs`
- Create: `src-tauri/capabilities/default.json`
- Modify: `Cargo.toml`（workspace members 加入 `src-tauri`）
- Modify: `src-ui/package.json`（加 `@tauri-apps/cli`、`@tauri-apps/api`、`tauri` script）
- Modify: `src-ui/vite.config.ts`（Tauri 端口约定）
- Modify: `src-tauri/gen/android/README.md`（若 M0 同时创建占位）

**Step 1：src-tauri/Cargo.toml**

```toml
[package]
name = "pdfreader-desktop"
version.workspace = true
description = "PDF Reader desktop shell"
edition.workspace = true
rust-version.workspace = true
license.workspace = true
repository.workspace = true

[build-dependencies]
tauri-build = { version = "=2.6.3", features = [] }

[dependencies]
tauri = { version = "=2.11.5", features = [] }

[lints]
workspace = true
```

**Step 2：src-tauri/build.rs**

```rust
fn main() {
    tauri_build::build();
}
```

**Step 3：src-tauri/tauri.conf.json**

```json
{
  "$schema": "https://schema.tauri.app/config/2",
  "productName": "pdfreader",
  "version": "0.1.0",
  "identifier": "com.pdfreader.app",
  "build": {
    "beforeDevCommand": "cd ../src-ui && COREPACK_INTEGRITY_KEYS=0 pnpm run dev",
    "beforeBuildCommand": "cd ../src-ui && COREPACK_INTEGRITY_KEYS=0 pnpm run build",
    "frontendDist": "../src-ui/dist",
    "devUrl": "http://localhost:5173"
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
    "targets": "all",
    "icon": []
  }
}
```

**Step 4：src-tauri/capabilities/default.json**

```json
{
  "$schema": "../gen/schemas/desktop-schema.json",
  "identifier": "default",
  "description": "Default capabilities",
  "windows": ["main"],
  "permissions": [
    "core:default"
  ]
}
```

**Step 5：src-tauri/src/lib.rs 与 main.rs**

`src/lib.rs`：

```rust
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
```

`src/main.rs`：

```rust
fn main() {
    pdfreader_desktop::run();
}
```

**Step 6：workspace 加入 src-tauri**

修改根 `Cargo.toml` 的 `members`，追加 `"src-tauri"`。

**Step 7：src-ui/package.json 加 Tauri 依赖与脚本**

追加 devDependency `"@tauri-apps/cli": "==2.11.4"`、dependency `"@tauri-apps/api": "==2.11.1"`，scripts 追加 `"tauri:dev": "tauri dev"`。

**Step 8：验证**

```bash
cargo check --workspace
```

Tauri 构建在本地完整跑需要 UI build，P1 先保证 `cargo check -p pdfreader-desktop` 通过。

**Step 9：commit**

```
feat(tauri): scaffold desktop shell

co-worked-with: kimi2.7 & Claude Code
```

---

## M1：PDFium 版本锁定与依赖接入

**Files:**
- Create: `xtask/pdfium-lock.json`
- Modify: `crates/pdfreader-pdf/Cargo.toml`
- Modify: `Cargo.lock`（由 cargo 生成）

**Step 1：创建 xtask/pdfium-lock.json**

记录 PDFium 7763 各平台下载 URL 与 SHA256（SHA256 待首次下载后回填，P1 先用占位值并记录获取方式）。

```json
{
  "version": "7763",
  "source": "bblanchon/pdfium-binaries",
  "license": "BSD-3-Clause",
  "notice_url": "https://github.com/bblanchon/pdfium-binaries/blob/master/LICENSE",
  "platforms": {
    "macos-arm64": {
      "url": "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F7763/pdfium-mac-arm64.tgz",
      "sha256": "TBD"
    },
    "macos-x64": {
      "url": "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F7763/pdfium-mac-x64.tgz",
      "sha256": "TBD"
    },
    "linux-x64": {
      "url": "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F7763/pdfium-linux-x64.tgz",
      "sha256": "TBD"
    },
    "android-arm64": {
      "url": "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F7763/pdfium-android-arm64.tgz",
      "sha256": "TBD"
    }
  }
}
```

**Step 2：pdfreader-pdf 加依赖**

```toml
[dependencies]
pdfreader-core = { path = "../pdfreader-core" }
pdfium-render = { version = "=0.9.2", features = ["image_025"] }
serde = { version = "=1.0.228", features = ["derive"] }

[dev-dependencies]
serde_json = "=1.0.150"
```

**Step 3：验证编译**

```bash
cargo check -p pdfreader-pdf
```

**Step 4：commit**

```
feat(pdf): lock pdfium version and wire pdfium-render dependency

co-worked-with: kimi2.7 & Claude Code
```

---

## M2：pdfreader-pdf 文档打开与页数查询

**Files:**
- Create: `crates/pdfreader-pdf/src/document.rs`
- Modify: `crates/pdfreader-pdf/src/lib.rs`
- Modify: `crates/pdfreader-pdf/src/error.rs`（若需要，否则复用 core error）

**Step 1：定义 Document 封装**

`document.rs`：

```rust
use pdfreader_core::{Error, Result, types::PageNumber};
use pdfium_render::prelude::*;
use std::path::Path;

pub struct Document {
    inner: PdfDocument,
}

impl Document {
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        let pdfium = pdfium_bind()?;
        let inner = pdfium
            .load_pdf_from_file(path.as_ref(), None)
            .map_err(|e| Error::PdfDamagedOrEncrypted {
                path: path.as_ref().display().to_string(),
                reason: e.to_string(),
            })?;
        Ok(Self { inner })
    }

    pub fn page_count(&self) -> usize {
        self.inner.pages().len()
    }
}

fn pdfium_bind() -> Result<Pdfium> {
    Pdfium::default()
        .map_err(|e| Error::FileOpenFailed {
            path: "pdfium library".to_string(),
            reason: e.to_string(),
            suggestion: "set PDFIUM_DYNAMIC_LIB_PATH to the directory containing libpdfium".to_string(),
        })
}
```

注意：`Pdfium::default()` 在当前目录或系统路径找 PDFium 动态库。测试时通过 `PDFIUM_DYNAMIC_LIB_PATH` 指定。

**Step 2：暴露模块**

`lib.rs`：

```rust
pub mod document;
pub mod geometry;
pub mod text;
```

**Step 3：测试**

在 `document.rs` 末尾写 `#[cfg(test)] mod tests`，测试 `Document::open` 对不存在的文件返回错误；后续 M6 用 fixture PDF 测试页数。

**Step 4：验证**

```bash
cargo test -p pdfreader-pdf
```

**Step 5：commit**

```
feat(pdf): open pdf document and query page count

co-worked-with: kimi2.7 & Claude Code
```

---

## M3：页面几何信息查询

**Files:**
- Modify: `crates/pdfreader-pdf/src/document.rs`
- Modify: `crates/pdfreader-pdf/src/geometry.rs`

**Step 1：Document 加 `page_geometry`**

```rust
use crate::geometry::PageGeometry;

impl Document {
    pub fn page_geometry(&self, page: PageNumber) -> Result<PageGeometry> {
        let index = page.get();
        let page = self.inner.pages().get(index).ok_or(Error::InvalidPageNumber(index))?;
        let size = page.size();
        Ok(PageGeometry {
            page,
            width_pt: size.width().value as f64,
            height_pt: size.height().value as f64,
            rotation: 0, // TODO: read actual page rotation in P2
        })
    }
}
```

**Step 2：PageGeometry 调整字段类型**

已有 `PageGeometry` 字段与 pdfium-render 兼容，保留。

**Step 3：测试**

后续 M6 用 fixture 验证。

**Step 4：验证**

```bash
cargo test -p pdfreader-pdf
```

**Step 5：commit**

```
feat(pdf): add page geometry query

co-worked-with: kimi2.7 & Claude Code
```

---

## M4：页面渲染为 PNG

**Files:**
- Create: `crates/pdfreader-pdf/src/render.rs`
- Modify: `crates/pdfreader-pdf/src/lib.rs`
- Modify: `crates/pdfreader-pdf/src/document.rs`

**Step 1：定义 RenderedPage**

`render.rs`：

```rust
use pdfreader_core::{Error, Result, types::PageNumber};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderedPage {
    pub page: PageNumber,
    pub scale: f64,
    pub width_px: u32,
    pub height_px: u32,
    pub png_bytes: Vec<u8>,
}
```

**Step 2：Document 加 `render_page`**

```rust
use crate::render::RenderedPage;
use pdfium_render::prelude::*;

impl Document {
    pub fn render_page(&self, page: PageNumber, scale: f64) -> Result<RenderedPage> {
        let index = page.get();
        let page = self.inner.pages().get(index).ok_or(Error::InvalidPageNumber(index))?;
        let config = PdfRenderConfig::new()
            .scale_page_by_factor(scale as f32);
        let bitmap = page
            .render_with_config(&config)
            .map_err(|e| Error::RenderFailed { page: index, reason: e.to_string() })?;
        let image = bitmap.as_image();
        let mut png_bytes = Vec::new();
        image
            .write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .map_err(|e| Error::RenderFailed { page: index, reason: e.to_string() })?;
        Ok(RenderedPage {
            page: PageNumber::new(index),
            scale,
            width_px: image.width(),
            height_px: image.height(),
            png_bytes,
        })
    }
}
```

**Step 3：暴露 render 模块**

`lib.rs`：

```rust
pub mod document;
pub mod geometry;
pub mod render;
pub mod text;
```

**Step 4：测试**

M6 用 fixture 验证 PNG 头。

**Step 5：验证**

```bash
cargo test -p pdfreader-pdf
```

**Step 6：commit**

```
feat(pdf): render page to png bytes

co-worked-with: kimi2.7 & Claude Code
```

---

## M5：pdfreader render CLI

**Files:**
- Modify: `crates/pdfreader-cli/Cargo.toml`
- Modify: `crates/pdfreader-cli/src/cli.rs`

**Step 1：pdfreader-cli 依赖 pdfreader-pdf**

```toml
[dependencies]
clap = { version = "=4.6.1", features = ["derive"] }
anyhow = "=1.0.103"
pdfreader-pdf = { path = "../pdfreader-pdf" }
```

**Step 2：实现 render handler**

```rust
use pdfreader_pdf::document::Document;
use pdfreader_core::types::PageNumber;

Some(Commands::Render { file, page, scale, out }) => {
    let doc = Document::open(&file)?;
    let page = page.unwrap_or(1);
    let scale = scale.unwrap_or(1.0);
    let rendered = doc.render_page(PageNumber::new(page.saturating_sub(1)), scale)?;
    let out = out.unwrap_or_else(|| PathBuf::from(format!("page-{}-scale-{}.png", page, scale)));
    std::fs::write(&out, &rendered.png_bytes)
        .map_err(|e| anyhow::anyhow!("failed to write {out:?}: {e}"))?;
    println!("rendered {}x{} to {}", rendered.width_px, rendered.height_px, out.display());
    Ok(())
}
```

注意：UI 展示页码 1-based，内部 0-based。

**Step 3：验证**

```bash
cargo build -p pdfreader-cli
PDFIUM_DYNAMIC_LIB_PATH=/path/to/pdfium/lib cargo run -p pdfreader-cli -- render fixtures/pdfs/generated/sample.pdf --page 1 --scale 1.0 --out /tmp/page1.png
```

**Step 4：commit**

```
feat(cli): implement render subcommand

co-worked-with: kimi2.7 & Claude Code
```

---

## M6：生成 fixture PDF 与渲染测试

**Files:**
- Create: `crates/pdfreader-pdf/tests/render_test.rs`
- Create: `fixtures/pdfs/generated/sample.pdf`（由测试生成或手工提交）
- Create: `fixtures/README.md`（若不存在）

**Step 1：生成 fixture PDF**

选择最小依赖方案：在 `pdfreader-pdf` 测试中使用 `pdfium-render` 创建一页包含 "Hello PDF" 文本的 PDF，写入临时目录。避免引入新 crate。

```rust
#[test]
fn generate_and_render_fixture() {
    let pdfium = Pdfium::default().unwrap();
    let mut document = pdfium.create_new_pdf().unwrap();
    let mut page = document
        .pages_mut()
        .create_page_at_start(PdfPagePaperSize::a4())
        .unwrap();
    // 添加文本对象
    // ...
    let bytes = document.save_to_bytes().unwrap();
    std::fs::write("fixtures/pdfs/generated/sample.pdf", bytes).unwrap();
}
```

如果 `pdfium-render` 创建文本对象 API 过于复杂，可改为手工编写最小 PDF 并提交到 `fixtures/pdfs/generated/sample.pdf`，测试仅验证能打开、页数为 1、渲染 PNG 头正确。

**Step 2：渲染测试**

```rust
#[test]
fn render_first_page_produces_png() {
    let doc = Document::open("fixtures/pdfs/generated/sample.pdf").unwrap();
    assert_eq!(doc.page_count(), 1);
    let rendered = doc.render_page(PageNumber::new(0), 1.0).unwrap();
    assert!(rendered.png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(rendered.width_px > 0);
    assert!(rendered.height_px > 0);
}
```

**Step 3：验证**

```bash
cargo test --workspace
```

**Step 4：commit**

```
test(fixtures): add generated sample pdf and render test

co-worked-with: kimi2.7 & Claude Code
```

---

## P1 收尾验证

执行：

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run lint
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test
```

全部通过后做一次总结 commit（如需要）。
