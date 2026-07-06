# PDF Reader 设计与实施计划

本文档以 [req.md](./req.md) 为唯一需求基线，仅引用该文件，不复制其原文内容；后续需求变化应先修改 `req.md`，再同步调整本文档。

## 设计资产约定

- `design.md`：系统设计、实施计划、验收策略和工程约束。
- `design-architecture.svg`：系统分层与模块关系图。
- `design-reading-flow.svg`：打开、阅读、选择、跳转、持久化的核心流程图。
- `design-roadmap.svg`：分阶段交付路线图。
- 所有设计图使用独立 SVG 文件，并在 Markdown 中引用；本文档不使用 ASCII art。

## 设计立场

目标不是做一个功能堆叠型阅读器，而是做一个跨 macOS、Linux、Android 的长期可维护 PDF Reader：启动快、翻页稳、文本选择准、跳转可回退、设置能按文档记住。用户感知优先级高于内部实现优雅度：阅读连续性、输入响应、复制准确性、全屏和多标签体验必须优先保证。

除非面向特定目标平台的原生适配层必须例外，系统尽量拆分为前端和后端：

- 后端实现语言首选 Rust，其次才考虑 C++/C；禁止使用 Java、Go。
- 前端实现语言首选 JavaScript。建议使用 TypeScript 作为工程化约束，但运行时和生态仍归入 JavaScript 技术栈。
- Android 只允许保留最薄的系统桥接层；业务逻辑、PDF 状态、设置模型、CLI 能力都必须沉到 Rust Core 和 JavaScript UI，不在平台壳里扩散。

![System architecture](./design-architecture.svg)

## 产品体验原则

1. 打开即读：应用启动后用户首先看到文件选择、最近文档或当前恢复的阅读状态，不出现营销页、说明页或复杂配置页。
2. 阅读不中断：缩放、跳转、返回、全屏、多 tab、复制文本都不能破坏当前位置；任何状态变化都应该可恢复。
3. 设置贴着文档走：字体、背景、主题、缩放等设置按 PDF 持久化，换文档时自动切换，不要求用户反复配置。
4. 目录优先于预览：需求明确不需要页面预览，因此导航资源投入目录树、页码跳转、内部链接回退栈。
5. 复杂性由系统承担：PDF 文本层、坐标变换、剪贴板、平台路径、渲染缓存由后端统一处理，前端只表达阅读意图和显示状态。

## 技术选型

### 总体架构

采用 `JavaScript UI + Rust Core + PDFium` 的结构：

- JavaScript UI：负责阅读器界面、标签页、目录树、主题切换、全屏入口、选择交互反馈。
- Rust Core：负责 PDF 文档模型、渲染调度、文本选择映射、链接跳转、返回栈、设置持久化、CLI。
- PDF Engine：优先使用 PDFium 的 C API 或成熟 Rust 绑定。PDFium 对文本提取、链接、目录、渲染支持完整，许可证和跨平台可控性优于 Poppler/MuPDF 的默认选择。
- App Shell：桌面优先 Tauri；Android 使用同一套前端和 Rust Core，通过移动端壳接入系统文件、剪贴板、全屏和安全存储。

对用户的影响：同一套阅读逻辑覆盖三个平台，功能一致性更强；PDF 引擎替换成本被限制在 Rust Core 内，后续不需要重写 UI。

### 为什么不使用纯浏览器 PDF.js

PDF.js 能快速实现基础阅读，但跨平台文件访问、每 PDF 设置持久化、原生命令行、稳定文本选择、内部链接回退、输出平台二进制等目标会把复杂性推到 UI 层。对这个项目，更合理的边界是让 JavaScript 做体验，Rust 做确定性能力。

保留 PDF.js 作为备选方案只适合一个场景：如果 PDFium 在 Android 打包体积或文本选择质量上出现不可接受问题，可为 Android 做平台特定渲染适配，但不能让 Web 层成为唯一 PDF 业务核心。

### 前后端边界

前端只维护可视状态：

- 当前 tab 列表、活动 tab、窗口布局。
- 目录树展开状态。
- 主题、背景、字体、缩放控制组件。
- 选择框、hover、loading、错误反馈。

