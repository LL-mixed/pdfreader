# PDF Reader 设计与实施计划

本文档以 [req.md](../req.md) 为唯一需求基线，仅引用该文件，不复制其原文内容；后续需求变化应先修改 `req.md`，再同步调整本文档。

## 设计资产约定

- `design.md`：系统设计、实施计划、验收策略和工程约束。
- `design-architecture.svg`：系统分层与模块关系图。
- `design-requirement-map.svg`：需求到体验、后端、CLI、测试的覆盖关系图。
- `design-reading-flow.svg`：打开、阅读、选择、跳转、持久化的核心流程图。
- `design-macos-open-render-fix.svg`：macOS 打开 PDF 后不渲染缺陷的诊断与修复闭环图。
- `design-roadmap.svg`：分阶段交付路线图。
- `design-implementation-loop.svg`：需求、设计、实现、验证和提交的详细实施闭环图。
- 所有设计图使用独立 SVG 文件，并在 Markdown 中引用；本文档不使用 ASCII art。

## 项目规范约束

P0 的第一项产物必须是仓库根目录的 `CLAUDE.md`。在 `CLAUDE.md` 合并前，只允许修改需求、设计和评审文档，不允许创建工程代码、引入新目录或初始化依赖。

`CLAUDE.md` 必含章节：

- 目录职责与命名：列出所有顶层目录、crate、UI 包和生成目录的职责。
- 开发命令：列出 format、lint、test、build、run、clean 的本地命令。
- 测试策略：说明每类测试的命令、fixture 位置和通过标准。
- 构建与发布：说明 `cargo xtask build --target ... --out outputs/...` 的产物形态和签名边界。
- 清理策略：说明 `outputs/`、缓存、日志、临时下载的保留与删除规则。
- 代码约束：Unix 换行、行末无空字符、密钥不入库、禁止用 shell 脚本堆积平台逻辑。

执行规则：AI 或人要新增目录、命令、构建产物或持久化文件时，必须先修改 `CLAUDE.md` 的对应章节，再提交实际变更；测试或 review 发现未登记目录时，应视为工程约束失败。

P0 启动决策：

- UI 框架固定为 React + TypeScript + Vite；不再在 React/Solid 之间摇摆。
- 前端包管理器固定为 pnpm；`package.json`、lockfile、CI 和 `CLAUDE.md` 命令必须一致。
- Tauri 使用 2.x 当前稳定线；P0 创建工程时必须在 `CLAUDE.md`、`Cargo.lock` 和 `pnpm-lock.yaml` 中记录 `tauri` crate、`@tauri-apps/cli`、`@tauri-apps/api` 的确切版本，禁止使用宽松版本范围。版本号以 P0 初始化当天 registry 可用的稳定版本为准，设计文档不硬编码会过期的补丁号。

## 设计立场

PDF Reader 支持 macOS、Linux、Windows 和 Android，重点是快速启动、稳定翻页、精确选择文本、跳转可回退以及按文档恢复设置。阅读连续性、输入响应、复制准确性、全屏和多标签体验优先。

本文档采用“资深全栈设计师”的工作边界：先定义用户完成阅读任务时必须感知到的状态，再定义前端交互、后端能力、CLI 验证和测试门禁。技术选型服务于体验闭环，不为框架完整性牺牲打开速度、错误反馈和可验证性。

除非面向 Android、iOS 等特定目标平台的原生适配层必须例外，系统尽量拆分为前端和后端：

- 后端实现语言首选 Rust，其次才考虑 C++/C；禁止使用 Java、Go。
- 前端实现语言首选 JavaScript。建议使用 TypeScript 作为工程化约束，但运行时和生态仍归入 JavaScript 技术栈。
- Android 只允许保留最薄的系统桥接层；业务逻辑、PDF 状态、设置模型、CLI 能力都必须沉到 Rust Core 和 JavaScript UI，不在平台壳里扩散。

![System architecture](./design-architecture.svg)

## 设计决策摘要

本设计基于 [req.md](../req.md) 的目标与约束做最短可验证路径选择：先保证 macOS 主路径真实可用，再把相同 Core 能力扩展到 Linux 和 Android。每个决策都以用户完成阅读任务为准，而不是以框架能力完整为准。

| 主题 | 决策 | 为什么 | 对用户的影响 |
| --- | --- | --- | --- |
| 产品形态 | 桌面优先、移动兼容，不做浏览器 SaaS | 需求要求本地二进制、per-pdf 本地持久化和系统剪贴板 | 文件不离开本机，打开和复制路径更直接 |
| 架构边界 | JavaScript 前端 + Rust 后端 + 薄平台壳 | 阅读交互变化快，PDF、存储、CLI 需要确定性和跨平台复用 | 三个平台功能一致，问题可通过 CLI 复现 |
| PDF 引擎 | PDFium 封装在 `pdfreader-pdf` 内 | outline、link、文本层、渲染能力覆盖完整，封装后可替换 | 渲染和选择更稳定，后续替换引擎不影响 UI |
| 验证顺序 | CLI 先证明 Core，GUI 再证明体验，产物最后证明交付 | 避免 UI 看似有反应但底层能力不可复现 | 缺陷定位更快，用户路径更少静默失败 |
| Android 策略 | Tauri Android 优先，失败后只替换壳 | 保留 JavaScript UI 和 Rust Core，降低重写成本 | Android 功能不会变成单独产品分支 |
| 设置模型 | `TransientDocumentId` 快速恢复，`StableDocumentId` 后台升级 | 首屏不能等全文件 hash，但同内容迁移也要支持 | 打开快，重命名或移动文件后仍尽量恢复设置 |
| 图形资产 | 独立 SVG 文件引用，不在 Markdown 内画 ASCII 图 | 设计图可被单独预览、版本比较和替换 | 文档更清晰，复杂流程不会变成难读文本块 |

## 需求覆盖索引

本节只建立 [req.md](../req.md) 中需求条目的设计映射，不复制需求原文。编号 `F1` 到 `F9` 对应 `req.md` 的目标功能条目，`P1` 到 `P3` 对应目标平台，`B1` 对应构建输出，`V1` 对应 macOS 验证出口，`BUG1` 对应 `req.md` 中记录的当前 macOS 打开后不渲染问题。

![Requirement coverage](./design-requirement-map.svg)

