# 生词本与系统翻译实施计划

## 用户目标

用户在阅读 PDF 时选中一个词或短语，可以用 `Command+Option+V` 加入全局
生词本。再次选中已收录内容时，选区旁直接展示原文和中文释义，不离开当前
阅读位置。

## 交互规则

- 选区出现后查询生词本；命中时在选区旁展示原文与中文释义。
- 未命中时 tooltip 提供“加入生词本”，并显示 `Command+Option+V` 提示。
- 菜单栏 Edit 下提供 Add to Vocabulary，与快捷键行为一致。
- 加入时显示翻译进度；失败时保留选区并给出可执行的重试或语言包提示。
- 生词本跨 PDF 共享；匹配忽略大小写、连续空白和选区两端标点。

## 数据与命令边界

- `~/.pdfreader/vocabulary.json` 是单一持久化来源，schema version 为 1。
- 每个词条记录展示文本、规范化键、中文释义、源/目标语言和创建/更新时间。
- 写入采用临时文件、`fsync`、原子 rename，读取损坏文件时不得覆盖原数据。
- CLI：
  - `pdfreader vocab add <text> [--translation <text>]`
  - `pdfreader vocab lookup <text>`
  - `pdfreader vocab list`
  - `pdfreader vocab remove <text>`
- 未传 `--translation` 时，CLI 与 GUI 共用系统翻译桥接；显式传入时作为可测试、
  跨平台的手工释义路径。

## macOS Translation 边界

- Swift helper 使用 Apple Translation framework 与 NaturalLanguage 检测源语言，
  默认目标语言为简体中文 `zh-Hans`。
- Rust 通过 stdin/stdout JSON 子进程协议调用 helper；原文不进入命令行参数和日志。
- helper 使用 macOS 26 提供的直接 `TranslationSession` initializer；语言包未安装、
  系统版本过低或平台不支持时返回结构化、可行动的错误。
- `cargo xtask build-translation-helper` 负责编译；macOS 发布构建把可执行文件复制到
  `.app/Contents/MacOS/`，不引入 Rust `unsafe` FFI。

## 验证出口

- Rust：存储规范化/原子写、翻译桥接、CLI 四类动作和 Tauri command 测试。
- UI：tooltip 状态、快捷键、按钮交互和 Tauri IPC 单元测试。
- E2E：拖选词语、快捷键加入、中文释义展示、重新选择后命中。
- 全量 format、lint、Rust/JS/E2E 测试、fixture 校验、前端和 macOS bundle 构建。
- 在真实 macOS app 中打开问题 PDF，完成选择、加入、落盘和 tooltip 的实机验证。

## 验证结果

- Rust format、clippy、workspace tests，前端 lint、99 个单测、11 个 E2E、生产构建
  与 fixture 黄金图校验全部通过。
- `cargo xtask build --target macos --out outputs/macos` 成功，bundle 内包含 PDFium
  与 Translation helper；安装版与新 bundle 的主程序/helper SHA-256 一致。
- `本地测试 PDF` 中双击选中 `geometric`，`Command+Option+V`
  得到“几何学的”并落盘；重新选择后通过 lookup 直接显示释义。
- 原定 `Command+Shift+A` 被本机全局截图工具截获，实机验证后改为不冲突的
  `Command+Option+V`；测试与文档同步更新。
- 实测产生的 `principle`、`geometric` 词条均已通过 CLI 删除，未留下测试数据。
