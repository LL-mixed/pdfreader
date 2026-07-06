# Full Implementation Master Plan (P1 剩余 → P4 桌面)

> **For Claude:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** 完成 `docs/design.md` 中 P1 剩余到 P4 桌面部分的全部设计;Android 部分(P1 spike、P4 APK)因 NDK/JRE 缺失延后,登记在风险章节。

**Architecture:** 沿用既有 workspace 切分:Rust Core(`pdfreader-core`)定义类型与错误;`pdfreader-pdf` 封装 `pdfium-render`,提供 Document/outline/link/text/render API;`pdfreader-store` 负责 `~/.pdfreader/` 持久化与原子写;`pdfreader-platform` 抽象剪贴板;`pdfreader-cli` 暴露所有用户能力;Tauri 桌面壳在 `src-tauri` 通过 `invoke_handler` 桥接 Rust Core,React UI 在 `src-ui`。

**Tech Stack:** Rust 1.94、`pdfium-render` 0.9.2、`pdf-writer`(testkit)、`clap` 4.6、Tauri 2.11、React 19 + TypeScript 6 + Vite 8。

---

## 关键工程决策(全局适用)

1. **`pdfium-render` 借用问题**:`PdfDocument<'a>` 借用自 `&'a Pdfium`,无法跨函数返回自带两者的 `Document`。采用「`Document` 持有 `Pdfium` + `path`,每个方法重新 `load_pdf_from_file`」的模式 —— 对 CLI 一次调用开销可接受;GUI 阶段(P4)在 Tauri State 里持有 app 级 `Pdfium`,document 通过 `Document<'a>` 借用。
2. **生命周期不外泄**:`pdfium-render` 类型只在 `pdfreader-pdf` 内出现;向上暴露 `Document`/`PageGeometry`/`TextRun`/`Outline`/`Link` 等与 PDFium 无关的接口。
3. **错误映射到 `pdfreader-core::Error`**:统一 `Error` enum,带行动建议。
4. **每个模块完成后必须**:`cargo fmt --all && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace` 全绿,然后 commit。
5. **commit message**:英文,简洁;末尾追加 `co-worked-with: GLM5.2 & OpenCode`。

---

## P1 剩余:打开与渲染

### M2-fix:修复 `pdfreader-pdf` 编译错误