| 需求索引 | 用户体验归属 | 后端归属 | CLI 归属 | 测试归属 |
| --- | --- | --- | --- | --- |
| `F1` | 设置面板中的字体族与 UI 字号控制 | `DocumentSettings.font_family`、`ui_font_scale`、系统字体发现 | `settings set --font`、`settings set --ui-font-scale` | store 读写、UI 设置持久化、字体 fallback fixture |
| `F2` | 主题分段控件、背景色板、自定义颜色入口 | `Theme`、`Color`、per-pdf 设置迁移 | `settings set --theme`、`settings set --background` | 主题切换 E2E、透明背景 PDF 渲染验证 |
| `F3` | 左侧目录树，不做缩略图预览 | outline 提取、懒加载目录节点 | `inspect --outline` | outline JSON 黄金测试、目录跳转 E2E |
| `F4` | 拖选高亮、复制按钮、复制成功反馈 | 文本层、坐标矩阵、剪贴板平台适配 | `text`、`copy` | 文本抽取、跨页选择、剪贴板替身测试 |
| `F5` | 标签栏、全屏阅读模式、恢复阅读位置 | `SessionRegistry`、全屏平台能力、关闭 flush | `open --fullscreen` | 多 session 隔离、全屏状态、关闭恢复 E2E |
| `F6` | PDF 内链接热区、返回按钮 | link annotation、`NavigationStack`、URI 安全策略 | `inspect --links` | GoTo/URI fixture、返回栈单元测试 |
| `F7` | 重开同一 PDF 自动恢复设置 | `~/.pdfreader/` store、`DocumentId`、schema migration | `settings get/set` | 原子写、迁移、同内容不同路径恢复测试 |
| `F8` | 页面缩放与 UI 字体缩放分离 | page scale、render cache key、text hit-test scale | `render --scale`、`settings set --zoom` | 缩放渲染、坐标命中、设置恢复测试 |
| `F9` | 选区旁加入生词本并展示中文释义 | 全局 vocabulary store、macOS Translation helper | `vocab add/lookup/list/remove` | 规范化/原子写单测、快捷键与 tooltip E2E、macOS 系统翻译 smoke |
| `P1` | macOS 主体验和验证基线 | Tauri desktop、PDFium dylib、系统剪贴板 | 全部 CLI 在 macOS 可运行 | 多页 PDF 打开与渲染冒烟测试、macOS 安装包冒烟测试 |
| `P2` | Linux 桌面产物 | AppImage、PDFium so、Linux 剪贴板 | 全部 CLI 在 Linux runner 可运行 | Linux fixture suite、包内依赖检查 |
| `P3` | Android 移动阅读体验 | Tauri/Plan B 壳、Rust cdylib、PDFium so、私有存储 | 非 Android 本机 CLI；核心能力由 Rust tests 覆盖 | APK smoke、触控选择、返回键、沉浸式全屏 |
| `B1` | 用户拿到对应平台可运行产物 | `xtask build` 统一编排 | `cargo xtask build --target ... --out ...` | 产物路径、NOTICE、动态库存在性检查 |
| `V1` | 用真实 PDF 逐项验收 macOS 主路径 | 打开、解析、渲染、导航、选择、持久化链路 | CLI 先验，GUI 再验 | `fixtures` + 指定真实文件 smoke checklist |
| `BUG1` | 打开对话框选中 PDF 后必须进入可见状态：加载中、第一页、或可行动错误 | Tauri open dialog 到 `open_document`、session registry、cache protocol、render event 全链路可观测 | `render`、`inspect`、`text` 先验证同一文件 Core 能力 | macOS GUI smoke、IPC mock E2E、真实文件回归 |

覆盖规则：

- 每个功能需求必须同时具备 UI 入口、Rust Core 能力、CLI 能力和测试出口；缺任一项不得标记完成。
- Android 只在平台壳、文件访问、剪贴板、全屏、存储映射上允许平台差异；文档状态、设置、PDF 解析、导航和文本选择模型不得 fork。
- 如果后续需求改动，只允许先更新 `req.md`，再更新本索引、相关设计段落、SVG 和测试计划。

## 产品体验原则

1. 打开即读：应用启动后用户首先看到文件选择、最近文档或当前恢复的阅读状态，不出现营销页、说明页或复杂配置页。
2. 阅读不中断：缩放、跳转、返回、全屏、多 tab、复制文本都不能破坏当前位置；任何状态变化都应该可恢复。
3. 设置贴着文档走：字体、背景、主题、缩放等设置按 PDF 持久化，换文档时自动切换，不要求用户反复配置。
4. 目录优先于预览：需求明确不需要页面预览，因此导航资源投入目录树、页码跳转、内部链接回退栈。
5. 复杂性由系统承担：PDF 文本层、坐标变换、剪贴板、平台路径、渲染缓存由后端统一处理，前端只表达阅读意图和显示状态。
6. 打开失败必须可解释：用户选择文件后，界面不能静默；每一步至少落到加载中、第一页可见、或带下一步行动的错误。

## 技术选型

### 总体架构

采用 `JavaScript UI + Rust Core + PDFium` 的结构：

- JavaScript UI：负责阅读器界面、标签页、目录树、主题切换、全屏入口、选择交互反馈。
- Rust Core：负责 PDF 文档模型、渲染调度、文本选择映射、链接跳转、返回栈、设置持久化、CLI。
- PDF Engine：使用 `pdfium-render` 作为首选 Rust 绑定，底层绑定 PDFium C API。PDFium 对文本提取、链接、目录、渲染支持完整，许可证和跨平台可控性优于 Poppler/MuPDF 的默认选择。
- App Shell：桌面优先 Tauri；Android 使用同一套前端和 Rust Core，通过移动端壳接入系统文件、剪贴板、全屏和安全存储。

对用户的影响：同一套阅读逻辑覆盖三个平台，功能一致性更强；PDF 引擎替换成本被限制在 Rust Core 内，后续不需要重写 UI。

### PDFium 选型与链接策略

首选方案：

- Rust 绑定：`pdfium-render`，封装在 `crates/pdfreader-pdf` 内，UI 和 Core 不直接依赖第三方 PDF API。
- 二进制来源：P0/P1 使用 `bblanchon/pdfium-binaries` 的无 V8 预编译包固定版本；进入发布前评估是否自建 PDFium 以锁定供应链和裁剪体积。
- 版本锁定：在 `xtask/pdfium-lock.json` 记录 PDFium 版本、下载 URL、SHA256、目标平台、许可证 NOTICE 输入文件；本地开发通过 `cargo xtask fetch-pdfium` 下载并校验主机平台 PDFium 二进制，输出 `PDFIUM_DYNAMIC_LIB_PATH` 供测试与构建使用。
- P1 必须验证 `pdfium-render` 是否能提供 outline、link annotation、逐字符 bounding box 和页面旋转信息。若绑定层能力不足，只允许在 `pdfreader-pdf` 内补 PDFium FFI；UI、Core 和 CLI 仍只能依赖本项目封装的接口。

三平台链接策略：

| 平台 | 首选链接方式 | 目标 ABI | 打包位置 |
| --- | --- | --- | --- |
| macOS | 动态链接 `libpdfium.dylib`，`xtask` 复制到 `.app/Contents/Frameworks/` | universal 或 `aarch64` + `x86_64` 分产物 | `outputs/macos/pdfreader.app.tar.gz` |
| Linux | 动态加载 `libpdfium.so` | `x86_64-unknown-linux-gnu` | AppImage 的 Tauri 资源目录 |
| Windows | 动态加载 `pdfium.dll` | `x86_64-pc-windows-msvc` | NSIS 安装到应用可执行文件旁 |
| Android | 动态链接 `libpdfium.so` | 首版只承诺 `arm64-v8a`，模拟器可加 `x86_64` | `src-tauri/gen/android/app/src/main/jniLibs/<abi>/` |

`pdfium-render` 只在 `pdfreader-pdf` 内出现。若 P1 spike 发现 Android 动态链接失败，可以保留 Rust 文档模型和 CLI，替换 Android 的渲染适配层，但不能让 UI 直接调用平台 PDF SDK。

### Android 可行性与 Plan B

Tauri 2 是首选壳，因为它的项目结构天然支持 JavaScript 前端、Rust 后端和移动端入口；移动端插件可用 Kotlin/Java 承接系统能力，并通过 JNI 调用 Rust `cdylib`。这能满足“Android 只有薄桥接层”的目标，但 PDFium `.so` 打包、JNI 初始化顺序和包体积必须在 P1 spike 中验证，不能等到 P4 才发现失败。

P1 Android spike 通过标准：

- `cargo tauri android build --debug` 能生成 APK，并包含 `arm64-v8a/libpdfium.so` 与应用 Rust `cdylib`。
- Android 模拟器或真机能打开 fixture PDF、通过首版 cache asset 传输链路渲染第一页、提取第一页文本。
- Android WebView 必须能加载 Rust Core 生成的受控 cache 图片资源。首选 `asset://`；若 Tauri Android 不支持该协议，P1 只能在 Shell 层补等价的自定义协议或 WebView asset loader，把应用私有 cache 映射成只读图片资源。若仍失败，允许临时使用 channel 回传当前可见页字节并生成 object URL，但该方案必须记录为性能风险，不得退回 base64，也不得让 UI 直接解析 PDF。
- APK debug 包体积小于 80 MB；若超过，必须记录 PDFium 裁剪或拆 ABI 方案。
- 首屏渲染不因 PDFium 初始化超过 3 秒；失败时 UI 显示可行动错误。

