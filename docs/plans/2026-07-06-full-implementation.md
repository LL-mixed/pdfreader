# PDF Reader 全量实现计划（P1-P4）

> **For Claude:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** 落地 `docs/design.md` 全部设计，使 pdfreader 成为可在 macOS/Linux 桌面打开、渲染、导航、选择、复制、持久化的 PDF 阅读器；Android 因本机缺 NDK/JRE 仅完成 Rust cdylib 与逻辑层，APK 构建留作环境就绪后的 spike。

**Architecture:** JavaScript UI (React+TS+Vite) + Rust Core (pdfreader-{core,pdf,store,platform,cli}) + PDFium (via pdfium-render) + Tauri 2 shell。前端只表达阅读意图，后端持有真相。每个模块独立可测、可提交。

**Tech Stack:** Rust 1.94、pdfium-render 0.9.2、tauri 2.11.5、clap 4.6、serde 1、React 19、Vite 8、vitest 4。

## 环境基线
- PDFium 二进制已由 `cargo xtask fetch-pdfium` 获取到 `target/pdfium/7763/lib/libpdfium.dylib`。
- 测试/运行需 `PDFIUM_DYNAMIC_LIB_PATH=<install_dir>` 指向含 dylib 的目录。xtask `fetch-pdfium` 已打印该路径。
- Android：NDK/JRE 缺失（见 CLAUDE.md），P4 仅做 Rust 层与逻辑，不构建 APK。

## 模块清单（按依赖顺序）

每个模块遵循 TDD：写失败测试 → 跑红 → 最小实现 → 跑绿 → fmt/clippy → commit。提交信息带 `Co-worked-with: GLM5.2 & OpenCode` trailer。

### 基础
- **M0**: 提交已暂存的 pdfium-render 依赖与 Cargo.lock。

### P1 — pdfreader-pdf（PDFium 集成）
- **M1**: fixtures PDF 生成器（Rust 测试工具，产出空白/多页/带目录/旋转/双栏样本）+ commit 一个基础样本 PDF 与 expected JSON。
- **M2**: `pdfreader-pdf::bindings` — Pdfium 初始化（绑定动态库）、`Document::open(path)`、页数、`PageGeometry`。单测用 fixture PDF。
- **M3**: `pdfreader-pdf::render` — 页面渲染为 RGBA bitmap / PNG bytes，返回 pixel size。
- **M4**: `pdfreader-pdf::outline` — 目录树提取。
- **M5**: `pdfreader-pdf::links` — 页内链接（GoTo/URI）提取。
- **M6**: `pdfreader-pdf::text` — 逐字符/逐行文本与 bbox 提取。

### P1 — CLI
- **M7**: `pdfreader render <file> --page --scale --out` + 黄金图尺寸测试。
- **M8**: `pdfreader inspect <file> --outline/--links` 稳定 JSON 输出 + expected 比对。
- **M9**: `pdfreader text <file> --page`。

### P1 — 桌面 GUI
- **M10**: Tauri commands：`open_document`、`get_page_geometry`、`render_page`（写 cache 文件，返回 asset 路径）；asset 协议映射 cache 根。
- **M11**: UI 打开 PDF、显示第一页（`asset://` 加载 cache PNG）。

### P2 — 导航
- **M12**: `pdfreader-core::navigation` NavigationStack（入栈/返回/连续滚动不入栈）。
- **M13**: `navigate_to`/`navigation_back` commands + outline tree UI + 返回按钮 + 缩放控件。

### P3 — 设置持久化与选择
- **M14**: `pdfreader-store` 原子读写 DocumentSettings（tmp+rename）、debounce 句柄、flush 失败注入测试。
- **M15**: `pdfreader settings get/set` CLI。
- **M16**: `hit_test_selection`（viewport→pdf 矩阵→字符范围→高亮矩形+文本）、`copy` CLI、clipboard platform。
- **M17**: UI 选择高亮、复制、主题/背景、per-pdf 设置持久化。

### P4 — 多 Tab 与全屏
- **M18**: DocumentSession registry（path/transient id 去重）+ 多 tab UI。
- **M19**: 全屏阅读模式（隐藏工具栏、保留位置）。
- **M20**: Android Rust cdylib 导出 + 文档说明 APK 构建阻塞（环境就绪后跑 `cargo tauri android init`）。

### xtask
- **M21**: `verify-fixtures`（SHA256/结构）+ `bench-open`（打开/首页渲染/文本层耗时）。

## 验证
每个模块后跑：
```
cargo fmt --all
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run lint   # 涉及 UI 时
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test    # 涉及 UI 时
```