后端维护业务真相：

- PDF 文件身份、指纹、元数据。
- 当前页、缩放、字体覆盖、背景、主题等 per-pdf 设置。
- 目录、链接、文本块、页面尺寸、渲染缓存。
- 跳转历史栈。
- 剪贴板写入和平台能力调用。

前端不直接解析 PDF，不直接写 `~/.pdfreader/`，不直接推断 PDF 坐标。这样可以避免不同平台 UI 行为不一致。

## 模块设计

### App Shell

职责：

- macOS、Linux、Android 的窗口生命周期。
- 文件打开、拖拽打开、最近文档入口。
- 全屏控制。
- 多 tab 容器。
- 调用 Rust Core 命令。
- 输出二进制构建产物到 `outputs/`。

建议目录：

| 目录 | 职责 |
| --- | --- |
| `src-ui/` | JavaScript/TypeScript 前端应用 |
| `src-core/` | Rust Core、CLI、PDF 模型、持久化 |
| `src-shell/` | Tauri 或平台壳配置 |
| `fixtures/` | 测试 PDF、字体、预期文本 |
| `outputs/` | macOS、Linux、Android 构建产物 |

如果项目后续引入新的目录，必须先在项目规范文档中定义职责、命名和清理策略，再放入代码。

### Rust Core

核心 crate 建议拆分：

| Crate | 职责 |
| --- | --- |
| `pdfreader-core` | 文档状态、设置模型、命令处理、错误类型 |
| `pdfreader-pdf` | PDFium 绑定封装、页面渲染、文本层、链接、目录 |
| `pdfreader-store` | `~/.pdfreader/` 持久化、索引、迁移 |
| `pdfreader-cli` | 命令行接口 |
| `pdfreader-platform` | 剪贴板、路径、全屏、文件打开等平台能力抽象 |

错误模型必须面向行动：

- 文件打不开：返回文件路径、系统错误、建议动作。
- PDF 损坏或加密：返回文档状态，不让 UI 崩溃。
- 渲染失败：按页失败，不关闭整个文档。
- 设置写入失败：阅读继续，界面提示设置未保存。

### JavaScript UI

建议使用 React 或 Solid，优先 TypeScript。页面结构：

- 主窗口：顶部紧凑工具栏、标签栏、阅读区域。
- 左侧导航：目录树，支持折叠，不显示页面预览。
- 阅读区域：虚拟化页面列表或单页连续滚动，按性能决定默认模式。
- 浮动状态：当前页、缩放、链接返回按钮、复制成功反馈。
- 设置面板：按当前 PDF 显示字体、背景、主题、缩放，修改后立即应用并异步保存。

控件原则：

- 缩放使用 `- / percentage / +` 或滑杆，不把用户带进复杂设置页。
- 主题使用分段控件：light、dark、system。
- 背景使用色板和自定义颜色入口。
- 字体选择优先列出系统字体和最近使用字体。
- 全屏、返回、复制等操作使用图标按钮并配 tooltip。

### PDF 渲染与文本选择

PDF 页面渲染输出位图或 GPU 可上传纹理；文本选择基于后端提供的文本块和字符坐标。

关键模型：

- `DocumentId`：由规范化路径、文件大小、mtime、内容 hash 组合生成。
- `PageId`：文档内页码，从 1 开始展示，内部可用 0-based。
- `PageGeometry`：PDF 坐标、视口坐标、缩放、旋转。
- `TextRun`：文本内容、字符范围、页面坐标。
- `SelectionRange`：起点页、起点字符、终点页、终点字符。

选择流程：

1. 前端发送鼠标或触控起止点。
2. Rust Core 根据页面几何映射到 PDF 坐标。
3. PDF 文本层命中字符范围。
4. Rust Core 返回高亮矩形和规范化文本。
5. 前端绘制高亮；复制时调用后端写剪贴板。

对用户的影响：复制出来的是真实文本，不是截图 OCR；跨页选择和缩放后的选择都保持准确。

![Reading flow](./design-reading-flow.svg)