失败判定：任一通过标准在两次独立构建后仍失败，即视为 Tauri Android 路径高风险。Plan B 为 `Capacitor + Android native shell + Rust cdylib/JNI`；保留 JavaScript UI 和 Rust Core，替换 Tauri 移动壳。Flutter 或纯 Kotlin 不作为首选 Plan B，因为会把 UI 重写成本扩大到整个产品。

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
- 当前页、页面缩放、UI 字体、UI 字体缩放、背景、主题等 per-pdf 设置。
- 目录、链接、文本块、页面尺寸、渲染缓存。
- 跳转历史栈。
- 剪贴板写入和平台能力调用。

前端不直接解析 PDF，不直接写 `~/.pdfreader/`，不直接推断 PDF 坐标。这样可以避免不同平台 UI 行为不一致。

### IPC 契约

桌面和 Android 统一使用 Tauri command/event/channel：

- 普通请求使用 `invoke`：打开文档、获取目录、获取页面几何、获取文本层、跳转、设置读写。
- 大数据首版固定为文件句柄：渲染位图不走 base64；后端写入受控 cache 文件。桌面端前端拿 Tauri 自定义协议 `cache://localhost/<relative-cache-path>` 显示，authority 必须使用 Tauri macOS/Linux 约定的 `localhost`；Android 可使用 `asset://` 或 Shell 提供的等价只读本地资源协议。channel 流式二进制只作为 Android 协议不可用时的 P1 临时降级和后续性能优化，不作为桌面首选路径。
- 后端状态变化使用 event：渲染完成、渲染失败、设置保存结果、导航栈变化、文档元数据变化。

渲染 cache 规则：

- `render_page` 返回不泄露本地绝对路径的 cache asset URL、pixel size、page、scale、content_revision。
- cache 文件只由 Rust Core 创建、复用和回收；前端不得持久化 asset path。
- 文档关闭、内存压力或 `cargo xtask clean` 可删除 cache；UI 必须能在 asset 失效后重新请求渲染。
- Android 若使用自定义协议或 WebView asset loader，映射范围只能是 Rust Core 声明的 cache 根目录，禁止暴露任意本地文件路径。

首版 command 清单：

| Command | 输入 | 输出 |
| --- | --- | --- |
| `open_document` | path, optional page | `DocumentSessionSnapshot` |
| `close_document` | document_id | `CloseDocumentResult` |
| `get_outline` | document_id | outline tree JSON |
| `get_page_geometry` | document_id, page | `PageGeometry` |
| `render_page` | document_id, page, scale | cache asset path + pixel size |
| `get_text_layer` | document_id, page | `TextRun[]` |
| `hit_test_selection` | document_id, anchor, focus | highlight rects + normalized text |
| `get_links` | document_id, page | `LinkAnnotation[]` |
| `copy_text` | document_id, text | `()` |
| `open_external_url` | url | `()` |
| `navigate_to` | document_id, location | updated session snapshot |
| `navigation_back` | document_id | updated session snapshot |
| `settings_get` | document_id | `DocumentSettings` |
| `settings_set` | document_id, patch | updated settings |
| `list_recent` | — | recent documents array |
| `list_fonts` | — | curated font families array |
| `vocabulary_list` | — | `VocabularyEntry[]` |
| `vocabulary_lookup` | text | optional `VocabularyEntry` |
| `vocabulary_add` | text | translated and persisted `VocabularyEntry` |
| `vocabulary_remove` | text | optional removed `VocabularyEntry` |

首版 event 清单：

| Event | 触发时机 | UI 行为 |
| --- | --- | --- |
| `document:rendered` | 页面渲染成功 | 替换占位或低清缓存 |
| `document:render_failed` | 单页渲染失败 | 显示页内错误，不关闭文档 |
| `document:navigation_changed` | 跳转栈变化 | 更新返回按钮显隐 |
| `settings:saved` | 设置落盘成功 | 清除保存中状态 |
| `settings:save_failed` | 设置落盘失败 | 提示继续阅读但设置未保存 |
| `document:identity_changed` | 后台稳定内容 ID 计算完成 | 重新索引 tab 和设置，不打断阅读 |
| `vocabulary-add-shortcut` | macOS Edit 菜单或 `Command+Option+V` | 将当前 PDF 选区翻译并加入全局生词本 |

关闭语义：

- `close_document` 必须先把当前阅读位置和 `DocumentSettings` 同步 flush 到 store，再返回 `CloseDocumentResult`；设置文件很小，不能为了关闭动画牺牲恢复可靠性。
- 前端在调用 `close_document` 之前必须先取消尚未触发的 settings debounce，并把最新的 UI 状态同步推送到后端，避免 500 ms  debounce 窗口内关闭 tab 导致设置丢失。
- 渲染 cache 回收不阻塞 `close_document`，只需要进入后台清理队列。
- 若 flush 失败，后端返回 recoverable warning 并保留待重试的内存快照；UI 可以关闭 tab，但必须提示“设置未保存，正在后台重试”并监听 `settings:saved` 或 `settings:save_failed`；成功保存后 UI 应清除警告。窗口退出时必须再次同步 flush，失败则写诊断日志。

### macOS 打开后不渲染缺陷闭环

`req.md` 记录的当前缺陷必须按产品阻断级别处理：用户通过 macOS open 对话框选择 PDF 后没有任何效果，这比渲染失败更严重，因为系统没有告诉用户正在发生什么，也没有给出下一步行动。

![macOS open render fix](./design-macos-open-render-fix.svg)

用户体验标准：

- 选择文件后 100 ms 内进入 tab loading 状态，显示文件名和当前阶段。
- 1.5 秒内显示第一页、低清占位页或明确的可行动错误。
- 如果路径、PDFium、cache protocol、IPC event 任一环节失败，错误必须落到当前 tab，不允许静默留在空白页。
- 重复选择已打开文件时切换到已有 tab，并保留阅读位置。

诊断顺序必须从后端到前端，不能先改 UI 猜测原因：

1. 用 `pdfreader inspect <file> --outline`、`pdfreader text <file> --page 1`、`pdfreader render <file> --page 1 --scale 1.0 --out <png>` 证明同一 PDF 在 Rust Core 中可打开、可解析、可渲染。
2. 在 Tauri command 边界验证 `open_document` 收到的路径、返回的 `DocumentSessionSnapshot`、第一页 `render_page` 返回的 cache asset path 和 pixel size。
3. 验证 cache protocol 只暴露受控 cache 根目录，且前端 `<img>` 或 canvas 能加载返回的 asset URL。
4. 验证 UI 状态机：`Idle -> Opening -> Rendering -> Ready` 或 `Idle -> Opening -> Failed`，不存在“已选择文件但没有状态变化”的路径。
5. 用 macOS GUI smoke 打开 `req.md` 指定真实 PDF，记录命令输出或测试结果。

实现边界：

- 后端负责路径规范化、session 创建、PDFium 错误、渲染缓存和事件发出。
- 前端负责打开入口、loading/error/ready 状态、tab 切换和错误行动按钮。
- CLI 负责在没有 GUI 的情况下复现 Core 能力，不能作为 GUI 成功的替代证明。
- 测试必须覆盖正常打开、渲染失败、asset 加载失败、重复打开四类路径。当前 `src-ui/e2e/reader.spec.ts` 第 1 项覆盖正常打开，第 3 项覆盖重复打开，第 9、10 项分别覆盖 `render_page` 失败与 cache asset 加载失败。

完成标准：