**问题**:
- `PdfDocument` 需要生命周期参数 `PdfDocument<'a>`。
- 测试中 `b"\\x89PNG"` 是 7 字节字面量(`\` + `x89PNG`),不是 PNG magic bytes。
- `std::io::Write` 未使用。

**方案**:重写 `Document` 为「持有 `Pdfium` + `path`,方法内重新 load」模式。`render_page` 返回 `image::DynamicImage` 之外的 PNG bytes。

**验收**:`cargo check -p pdfreader-pdf` 通过;`cargo test -p pdfreader-pdf` 在无 PDFium 时跳过、有 PDFium 时通过。

### M3:页面几何查询

在 `pdfreader-pdf` 增加 `Document::page_geometry(page) -> PageGeometry`,读取 PDF 页宽高与 rotation。

**验收**:单元测试验证 `width_pt > 0`、`height_pt > 0`、`rotation ∈ {0,90,180,270}`。

### M5:`pdfreader render` CLI

`pdfreader-cli` 加依赖 `pdfreader-pdf`、`pdfreader-core`。实现 `Render { file, page, scale, out }` → 渲染并写 PNG。UI 页码 1-based,内部 0-based,通过 `PageNumber::get()` 转换。

**验收**:`cargo run -p pdfreader-cli -- render <fixture> --page 1 --scale 1.0 --out /tmp/p.png` 生成有效 PNG。

### M6:fixture 与渲染测试

`pdfreader-testkit` 已能生成 `single_page_text`、`blank_pages`。在 `pdfreader-pdf/src/document.rs` 内置测试,通过 `PDFIUM_DYNAMIC_LIB_PATH` 指向 `xtask fetch-pdfium` 下载的库;无 PDFium 时 `ensure_pdfium()` 让测试 panic 但不挂起(用 `#[ignore]` 或环境检测)。

**决策**:无 PDFium 时测试用 `#[ignore]` 标记,CI 显式提供 PDFium 时通过 `RUST_TEST_NOCAPTURE` 或环境变量触发。本地默认 `cargo test --workspace` 不依赖 PDFium 库存在。

**验收**:`cargo test --workspace` 全绿(忽略 PDFium 相关);设置 `PDFIUM_DYNAMIC_LIB_PATH` 后忽略的测试也通过。

### P1 收尾

更新 `docs/design.md` 第 665 行 P1 状态为「已完成(桌面部分);Android spike 延后」。

---

## P2:目录、跳转、缩放

### M1:outline 提取

`crates/pdfreader-pdf/src/outline.rs`:`OutlineNode { title, page, children }`,`Document::outline() -> Vec<OutlineNode>`。遍历 `pdfium-render` 的 `PdfDocument::bookmarks()`。

**验收**:testkit 生成带 outline 的 PDF(扩展 `single_page_text` 或新增 `with_outline`),测试提取出根节点 title 与目标页。

### M2:link annotation 提取

`crates/pdfreader-pdf/src/link.rs`:`Link { page, rect, target }`,`target` 为 `LinkTarget::Internal { page, x, y }` 或 `LinkTarget::Uri(String)`。`Document::links(page) -> Vec<Link>`。

**验收**:testkit 增加 `with_internal_link`;测试提取出链接 rect 与目标页。

### M3:NavigationStack

`crates/pdfreader-core/src/navigation.rs`:`NavigationStack { back: Vec<Location>, current: Location }`,`push(Location)`、`back() -> Option<Location>`。连续滚动不入栈(design.md 第 463 行)。

**验收**:单元测试覆盖 push/back/空栈。

### M4:inspect CLI

`pdfreader inspect <file> --outline` 输出 outline JSON;`--links --page N` 输出 link JSON。

**验收**:`assert_cmd` 集成测试验证 outline 输出格式。

### M5:testkit 扩展

为 P2 fixture 增加 `with_outline`、`with_internal_link` 生成器。

### P2 收尾

design.md P2 标记完成;全测试通过。

---

## P3:文本、复制、主题、持久化

### M1:TextRun 提取

`crates/pdfreader-pdf/src/text.rs` 已定义 `TextRun`。在 `Document` 增加 `text_layer(page) -> Vec<TextRun>`,遍历 `pdfium-render` 的 `PdfPageText::all()` 提取字符 bbox。

**验收**:对 `single_page_text("Hello PDF")` 提取的文本包含 "Hello PDF"。

### M2:命中测试

`Document::hit_test_selection(anchor, focus) -> SelectionResult { rects, text }`。后端统一坐标矩阵,UI 只发 `ViewportPoint`。

**验收**:对单页文本固定 anchor/focus 返回正确文本。

### M3:platform 剪贴板

`pdfreader-platform::Clipboard` trait 已存在 + `StubClipboard`。增加 macOS/Linux 实现的占位(实际剪贴板用 `arboard` 或 Tauri plugin);CLI 用 stub。

### M4:store 原子写 + 迁移

`crates/pdfreader-store/src/settings.rs`:`SettingsStore::load(id)`、`save(id, settings)` 用「写临时文件 + rename」原子写入。提供 schema 迁移函数(从 v0/v1 升级)。失败注入测试。

**验收**:测试覆盖写入、读取、迁移、原子写失败(用 `tempfile` + 权限模拟)。

### M5:CLI text/copy/settings

- `pdfreader text <file> --page N` 输出文本
- `pdfreader copy <file> --page N --range start:end` 复制
- `pdfreader settings get <file>` / `settings set` 修改 `~/.pdfreader/`(通过 `PDFREADER_HOME` 替身)

**验收**:`assert_cmd` 测试 + store 替身目录。

### P3 收尾

design.md P3 标记完成。

---

## P4 桌面:多 Tab、全屏、UI、xtask

### M1:Tauri command 桥接

`src-tauri` 增加 `tauri::State<AppState>` 持有 app 级 `Pdfium` 与 `SessionRegistry`。注册 commands:`open_document`、`render_page`、`get_outline`、`get_page_geometry`、`get_text_layer`、`settings_get`、`settings_set`、`navigate_to`、`navigation_back`、`close_document`。渲染 cache 写入 `~/.pdfreader/cache/`,返回 `asset://` 路径(用 `tauri-plugin-fs` 或自定义协议)。

### M2-M6:UI 组件

React UI 实现:工具栏、Tab 栏、阅读区域(显示 `asset://` PNG)、目录树、设置面板、全屏模式、文本选择高亮。状态管理用 React context + reducer。

### M7:xtask build/verify-fixtures

`xtask build --target macos --out outputs/macos`:调用 `cargo tauri build`、复制 `libpdfium.dylib`、打包 `.app.tar.gz`。`verify-fixtures`:检查 `fixtures/` 下 SHA256 与预期 JSON。

### Android(延后)

P1 Android spike 与 P4 APK 需要 NDK + JRE;当前 `env.md` 记录缺失。本计划不实现,留待环境补齐。

---

## 风险与降级

| 风险 | 降级方案 |
| --- | --- |
| `pdfium-render` outline/link API 不完整 | 在 `pdfreader-pdf` 内补 FFI |
| Tauri `asset://` 协议在桌面不稳定 | 用自定义 `tauri://localhost/cache` 或 `convertFileSrc` |
| UI 实现工作量超出单次会话 | 优先 IPC + 阅读区域,Tab/全屏用最小可运行实现 |
| 本地无 PDFium 库 | 渲染相关测试 `#[ignore]`,core/store/cli(非 render)测试全绿 |

---

## 立即下一步

按顺序执行 P1-M2-fix → M3 → M5 → M6 → P1 收尾 → P2 → P3 → P4。每个模块独立 commit。