### 目录与 PDF 内链接

目录：

- 启动加载文档元数据时提取 outline。
- 左侧目录树懒展开。
- 点击目录项跳转到目标页和位置。

PDF 内链接：

- 支持文档内 `GoTo` 链接。
- 支持 URI 链接时必须弹出安全确认或交给系统默认浏览器，并在 UI 上显示外部跳转意图。
- 每次目录跳转、内部链接跳转、页码跳转都入 `NavigationStack`。
- 返回按钮只在有历史时出现，避免无效控件。

### 多 Tab

每个 tab 对应一个 `DocumentSession`：

- 文件路径和 `DocumentId`。
- 当前页、缩放、主题、字体、背景。
- 渲染缓存句柄。
- 导航历史栈。
- 未保存状态。

Tab 关闭策略：

- 设置已异步保存，不需要确认。
- 文件不可访问或设置保存失败时，只提示问题，不阻塞关闭。
- 重新打开同一 PDF 时复用已有 tab 并切换过去，避免重复打开。

### 全屏

全屏不是单纯隐藏窗口边框，而是阅读模式：

- 隐藏常驻工具栏，只保留 hover 或快捷键唤起的轻量控制。
- 保留当前 tab 和阅读位置。
- Android 进入沉浸式模式，处理返回键：先退出全屏，再关闭文档或返回上一层。

### 设置持久化

桌面平台必须写入 `~/.pdfreader/`：

| 路径 | 内容 |
| --- | --- |
| `~/.pdfreader/config.json` | 全局默认设置、最近文档、schema 版本 |
| `~/.pdfreader/documents/{document_id}.json` | 每 PDF 设置 |
| `~/.pdfreader/cache/` | 可清理渲染缓存 |
| `~/.pdfreader/logs/` | 诊断日志，默认轮转 |

Android 没有可靠的 Unix home 语义，应通过 `StorageProvider` 抽象映射到应用私有目录中的 `.pdfreader/`。UI 和 Core 都只感知逻辑路径，避免平台分支泄漏。

设置 schema 示例只表达结构，不代表需求复制：

```json
{
  "schema_version": 1,
  "document_id": "sha256:...",
  "path_hint": "/books/example.pdf",
  "reading": {
    "page": 42,
    "zoom": 1.25,
    "theme": "dark",
    "background": "#111111",
    "font_family": "Inter"
  }
}
```

写入策略：

- 用户修改设置后立即更新内存状态。
- 500 ms debounce 后写入磁盘。
- 退出或 tab 关闭时 flush。
- 写入使用临时文件加原子 rename，避免损坏。

### 字体与颜色

字体：

- 默认使用系统 UI 字体。
- 用户可为阅读 UI 和可重排文本扩展分别设置字体。
- 对 PDF 原始页面渲染，不能强行替换 PDF 内嵌字体；自定义字体主要作用于 UI、目录、文本选择浮层和未来可重排模式。
- 如果需求后续要求替换 PDF 页面中的字体，需要明确为重新排版能力，不能假装是普通渲染设置。

背景与主题：

- `light`、`dark`、`system` 为基础主题。
- 页面背景支持纯色自定义。
- PDF 页面本身是有背景的，背景颜色主要影响页面外画布、透明 PDF 页面和阅读区域。若要反色或滤镜，需要单独设计可访问性模式。

## CLI 设计

所有用户可见功能必须有对应命令行接口，CLI 与 GUI 共享 Rust Core。

建议命令：

```bash
pdfreader open <file> [--page <n>] [--fullscreen]
pdfreader inspect <file> --outline
pdfreader inspect <file> --links --page <n>
pdfreader text <file> --page <n>
pdfreader copy <file> --page <n> --range <start:end>
pdfreader settings get <file>
pdfreader settings set <file> --zoom <value>
pdfreader settings set <file> --theme <light|dark|system>
pdfreader settings set <file> --background <hex>
pdfreader settings set <file> --font <family>
pdfreader render <file> --page <n> --scale <value> --out <png>
pdfreader build --target <macos|linux|android> --out outputs/
```