- 自动化测试包含一个 IPC mock E2E：open dialog 返回路径后，UI 必须显示 loading，再显示第一页或错误。
- Rust 测试覆盖 `open_document -> render_page` 的 session 生命周期。
- macOS smoke 使用真实文件完成打开和首屏渲染，结果写入验证记录或提交说明。
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features -- -D warnings`、`cargo test --workspace`、`COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run lint`、`COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test` 全部通过后，才能声明缺陷关闭。

## 模块设计

### App Shell

职责：

- macOS、Linux、Android 的窗口生命周期。
- 文件打开、拖拽打开、最近文档入口。
- 全屏控制。
- 多 tab 容器。
- 调用 Rust Core 命令。
- 输出二进制构建产物到 `outputs/`。

顶层目录必须与 Tauri 和 Cargo workspace 对齐：

| 目录 | 职责 |
| --- | --- |
| `CLAUDE.md` | 项目规范，P0 第一项产物 |
| `Cargo.toml` | Rust workspace 根配置 |
| `package.json` | UI workspace 和脚本入口 |
| `src-ui/` | JavaScript/TypeScript 前端应用 |
| `src-tauri/` | Tauri shell；包含 `tauri.conf.json`、capabilities、desktop main、mobile entry、生成的 Android 工程 |
| `crates/pdfreader-core/` | 文档状态、设置模型、命令处理、错误类型 |
| `crates/pdfreader-pdf/` | PDFium 绑定封装、页面渲染、文本层、链接、目录 |
| `crates/pdfreader-store/` | `~/.pdfreader/` 持久化、索引、迁移 |
| `crates/pdfreader-cli/` | 命令行接口 |
| `crates/pdfreader-platform/` | 剪贴板、路径、全屏、文件打开等平台能力抽象 |
| `xtask/` | Rust 实现的下载、构建、打包、清理和验证任务 |
| `fixtures/` | 测试 PDF、字体、预期文本、预期结构化输出 |
| `outputs/` | macOS、Linux、Android 构建产物 |

如果项目后续引入新的目录，必须先在项目规范文档中定义职责、命名和清理策略，再放入代码。

### Rust Core

核心 crate 拆分：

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

首版使用 React + TypeScript + Vite。选择 React 的原因是生态成熟、Tauri 示例和测试资料更多，能降低 P0/P1 的跨端不确定性；Solid 可以作为未来性能优化候选，但不进入首版脚手架。页面结构：

- 桌面主窗口：Windows 保留系统标题栏，Menu 固定在标签栏右侧，与文档标签同排。没有打开文档时仍显示 Menu，标签溢出时只有标签可横向滚动。macOS 的 Menu 位于窗口标题栏，Linux 保留顶部菜单。桌面菜单在按钮下方展开，展开时焦点移入菜单，关闭时回到按钮。
- Android 主窗口：阅读区域铺满屏幕，左下角保留半透明圆形菜单按钮；打开文件、切换/关闭文档、翻页、缩放、目录和设置集中在展开菜单中，不常驻菜单栏、标签栏或工具栏。按钮与展开菜单避让安全区域，菜单支持当前文档主题，导入的文档显示文件名。
- 左侧导航：目录树，支持折叠，不显示页面预览。
- 阅读区域：虚拟化页面列表或单页连续滚动，按性能决定默认模式。切换文档时保留各自的页内滚动位置。
- 浮动状态：当前页、缩放、链接返回按钮、复制成功反馈。底部阅读浮动条使用 60% 不透明的主题背景与轻度背景模糊，文字和可用按钮保持清晰。
- 设置面板：按当前 PDF 显示字体、UI 字体缩放、背景、主题、页面缩放，修改后立即应用并异步保存。

控件原则：

- 缩放使用 `- / percentage / +` 或滑杆，不把用户带进复杂设置页。
- 字体缩放是独立的 UI 字体比例控制，影响工具栏、目录、页码、浮层、设置面板和未来可重排文本；不改变 PDF 原始页面中已经嵌入的字体大小。
- 主题使用分段控件：light、dark、system。
- 背景使用色板和自定义颜色入口。
- 字体选择优先列出系统字体和最近使用字体。
- 全屏、返回、复制等操作使用图标按钮并配 tooltip。

### PDF 渲染与文本选择

PDF 页面渲染输出位图或 GPU 可上传纹理；文本选择基于后端提供的文本块和字符坐标。

关键模型：

- `DocumentId`：首次打开使用规范化路径、文件大小、mtime 生成临时 ID；后台懒计算内容 hash，完成后升级为稳定 ID 并迁移设置文件。
- `PageId`：文档内页码，从 1 开始展示，内部可用 0-based。
- `PageGeometry`：PDF 坐标、视口坐标、缩放、旋转。
- `TextRun`：文本内容、字符范围、页面坐标。
- `SelectionRange`：起点页、起点字符、终点页、终点字符。

DocumentId 策略：

- `TransientDocumentId = sha256(normalized_path + size + mtime)`，同步生成，用于 1.5 秒首屏目标。
- `StableDocumentId = sha256(file_content)`，后台低优先级计算，不阻塞第一页渲染。
- 稳定 ID 完成后，`pdfreader-store` 将临时设置文件原子迁移到稳定 ID；若已有稳定设置，以 `updated_at` 新者为准。
- `config.json` 记录已解析的临时 ID 和稳定 ID，重开同一文件时直接读取已迁移的设置。旧配置中的最近文件在首次重开时补齐映射。
- 文件路径变化但内容 hash 相同，应恢复同一 PDF 设置；内容 hash 尚未完成时允许先用临时设置。

坐标系约定：

- PDF 坐标：以页面左下角为原点，单位为 PDF point。
- Viewport 坐标：以页面可视矩形左上角为原点，单位为 CSS pixel。前端提交 `ViewportPoint` 时，`viewport_width`/`viewport_height` 必须取页面元素实际渲染后的 CSS 边界尺寸，避免 CSS 缩放或高 DPI 导致命中偏差。
- Bitmap 坐标：以渲染位图左上角为原点，单位为 device pixel。
- `device_pixel_ratio` 只参与 viewport 到 bitmap 的渲染缩放，不进入文本命中模型。

矩阵规则：

```text
viewport_to_pdf = inverse(page_transform)
page_transform = translate(page_left, page_top)
  * scale(zoom)
  * rotate(page_rotation)
  * flip_y(page_height)