CLI 验收要求：

- 每个 GUI 设置动作都有等价 `settings set`。
- 目录、链接、文本提取可通过 `inspect` 或 `text` 验证。
- 渲染结果可通过 `render` 生成黄金图测试。
- 构建命令必须把产物放到 `outputs/`。

## 数据模型

### DocumentSession

```rust
struct DocumentSession {
    document_id: DocumentId,
    path: PathBuf,
    current_page: PageNumber,
    zoom: ZoomLevel,
    theme: Theme,
    background: Color,
    font_family: Option<String>,
    navigation: NavigationStack,
}
```

### NavigationStack

```rust
struct NavigationStack {
    back: Vec<Location>,
    current: Location,
}
```

跳转规则：

- 用户主动跳转前，当前 `Location` 入栈。
- 连续滚动不入栈，避免返回栈噪音。
- 点击返回后恢复页码、页内位置、缩放。

### DocumentSettings

```rust
struct DocumentSettings {
    schema_version: u32,
    document_id: DocumentId,
    reading: ReadingSettings,
    updated_at: DateTime<Utc>,
}
```

后续 schema 变更必须提供迁移函数和测试 fixture。

## 构建与发布

目标平台：

- macOS：`.app`、`.dmg` 或压缩包，输出到 `outputs/macos/`。
- Linux：AppImage、deb/rpm 或 tarball，输出到 `outputs/linux/`。
- Android：APK 或 AAB，输出到 `outputs/android/`。

构建规则：

- 禁止依赖 `git push` 触发部署。
- 发布命令必须是本地可复现命令。
- 所有产物进入 `outputs/`，构建过程中的临时文件不进入提交。
- 构建脚本不得硬编码密钥。

建议命令：

```bash
cargo xtask build --target macos --out outputs/macos
cargo xtask build --target linux --out outputs/linux
cargo xtask build --target android --out outputs/android
```

`xtask` 用 Rust 实现，避免 shell 脚本堆积平台逻辑。

## 测试策略

测试必须覆盖 CLI、Core、PDF 行为和 UI 关键路径。不能只基于人工推断判断完成。

### Rust Core 测试

- `cargo test -p pdfreader-core`
- `cargo test -p pdfreader-pdf`
- `cargo test -p pdfreader-store`
- `cargo test -p pdfreader-cli`

覆盖点：

- per-pdf 设置读写、迁移、原子写失败恢复。
- DocumentId 稳定性。
- 目录提取。
- PDF 内链接提取与跳转栈。
- 页面缩放和坐标转换。
- 文本选择范围到复制文本的映射。

### CLI 测试

使用 fixture PDF：

- `pdfreader inspect sample.pdf --outline` 输出稳定 JSON。
- `pdfreader text sample.pdf --page 1` 输出预期文本。
- `pdfreader settings set/get` 验证写入 `~/.pdfreader/` 的测试替身目录。
- `pdfreader render` 输出 PNG，并做尺寸和像素快照校验。

### UI 测试

建议使用 Playwright：

- 打开 PDF 后显示第一页。
- 切换 dark/light 后当前 PDF 设置持久化。
- 打开两个 tab 后状态互不污染。
- 点击目录跳转并可返回。
- 拖选文本后复制按钮可用。
- 全屏进入和退出后位置不丢失。

### 跨平台测试

- macOS：本机 smoke test、签名前后启动测试。
- Linux：容器或 VM 中验证依赖、字体发现、剪贴板。
- Android：模拟器验证打开文件、触控选择、返回键、沉浸式全屏。

## 性能目标

首版目标：

- 普通 PDF 打开到第一页可见小于 1.5 秒。
- 翻页操作 100 ms 内有可见反馈。
- 缩放时先显示低分辨率缓存，再替换高清渲染。
- 后台预渲染当前页前后各 1 到 2 页。
- 单文档缓存可按内存压力回收。

用户影响：大文档不会因为等待完整解析而卡住，移动端不会因为缓存过度导致系统杀进程。

## 安全与隐私

- 默认不上传 PDF，不引入远程解析。
- 最近文档只存本地路径和元数据。
- 外部 URI 链接必须清楚显示即将打开浏览器。
- Android 文件访问使用系统授权，不绕过沙箱。
- 日志不记录选中文本全文，除非用户显式开启诊断导出。

## 可访问性

- 支持键盘翻页、目录导航、返回跳转。
- 控件具备可读 label 和 tooltip。
- 主题和背景颜色要满足基本对比度。
- Android 支持系统字体缩放，但阅读页缩放和系统字体缩放要分离。

## 实施路线

![Implementation roadmap](./design-roadmap.svg)

### P0：工程骨架

目标：建立可跑、可测、可构建的最小项目。

交付：

- Rust workspace 和 JavaScript UI 工程。
- Tauri/移动端壳的最小启动。
- `pdfreader-cli` 输出版本号和 help。
- `outputs/` 构建目录规则。
- CI 或本地验证命令：format、lint、test、build。

验收：

- `cargo test --workspace` 通过。
- 前端 lint/test 通过。
- `pdfreader --help` 可运行。

### P1：打开与渲染

目标：能打开 PDF 并显示页面。

交付：

- PDFium 集成。
- 文件打开命令。
- 页面渲染 API。
- `pdfreader render` CLI。
- macOS/Linux 桌面打开 PDF。

验收：

- fixture PDF 第一页渲染黄金图通过。
- GUI 打开 PDF 显示第一页。
- 渲染失败不会导致应用退出。

### P2：目录、跳转、缩放

目标：阅读导航形成闭环。

交付：

- 目录提取与目录树 UI。
- PDF 内链接跳转。
- 返回栈。
- 页面缩放、字体缩放入口。
- `inspect --outline`、`inspect --links` CLI。

验收：

- 点击目录跳到目标页。
- 点击 PDF 内链接后返回按钮恢复原位置。
- 缩放不丢失当前页。

### P3：文本选择、复制、主题与持久化

目标：核心阅读体验可日常使用。

交付：

- 文本层坐标映射。
- 选择高亮。
- 复制到剪贴板。
- light/dark/system 和背景色。
- per-pdf 设置写入 `~/.pdfreader/`。
- `settings get/set`、`text`、`copy` CLI。

验收：

- 选中文本复制结果和 fixture 预期一致。
- 重开同一 PDF 自动恢复缩放、主题、背景、页码。
- 设置写入失败时 UI 有可行动反馈。

### P4：多 Tab、全屏、Android

目标：补齐跨平台产品形态。

交付：

- 多 tab 会话隔离。
- 全屏阅读模式。
- Android 构建、文件打开、触控选择。
- `cargo xtask build --target ... --out outputs/...`。

验收：

- 两个 PDF 同时打开，设置互不污染。
- 全屏退出后阅读位置不变。
- Android APK 在模拟器中完成打开、跳转、复制、设置恢复。
- macOS/Linux/Android 产物都进入 `outputs/`。

## 风险与应对

| 风险 | 影响 | 应对 |
| --- | --- | --- |
| PDFium 体积或 Android 集成复杂 | Android 包体和构建难度上升 | P1 结束前做 Android spike，失败时评估平台特定 renderer |
| PDF 文本选择坐标不稳定 | 复制体验差 | 早期建立含旋转、双栏、不同字体的 fixture |
| 自定义字体被误解为替换 PDF 内字体 | 用户预期偏差 | UI 文案区分阅读界面字体与 PDF 原始字体 |
| 多 tab 缓存占用过高 | 移动端卡顿或被杀 | 按 tab 活跃度限制页面缓存和纹理缓存 |
| per-pdf 设置路径跨平台差异 | Android 与桌面行为不一致 | 用 StorageProvider 抽象，测试中强制切换后端 |

## 立即下一步

1. 增加项目规范文件，明确目录职责、命令、测试和发布规则。
2. 初始化 Rust workspace、JavaScript UI 和最小 CLI。
3. 引入 PDFium spike，验证 macOS、Linux、Android 三个平台可构建。
4. 固化 fixture PDF 和黄金测试，先让渲染、目录、文本提取可被自动验证。