```

实现时不允许在 UI 中手写坐标换算。前端只提交 `ViewportPoint { page, x, y, zoom, viewport_size }`，后端返回 PDF 坐标、字符范围和高亮矩形。旋转页面必须通过同一矩阵处理，禁止为 90/180/270 度散落 if 分支。

选择流程：

1. 前端发送鼠标或触控起止点。
2. Rust Core 根据页面几何映射到 PDF 坐标。
3. PDF 文本层命中字符范围。
4. Rust Core 返回高亮矩形和规范化文本。
5. 前端绘制高亮；复制时调用后端写剪贴板。

跨页选择状态机：

- `Idle`：无选择。
- `Anchored`：按下或长按后记录 anchor 页和坐标。
- `Extending`：移动过程中按页面顺序计算 anchor 到 focus 的规范化范围。
- `Committed`：松开后固定 `SelectionRange`，显示复制入口。
- `Cancelled`：Esc、点击空白或文档切换时清理选择。

跨页范围按文档页码排序，反向拖动只影响 anchor/focus，不影响最终复制文本顺序。跨页复制必须保留段落换行，但不能插入页面页眉、页脚或不可见文本，具体规则由 fixture 固化。

对用户的影响：复制出来的是真实文本，不是截图 OCR；跨页选择和缩放后的选择都保持准确。

### 生词本与中文释义

- 当前 PDF 选区变化后，UI 调用 `vocabulary_lookup`；命中时在选区旁展示原文和
  中文释义，未命中时提供加入入口与 `Command+Option+V` 提示。
- 词条跨 PDF 共享，匹配键统一忽略大小写、连续空白和选区两端标点；规范化只在
  Rust store 中实现，UI 不复制规则。
- macOS 自动翻译由 Swift helper 调用 Apple Translation framework，Rust 通过
  stdin/stdout JSON 子进程协议桥接，选中文本不得出现在进程参数或日志中。
- 直接 `TranslationSession` 路径要求 macOS 26+ 且语言包已安装；不满足时返回
  带下一步建议的 typed error，CLI 仍可用 `--translation` 手工写入。
- framework 调用不得阻塞 WebView/Tauri 主线程，15 秒超时后必须结束 helper 并
  保留当前选区，允许用户重试。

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
- 当前页、页面缩放、主题、字体、UI 字体缩放、背景。
- 渲染缓存句柄。
- 导航历史栈。
- 未保存状态。

Tab 关闭策略：

- 设置已异步保存，不需要确认。
- 文件不可访问或设置保存失败时，只提示问题，不阻塞关闭。
- 重新打开同一 PDF 时复用已有 tab 并切换过去，避免重复打开。

Tab 去重规则：

- `open_document` 同步生成 `TransientDocumentId` 前，先按规范化绝对路径查找已打开 tab；命中则直接切换。
- 未命中路径时，使用 `TransientDocumentId = sha256(normalized_path + size + mtime)` 查找；命中则直接切换。
- 后台 `StableDocumentId = sha256(file_content)` 完成后，后端发送 `document:identity_changed`，session registry 同时维护 stable id 索引。
- 若 stable id 与另一个已打开 tab 相同，未来打开同一内容必须复用 stable id 对应的活动 tab；已经产生的重复 tab 只有在尚未发生用户交互时才自动合并，否则保留用户当前阅读上下文，并在关闭任一 tab 时按 `updated_at` 合并设置。
- 对用户的影响：同一路径重复双击不会开出多个 tab；重命名或复制后的同内容 PDF 也会在稳定 ID 完成后被识别，但不会突然关闭用户正在阅读的 tab。

### 全屏

全屏采用沉浸式阅读布局：

- 隐藏常驻工具栏，只保留 hover 或快捷键唤起的轻量控制。
- 保留当前 tab 和阅读位置。
- Android 默认进入沉浸式模式，隐藏系统状态栏和导航栏，允许从边缘滑动临时唤出系统栏；从系统文件选择器或其他应用返回后恢复沉浸式模式。应用操作通过左下角浮动菜单完成，关闭菜单保留阅读位置。

### 设置持久化

桌面平台必须写入 `~/.pdfreader/`：

| 路径 | 内容 |
| --- | --- |
| `~/.pdfreader/config.json` | 全局默认设置、最近文档、schema 版本 |
| `~/.pdfreader/documents/{document_id}.json` | 每 PDF 设置 |
| `~/.pdfreader/cache/` | 可清理渲染缓存 |
| `~/.pdfreader/logs/` | 诊断日志，单文件 5 MB，最多 5 份轮转，保留 14 天 |
| `~/.pdfreader/vocabulary.json` | 全局生词本 schema、原文、规范化键、中文释义与语言元数据 |

Android 没有可靠的 Unix home 语义，应通过 `StorageProvider` 抽象映射到应用私有目录中的 `.pdfreader/`。首版使用 `getFilesDir()` 下的私有目录保存设置、索引和日志；`getExternalFilesDir()` 只用于用户主动导出的诊断包。UI 和 Core 都只感知逻辑路径，避免平台分支泄漏。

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
    "font_family": "Inter",
    "ui_font_scale": 1.0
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
- 用户可为阅读 UI、目录、页码、浮层、设置面板和未来可重排文本扩展设置字体。
- 用户可为上述 UI 文本设置独立 `ui_font_scale`，默认 `1.0`，首版建议范围 `0.85` 到 `1.30`；该值按 PDF 持久化，并与页面 zoom 分离。
- 对 PDF 原始页面渲染，不能强行替换 PDF 内嵌字体；首版不承诺“把 PDF 页面里的字体改成用户指定字体”。
- PDF 缺失字体时允许通过 PDFium/平台字体回退提升可读性，但这属于兼容性处理，不是用户可控的字体替换功能。
- 如果需求后续要求替换 PDF 页面中的字体，需要明确为重新排版或辅助阅读模式，单独设计文本抽取、分页、版式丢失提示和复制一致性。

背景与主题：

- `light`、`dark`、`system` 为基础主题。
- 页面背景支持纯色自定义。
- PDF 页面未绘制的纸面（包括页边距）直接使用所选背景色。对于 PDF 内绘制的页面底色，渲染器会识别矢量底色或以位图主色推断纸面。
- 自定义颜色入口必须校验为合法 `#RRGGBB` 格式；非法值不写入设置，且 UI 不应因此崩溃。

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
pdfreader settings set <file> --ui-font-scale <value>
pdfreader render <file> --page <n> --scale <value> --out <png>
pdfreader recent
pdfreader fonts
pdfreader vocab add <text> [--translation <text>]
pdfreader vocab lookup <text>
pdfreader vocab list
pdfreader vocab remove <text>
```

CLI 验收要求：

- 每个 GUI 设置动作都有等价 `settings set`。
- 目录、链接、文本提取可通过 `inspect` 或 `text` 验证；最近文档和字体列表可通过 `recent` 和 `fonts` 验证。
- 渲染结果可通过 `render` 生成黄金图测试。
- `pdfreader` CLI 只覆盖最终用户和自动化测试可见的阅读能力；发布构建不放进产品 CLI，统一由 `cargo xtask build --target <macos|linux|android> --out outputs/...` 执行，避免实现两套构建逻辑。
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
    ui_font_scale: FontScale,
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
struct ReadingSettings {
    page: PageNumber,
    zoom: ZoomLevel,
    theme: Theme,
    background: Color,
    font_family: Option<String>,
    ui_font_scale: FontScale,
}

struct DocumentSettings {
    schema_version: u32,
    document_id: DocumentId,
    reading: ReadingSettings,
    updated_at: DateTime<Utc>,
}
```

后续 schema 变更必须提供迁移函数和测试 fixture。

### CloseDocumentResult

```rust
struct CloseDocumentResult {
    settings_flushed: bool,
    warning: Option<CloseWarning>,
}
```

`settings_flushed = false` 只能表示 recoverable store 写入失败，不能吞掉错误；UI 必须显示后台重试状态，测试必须覆盖失败注入。

### VocabularyBook

```rust
struct VocabularyBook {
    schema_version: u32,
    entries: BTreeMap<String, VocabularyEntry>,
}

struct VocabularyEntry {
    term: String,
    normalized_term: String,
    translation: String,
    source_language: String,
    target_language: String,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}
```

词库写入使用 sibling temp file、`fsync`、atomic rename；读取损坏文件时不得用空词库
覆盖原文件。

## 构建与发布

首版固定产物：

- macOS：`pdfreader.app.tar.gz`，包含 `.app`（内含 `libpdfium.dylib`、`pdfreader-translation-helper` 与 `NOTICE`）与单独输出的 `NOTICE` 文件，输出到 `outputs/macos/`。
- Linux x64：`pdfreader.AppImage`，包含 `libpdfium.so` 和 `NOTICE`，输出到 `outputs/linux/`。
- Windows x64：`pdfreader-x64-setup.exe`（NSIS），包含 `pdfium.dll` 和 `NOTICE`，输出到 `outputs/windows/`。
- Android：`pdfreader-arm64-v8a-debug.apk`，输出到 `outputs/android/`；发布签名和 AAB 延后到明确商店发布需求后再设计。

构建规则：

- 禁止依赖 `git push` 触发部署。
- 发布命令必须是本地可复现命令。
- 所有产物进入 `outputs/`，构建过程中的临时文件不进入提交。
- 构建脚本不得硬编码密钥。

建议命令：

```bash
cargo xtask build --target macos --out outputs/macos
cargo xtask build --target linux --out outputs/linux
cargo xtask build --target windows --out outputs/windows
cargo xtask build --target android --out outputs/android
```

`xtask` 用 Rust 实现，避免 shell 脚本堆积平台逻辑。

`xtask` 子命令契约：

| 子命令 | 输入 | 输出/副作用 | 验收 |
| --- | --- | --- | --- |
| `fetch-pdfium` | 读取 `xtask/pdfium-lock.json` | 下载并校验主机平台 PDFium 二进制，输出 `PDFIUM_DYNAMIC_LIB_PATH` | SHA256 不匹配即失败；支持 `TBD` 回填但不得进入 CI |
| `build` | `--target <macos|linux|windows|android> --out <dir>` | 目标平台产物和 NOTICE 文件 | 产物只写入指定 `outputs/...`，失败返回非 0 |
| `verify-fixtures` | 可选 `--fixture <name>` | fixture 结构、SHA256、预期 JSON、黄金图阈值报告 | 任一 fixture 缺来源或预期不匹配即失败 |
| `fetch-fixtures` | 读取 `xtask/fixtures-lock.json`（URL + SHA256 清单） | 下载到受控 cache，再复制到 `fixtures/pdfs/third-party/` | SHA256 不匹配即删除并失败；`TBD` 回填不得提交 |
| `bench-open` | `--fixture <path> --runs <n>` | 打开、解析第一页、渲染第一页、文本层提取耗时 JSON | 默认至少 5 次，报告中位数和原始样本 |
| `clean` | 读取 `outputs/`、缓存目录 | 删除 `outputs/*`（保留 `.gitkeep`）、`target/render-cache` 与 `~/.pdfreader/cache/` | 受控目录按规则清理，不删除锁文件或源码 |

本地完整验证命令：

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
cargo xtask verify-fixtures
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run lint
COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test
cargo xtask build --target macos --out outputs/macos
```

Linux 和 Windows 桌面包在对应的 x64 主机或 runner 构建。项目使用 Ubuntu 22.04 构建 AppImage，以保留对较旧 glibc 的兼容性。AppImage 依赖宿主机的 `libwayland-client.so.0`，让系统 EGL 驱动与同一套 Wayland 客户端库配合。两种桌面包都从 Tauri 资源目录发现 PDFium。Windows 与 Android 的 WebView 通过 `http://cache.localhost/` 读取渲染图，Windows 的文件名使用可落盘的文档 ID 表示。Android 按 Android 构建说明执行。本地缺少目标平台依赖时，必须在验证记录中说明未执行原因，不能推断通过。

## 测试策略

测试必须覆盖 CLI、Core、PDF 行为和 UI 关键路径。不能只基于人工推断判断完成。

### Rust Core 测试

- `cargo test -p pdfreader-core`
- `cargo test -p pdfreader-pdf`
- `cargo test -p pdfreader-store`
- `cargo test -p pdfreader-cli`

覆盖点：

- per-pdf 设置读写、迁移、`ui_font_scale`、原子写失败恢复和关闭时 flush 失败注入。
- DocumentId 稳定性。
- 目录提取。
- PDF 内链接提取与跳转栈。
- 页面缩放和坐标转换。
- 文本选择范围到复制文本的映射。

### CLI 测试

使用 fixture PDF：

- `pdfreader inspect sample.pdf --outline` 输出稳定 JSON。
- `pdfreader text sample.pdf --page 1` 输出预期文本。
- `pdfreader settings set/get` 验证写入 `~/.pdfreader/` 的测试替身目录，包括 `zoom`、`font_family`、`ui_font_scale`、`theme`、`background`。
- `pdfreader render` 输出 PNG，并做尺寸和像素快照校验。
- `pdfreader vocab add/lookup/list/remove` 在替身 home 中验证全局词库；手工释义路径
  保持测试确定性，macOS helper 单独做系统翻译 smoke。

### Fixture 管理

fixture 必须可追溯、体积可控、license 清楚：

- `fixtures/pdfs/generated/`：项目自造 PDF，优先用 Rust 测试工具生成，覆盖空白页、目录、内部链接、旋转页、双栏文本、透明背景、加密/损坏样本。
- `fixtures/pdfs/third-party/`：第三方公开样本，必须附 `SOURCE.md` 记录来源 URL、license、下载日期、SHA256；单文件超过 5 MB 需要说明必要性。
- `fixtures/expected/`：outline、links、text、geometry、settings 的 JSON 预期输出。
- `fixtures/golden/`：渲染黄金图只用于少量关键样本；跨平台允许小阈值像素差，默认使用尺寸、主色块、文本区域 bbox 和 perceptual hash，不要求逐像素完全一致。

CI 不允许临时从网络下载未锁定 fixture。需要下载的第三方样本必须通过 `xtask fetch-fixtures` 固定 URL 和 SHA256；清单保存在 `xtask/fixtures-lock.json`，下载时校验 hash、生成 `SOURCE.md` 并复制到 `fixtures/pdfs/third-party/`。缓存清理规则见 `CLAUDE.md`。

### UI 测试

建议使用 Playwright：

- 打开 PDF 后显示第一页。
- 切换 dark/light 后当前 PDF 设置持久化。
- 打开两个 tab 后状态互不污染。
- 点击目录跳转并可返回。
- 拖选文本后复制按钮可用。
- 渲染失败或 asset 加载失败时显示可行动错误。
- 全屏进入和退出后位置不丢失。
- 拖选文本后用 `Command+Option+V` 加入生词本，立即显示中文释义；清除并重选后
  通过 lookup 命中且不重复 add。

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

测量方法：

- 基准 PDF：`fixtures/pdfs/generated/` 中的 10 页文本 PDF、100 页混合图文 PDF、含目录和内部链接 PDF、旋转页 PDF。
- 指标采集：CLI 用 `cargo xtask bench-open --fixture ...` 记录打开、解析第一页、渲染第一页、文本层提取耗时；GUI 用 Playwright 记录从打开命令到第一页 canvas/图片可见的时间。
- 设备记录：每次性能报告必须记录 OS、CPU 架构、内存、是否冷启动、PDFium 版本。
- 通过标准：不能用单次最好值；每项至少 5 次，取中位数，并保留原始 JSON。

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

### 详细实施闭环

![Detailed implementation loop](./design-implementation-loop.svg)

每个功能都按同一闭环推进：先锁定需求索引和设计契约，再实现 Rust Core 与 CLI，随后接入 JavaScript UI 和平台壳，最后用自动化测试、真实文件 smoke 和构建产物验证。任何一步失败，都回到最早失配的契约修正，不能在后续层临时绕过。

| 步骤 | 输入 | 主要动作 | 输出 | 不通过时的处理 |
| --- | --- | --- | --- | --- |
| 1. 需求定位 | `req.md` 条目索引 | 确认功能属于 `F*`、平台属于 `P*`、构建属于 `B*`、验证属于 `V*` 或 `BUG*` | `design.md` 覆盖索引中的一行或一组行 | 先更新 `req.md`，再同步设计，不允许直接写实现 |
| 2. 设计契约 | 覆盖索引、体验原则、模块边界 | 定义 UI 状态、Rust API、CLI 命令、测试 fixture、失败反馈 | 可实现的契约和验收标准 | 契约不完整时不得进入代码阶段 |
| 3. Rust Core | 设计契约、fixture | 实现文档状态、PDF 能力、store、platform 抽象、错误模型 | crate API、单元测试、稳定错误类型 | Core 失败先修 Core，不用 UI 层吞错 |
| 4. CLI | Rust Core 能力 | 为同一能力提供命令、JSON 输出或文件产物 | 可脚本化的验证入口 | 没有 CLI 的功能不得标记完成 |
| 5. JavaScript UI | CLI 已证明的 Core 能力 | 接入 Tauri IPC、状态机、控件、loading/error/ready 反馈 | 用户可完成的阅读路径 | UI 不得自行解析 PDF 或直接写 store |
| 6. 平台壳 | UI 与 Core 已串通 | 处理文件选择、剪贴板、全屏、asset 协议、Android 私有目录 | macOS/Linux/Android 的最薄适配 | 平台差异只留在 shell 或 `pdfreader-platform` |
| 7. 自动化验证 | Rust/JS/CLI/E2E 测试 | 跑完整门禁，覆盖成功路径和至少一个失败路径 | 测试结果和必要 fixture | 失败即回到对应层修复，不基于推断宣布完成 |
| 8. 真实路径验收 | macOS 主平台、指定真实 PDF | 验证打开、渲染、目录、链接、选择、复制、设置、多 tab、全屏 | smoke 结果或验证记录 | 真实路径失败时，功能保持未完成 |
| 9. 提交准备 | clean scope、测试结果 | 只 stage 本次相关文档/代码/图表，提交英文 message | git commit | 不纳入用户未提交改动，不添加 co-author |

实施切片必须同时回答四个问题：

- 用户要完成什么：例如打开 PDF 后看到第一页，而不是“调用 render API”。
- 系统如何承担复杂性：例如路径、缓存、坐标、剪贴板都由后端或平台层处理。
- 失败时用户看见什么：每个异步步骤至少落到 loading、ready 或 actionable error。
- 如何证明完成：同一能力必须有 CLI、自动化测试和目标平台 smoke，不能只靠人工观察或推论。

### 实施总控

实施按“用户可验证的闭环”拆分，而不是按内部模块拆分。每个阶段必须同时交付 GUI 行为、Rust Core 能力、CLI 能力、自动化测试和文档同步；只完成内部 API 不算阶段完成。

阶段推进规则：

- `CLAUDE.md` 是工程约束入口；新增目录、命令、产物、持久化路径前必须先更新规范。
- `docs/design.md` 是设计入口；新增功能、平台差异、失败降级策略前必须先更新设计。
- `req.md` 是需求入口；设计不得复制需求正文，只引用需求条目并建立覆盖关系。
- 每个功能改动都必须有 CLI 出口和测试用例；GUI 可以调用同一 Core，但不能成为唯一验证入口。
- 每次代码改动后执行完整测试；若因本机平台或依赖缺失无法执行某项，验证记录必须写清确切阻塞原因和未覆盖风险。

工作包定义：

| 工作包 | 产物 | 不可省略的验收 |
| --- | --- | --- |
| 需求映射 | `docs/design.md` 覆盖索引、对应 SVG | 每个 `req.md` 条目能定位到 UI、Core、CLI、测试 |
| Core 能力 | Rust crate API、错误模型、store/schema | crate 单测和 CLI 集成测试通过 |
| CLI 能力 | `pdfreader` 子命令和 help | 命令输出稳定 JSON 或文件产物，fixture 可断言 |
| GUI 能力 | React 组件、Tauri IPC、状态反馈 | Playwright 或等价 E2E 覆盖核心路径 |
| 平台封装 | Tauri/Android/Linux/macOS 适配 | 平台差异只停留在 shell 与 platform crate |
| 构建产物 | `outputs/<platform>/...` | `cargo xtask build` 生成指定产物和 NOTICE |
| 验证记录 | 测试命令、真实文件 smoke 结果 | 结果来自命令输出，不基于推断 |

实施工作分解：

| 顺序 | 闭环目标 | 后端/Rust | 前端/JavaScript | CLI | 测试与验证 |
| --- | --- | --- | --- | --- | --- |
| 1 | macOS 打开后可见反馈 | 串通 `open_document`、session registry、`render_page`、cache asset URL 和错误类型 | 打开对话框后立即创建 tab 状态，展示 opening/rendering/ready/failed | `inspect`、`text`、`render` 验证同一文件 | Rust session 测试、IPC mock E2E、真实 PDF GUI smoke |
| 2 | 目录和内部链接导航 | `outline`、`links`、`NavigationStack`、页内位置模型 | 目录树、链接 hover/click、返回按钮 | `inspect --outline`、`inspect --links` | outline/link 黄金 JSON、目录跳转 E2E |
| 3 | 文本选择与复制 | `TextRun`、坐标矩阵、`SelectionMachine`、剪贴板抽象 | 拖选高亮、复制按钮、成功/失败反馈 | `text`、`copy` | 跨页/旋转/缩放选择单测、剪贴板替身测试 |
| 4 | per-pdf 设置持久化 | `DocumentId`、store schema、原子写、迁移、关闭 flush | 设置面板、主题/背景/字体/缩放即时反馈 | `settings get/set` | store 迁移测试、重开恢复 E2E、写入失败注入 |
| 5 | 多 tab 与全屏 | `SessionRegistry`、平台全屏接口、关闭语义 | 标签栏、活动 tab 隔离、沉浸式阅读控件 | `open --fullscreen` | 多 session 隔离测试、全屏位置恢复 E2E |
| 6 | 平台构建输出 | `xtask build`、PDFium 二进制锁定、NOTICE 生成 | 打包后资源路径和 asset 协议验证 | `cargo xtask build --target ... --out ...` | macOS 产物 smoke、Linux runner、Android spike |

每个闭环按同一顺序推进：先补或确认设计与规范，再实现 Rust Core 和 CLI，随后接前端交互，最后跑自动化测试和真实路径 smoke。这样可以避免只在 GUI 中“看起来能用”，但 Core、CLI 或构建产物无法复现。

完成定义：

1. 功能在目标平台 UI 中可完成，且失败时给出下一步行动。
2. 同一能力能通过 CLI 独立触发或验证。
3. Rust/JS 自动化测试覆盖正常路径和至少一个失败路径。
4. 设置、缓存、日志、构建产物的位置符合 `CLAUDE.md`。
5. 文档、SVG、命令、测试与代码状态一致。

### P0：工程骨架

目标：建立可跑、可测、可构建的最小项目。

状态：已完成。

交付：

- `CLAUDE.md` 项目规范文件。
- Rust workspace 和 JavaScript UI 工程。
- Tauri/移动端壳的最小启动：P0 只要求生成并登记 Tauri Android 工程骨架，使 `src-tauri/gen/android/` 可被 Tauri 识别；不要求构建可运行 APK，APK 构建和 PDFium `.so` 加载留到 P1 spike。
- `pdfreader-cli` 输出版本号和 help。
- `outputs/` 构建目录规则。
- CI 或本地验证命令：format、lint、test、build。

验收：

- `CLAUDE.md` 已登记所有顶层目录、命令、清理策略和验证命令。
- `cargo test --workspace` 通过。
- 前端 lint/test 通过。
- `pdfreader --help` 可运行。

### P1：打开与渲染

目标：能打开 PDF 并显示页面。

状态：桌面部分已完成（PDFium 集成、`Document::open/page_count/page_geometry/render_page`、`pdfreader render` CLI、渲染测试；`pdfium-render` 的 outline、link annotation、逐字符 bounding box、旋转页几何能力已在 `pdfreader-pdf` 内验证通过）。Android spike 因 NDK/JRE 缺失延后，待环境补齐后再做。

交付：

- PDFium 集成。
- `pdfium-render` 能力验证：outline、link annotation、逐字符 bounding box、旋转页几何；不足时在 `pdfreader-pdf` 内补 FFI。
- 文件打开命令。
- 页面渲染 API。
- `pdfreader render` CLI。
- macOS/Linux 桌面打开 PDF。
- Android PDFium spike：验证 APK 打包、`libpdfium.so` 加载、第一页渲染和文本提取。

验收：

- fixture PDF 第一页渲染黄金图通过。
- GUI 打开 PDF 显示第一页。
- 渲染失败不会导致应用退出。
- Android spike 通过本设计的包体积、链接、渲染、文本提取标准；失败则切换到 Plan B 评估，不进入 P4。

### P1.5：macOS 打开后不渲染缺陷修复

目标：关闭 `BUG1`，保证 macOS open 对话框选中文件后进入可见阅读状态。

状态：已完成。后端 `open_document` 已覆盖路径规范化、文件不存在、PDF 损坏/加密等错误类型；前端 `useTabs` 已实现 `Idle → Opening → Rendering → Ready / Failed` 状态机并在 tab 内展示 loading 与可行动错误；`src-ui/e2e/reader.spec.ts` 第 8 项已覆盖打开缺失 PDF 的错误路径，第 9、10 项覆盖 `render_page` 失败与 cache asset 加载失败。macOS 真实 PDF GUI smoke 已使用 `fixtures/pdfs/generated/single_page_text.pdf` 验证：打包 app 可打开并显示第一页位图。

交付：

- Tauri open dialog 到 `open_document` 的路径传递和错误反馈。
- `open_document -> render_page -> cache asset -> UI ready` 的可观测状态链。
- 前端打开状态机和 tab loading/error UI。
- IPC mock E2E 覆盖成功、失败、重复打开。
- macOS 真实 PDF smoke 验证记录。

验收：

- CLI 对同一真实 PDF 的 `inspect`、`text`、`render` 均通过。
- GUI 选择真实 PDF 后显示第一页或可行动错误，不能静默。
- asset URL 在 macOS 打包形态下可加载。
- 完整验证命令通过；未执行项必须说明环境阻塞和风险。

### P2：目录、跳转、缩放

目标：阅读导航形成闭环。

状态：后端已完成（`Document::outline/links`、`NavigationStack`、`DocumentSession`、`inspect --outline/--links` CLI，均有测试）；UI 目录树与导航已接入。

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

状态：已完成。后端（结构化文本层 `Document::text_runs`、`viewport_to_pdf` 矩阵、`SelectionMachine` 状态机、`arboard` 剪贴板、`store` 原子读写 + 迁移 + 全局 config + transient/stable DocumentId、`text/copy/settings get/set` CLI，均有测试）；UI 选择高亮层、设置面板、主题/背景/字体/UI 字体缩放控制均已接入 Tauri IPC。

交付：

- 文本层坐标映射。
- 选择高亮。
- 复制到剪贴板。
- light/dark/system 和背景色。
- per-pdf 设置写入 `~/.pdfreader/`。
- `settings get/set`、`text`、`copy` CLI。

验收：

- 选中文本复制结果和 fixture 预期一致。
- 重开同一 PDF 自动恢复页面缩放、UI 字体缩放、主题、背景、页码。
- 设置写入失败时 UI 有可行动反馈。

### P4：多 Tab、全屏与平台打包

目标：补齐跨平台产品形态。

状态：桌面后端、UI、IPC 与自动化测试已落地。macOS 应用、Linux x64 AppImage、Windows x64 NSIS 安装包和 Android arm64 调试 APK 均可由 `xtask` 构建。Linux 和 Windows 已在各自验收主机上用最终桌面包验证打开、渲染、翻页及重启恢复页码。[项目验收记录](../AGENTS.md)

交付：

- 多 tab 会话隔离。
- 全屏阅读模式。
- Android 构建、文件打开、触控选择。
- `cargo xtask build --target ... --out outputs/...` 生成含 PDFium 的平台包，桌面应用启动时从包内发现动态库。

验收：

- 两个 PDF 同时打开，设置互不污染。
- 全屏退出后阅读位置不变。
- Android APK 在模拟器中完成打开、跳转、复制、设置恢复。
- macOS、Linux、Windows 和 Android 产物都进入 `outputs/`。

### P5：生词本与 macOS 系统翻译

目标：阅读不中断地收录生词，并在再次遇到时直接看到中文释义。

状态：已完成。macOS 打包应用已用本地 PDF 实测：
双击选中 `geometric` 后，`Command+Option+V` 调用系统 Translation 得到“几何学的”，
词条原子写入 `~/.pdfreader/vocabulary.json`；清除并重新选择后，tooltip 通过 lookup
直接显示同一释义。实测产生的词条随后通过 CLI 删除。

交付：

- 全局 `vocabulary.json`、规范化、原子写与 schema 测试。
- `pdfreader vocab add/lookup/list/remove` CLI。
- macOS Translation helper、15 秒超时、语言包/版本 typed error。
- 选区 tooltip、Edit 菜单与 `Command+Option+V`，以及浏览器 E2E。

验收：

- 真实 PDF 中选择英文词或短语后，系统翻译结果写入全局词库并立即显示。
- 大小写、空白和两端标点差异仍命中同一词条。
- helper 缺失、系统版本过低或语言包未安装时，选区保留并显示可行动建议。

## 风险与应对

| 风险 | 影响 | 应对 |
| --- | --- | --- |
| PDFium 体积或 Android 集成复杂 | Android 包体和构建难度上升 | P1 做 Android spike；失败时切换到 `Capacitor + Android native shell + Rust cdylib/JNI` 评估 |
| PDF 文本选择坐标不稳定 | 复制体验差 | 后端统一矩阵换算，早期建立含旋转、双栏、不同字体的 fixture |
| 自定义字体被误解为替换 PDF 内字体 | 用户预期偏差 | 设计明确首版只影响阅读 UI 和可重排扩展，不改写 PDF 原始页面字体 |
| 多 tab 缓存占用过高 | 移动端卡顿或被杀 | 按 tab 活跃度限制页面缓存和纹理缓存 |
| per-pdf 设置路径跨平台差异 | Android 与桌面行为不一致 | 用 StorageProvider 抽象，测试中强制切换后端 |
| PDFium 二进制许可证或 NOTICE 缺失 | 无法合规分发 | `xtask/pdfium-lock.json` 记录来源、SHA256、license 输入，`cargo xtask build --target macos` 生成 NOTICE 并写入 `outputs/macos/NOTICE` 与 `.app/Contents/Resources/NOTICE` |

## 立即下一步

按用户价值和风险排序，后续实施只推进能被测试验证的闭环：

1. **macOS 真实 GUI smoke**：以 `req.md` 指定的真实 PDF 验证打开、第一页渲染、目录跳转、内部链接返回、文本选择复制、主题/背景/字体/缩放持久化、多 tab、全屏和重新打开恢复。CLI 已覆盖 Core 能力；当前需要 GUI 真实文件验证。
2. **Linux 产物闭环**：在 Linux runner 或 VM 中执行 `cargo xtask build --target linux --out outputs/linux`，检查 AppImage 启动、PDFium `.so`、字体发现和剪贴板。
3. **Android spike**：补齐 JDK、NDK、cmdline-tools 后执行 `cargo tauri android init/build`，验证 APK 打包、`libpdfium.so` 加载、第一页渲染、文本提取、触控选择、返回键和沉浸式全屏。任一关键项连续两次失败，进入 Plan B 评估。
4. **构建副作用收敛**：macOS 产物已在本机生成并校验内容；继续监控所有构建临时文件进入受控 cache、`target/`、`src-ui/` 或 `outputs/`；若命令会在仓库根目录产生未登记文件，先更新 `CLAUDE.md` 或调整 `xtask`。`outputs/` 目录本身不入库（保留 `.gitkeep`）。

macOS smoke checklist：

| 验收项 | 操作 | 通过标准 | 当前状态 |
| --- | --- | --- | --- |
| 打开与渲染 | 用 GUI 打开真实 PDF | 首屏可见，渲染失败不会退出应用 | 尚未执行真实文件 smoke |
| 目录 | 点击目录节点 | 跳转到目标位置，目录展开状态稳定 | 尚未执行真实文件 smoke |
| 内部链接 | 点击 PDF 内 GoTo 链接后返回 | 返回原页和页内位置 | 尚未执行真实文件 smoke |
| 文本选择 | 拖选文本并复制 | 剪贴板文本与 CLI/text 预期一致 | 尚未执行真实文件 smoke |
| 设置持久化 | 修改主题、背景、字体、页面缩放后关闭重开 | 同一 PDF 自动恢复设置和页码 | 尚未执行真实文件 smoke |
| 多 tab | 同时打开两个 PDF | 页面、设置、导航历史互不污染 | 尚未执行真实文件 smoke |
| 全屏 | 进入并退出全屏 | 阅读位置不变，控件按需出现 | 尚未执行真实文件 smoke |
| 产物 | 解压 `outputs/macos/pdfreader.app.tar.gz` 启动 | `.app` 能加载 PDFium 并打开 smoke 文件 | 产物已生成并校验：tar.gz 含 `.app`、二进制、`Contents/Frameworks/libpdfium.dylib`、`Contents/Resources/NOTICE`；在真实 `.app` 内打开 smoke 文件尚未执行 |

执行顺序必须保持“CLI 证明 Core，GUI 证明体验，产物证明交付”。没有命令输出或测试结果的功能，不在设计或计划中标记为完成。
