# AGENTS.md — PDF Reader 项目规范

本文件是本仓库所有工程行为的唯一约束来源。design.md 描述设计，req.md 描述需求，本文档描述"什么能改、什么不能改、改完怎么验证"。任何 AI 或人在新增目录、命令、构建产物或持久化文件之前，必须先修改本文档对应章节，再提交实际代码。

执行规则：测试或 review 发现未登记目录、未登记命令、未登记产物时，视为工程约束失败。

## 目录职责与命名

所有顶层目录必须在此登记。新增目录必须先在此登记再创建。

| 路径 | 职责 |
| --- | --- |
| `AGENTS.md` | 项目规范（本文件） |
| `README.md` | GitHub 项目首页，介绍阅读功能、支持平台、源码构建和 CLI 用法 |
| `LICENSE-MIT`、`LICENSE-APACHE` | 项目自有代码的 MIT 与 Apache-2.0 许可证全文，使用者可任选其一 |
| `Cargo.toml` | Rust workspace 根配置 |
| `package.json` | UI workspace 与脚本入口（仅作为 monorepo 元信息，实际前端代码在 `src-ui/`） |
| `rust-toolchain.toml` | 锁定 Rust toolchain 版本 |
| `.cargo/config.toml` | cargo 别名（`xtask` 等） |
| `docs/` | 设计文档、实施计划、评审记录 |
| `docs/design.md` | 系统设计与实施路线（单一设计来源） |
| `docs/plans/` | 按 `YYYY-MM-DD-<feature>.md` 命名的实施计划 |
| `src-ui/` | React + TypeScript + Vite 前端应用 |
| `src-ui/e2e/` | Playwright 端到端测试套件（mock Tauri IPC，覆盖打开/主题/多 tab/目录跳转/选择/全屏关键路径） |
| `src-tauri/` | Tauri 2 桌面与移动壳；含 `tauri.conf.json`、capabilities、main 入口、移动工程 |
| `src-tauri/macos/` | macOS 原生辅助程序源码；当前仅包含 Translation framework 翻译 helper |
| `src-tauri/gen/android/` | Tauri 生成的 Android Gradle 工程与宿主 Activity；构建中间文件不入库 |
| `crates/pdfreader-core/` | 文档状态、设置模型、命令处理、错误类型 |
| `crates/pdfreader-store/` | `~/.pdfreader/` 持久化、索引、迁移 |
| `crates/pdfreader-platform/` | 剪贴板、路径、全屏、文件打开等平台能力抽象 |
| `crates/pdfreader-android-picker/` | Android SAF 文件选择与 content-URI 导入插件；`android/` 放 Kotlin 源码和 Gradle 配置，`permissions/` 放 Tauri 权限定义 |
| `crates/pdfreader-pdf/` | PDFium 绑定封装、页面渲染、文本层、链接、目录 |
| `crates/pdfreader-cli/` | 命令行接口（`pdfreader` 二进制） |
| `crates/pdfreader-testkit/` | 测试专用 PDF 生成器（`pdf-writer`），dev-only，产出空白/多页/目录/链接/旋转样本供 workspace 测试使用 |
| `xtask/` | Rust 实现的下载、构建、打包、清理、验证任务 |
| `vendor/pdfium-render/` | pdfium-render 0.9.2 的本地 patch（修 Android `c_char` 编译错误）；上游发版后可移除（见根 `Cargo.toml` 的 `[patch.crates-io]`） |
| `vendor/pdfium-render/test/OFL-Lato.txt` | 上游测试字体 Lato 的版权声明与 SIL Open Font License 1.1 全文 |
| `fixtures/` | 测试 PDF、字体、预期文本、预期结构化输出 |
| `fixtures/pdfs/generated/` | 项目自造 PDF（Rust 测试工具生成） |
| `fixtures/pdfs/third-party/` | 第三方公开 PDF；每个文件必须附 `SOURCE.md` |
| `fixtures/expected/` | outline、links、text、geometry、settings 的 JSON 预期输出 |
| `fixtures/golden/` | 渲染黄金图；跨平台允许小阈值像素差 |
| `outputs/` | macOS/Linux/Windows/Android 构建产物；默认不入库 |
| `env.md` | 开发环境备忘（Java/JDK/Android SDK/NDK 状态；非约束文件） |

禁止目录：任何未在此清单出现的顶层目录；外部工具临时目录（如 `.adesigner/`、`aflow/`）不得作为项目目录登记，应通过 `.gitignore` 排除并及时清理。

## 开发命令

所有命令在仓库根目录执行。前端命令通过 `pnpm --dir src-ui` 调用。本机 pnpm 通过 corepack 提供，corepack 签名密钥与本机 Node 23.5 不匹配，必须设环境变量 `COREPACK_INTEGRITY_KEYS=0` 才能调用 pnpm。

| 操作 | 命令 |
| --- | --- |
| Format Rust | `cargo fmt --all` |
| Lint Rust | `cargo clippy --workspace --all-targets --all-features -- -D warnings` |
| Install UI dependencies | `pnpm --dir src-ui install --frozen-lockfile` |
| Typecheck / Format JS | `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run lint` |
| Test Rust | `cargo test --workspace` |
| Test JS | `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run test` |
| E2E JS | `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run e2e`（首次运行前先 `pnpm --dir src-ui exec playwright install chromium`） |
| Build JS | `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run build` |
| Load local build/test environment | `node --env-file=outputs/android/.env -e 'const {spawnSync}=require("node:child_process"); const r=spawnSync(process.argv[1],process.argv.slice(2),{stdio:"inherit"}); process.exit(r.status ?? 1)' <command> <args...>`；环境文件仅放本机 SDK/JDK/PDFium 路径和 corepack 配置，禁止入库 |
| Run UI dev server | `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run dev` |
| Run CLI | `cargo run -p pdfreader-cli -- <args>` |
| Run desktop shell (GUI) | `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run tauri:dev` |
| Fetch PDFium host binary | `cargo xtask fetch-pdfium` | sets `PDFIUM_DYNAMIC_LIB_PATH` for tests/build |
| Fetch PDFium for a cross target | `cargo xtask fetch-pdfium-target --target android-arm64` | stages `libpdfium.so` for the Android jniLibs |
| Build macOS translation helper | `cargo xtask build-translation-helper` | 编译 `src-tauri/macos/translation-helper.swift` 到 `target/translation-helper/`；仅 macOS 26+ 可运行 |
| Clean build artifacts | `cargo xtask clean` | keeps `outputs/.gitkeep` |
| xtask 别名 | `cargo xtask <subcommand>` | build / build-translation-helper / verify-fixtures / fetch-fixtures / bench-open / clean / fetch-pdfium / fetch-pdfium-target |

CI 等价命令：`cargo fmt --all -- --check && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace`。

## 测试策略

| 类型 | 命令 | fixture 位置 | 通过标准 |
| --- | --- | --- | --- |
| Rust 单元测试 | `cargo test -p <crate>` | crate 内 `#[cfg(test)]` | 全部通过 |
| Rust 集成测试 | `cargo test --workspace` | `fixtures/`（P1+ 启用） | 全部通过 |
| CLI 黄金测试 | `cargo test -p pdfreader-cli` | `fixtures/pdfs/` + `fixtures/expected/` | 输出与预期 JSON 一致 |
| JS 单元测试 | `pnpm --dir src-ui run test` | `src-ui/src/**/*.test.tsx` | 全部通过 |
| UI E2E（P3+） | `COREPACK_INTEGRITY_KEYS=0 pnpm --dir src-ui run e2e` | `src-ui/e2e/` | 全部通过 |
| Fixture 校验 | `cargo xtask verify-fixtures` | `fixtures/` | SHA256、结构匹配 |
| Android 文件打开验收 | 安装项目构建命令生成的 APK，在设备上执行 Menu → Open file… → 系统选择 PDF | Android 系统文档提供者中的 PDF | 首屏位图加载成功、页数正确、可翻页；文档菜单显示文件名；取消选择保持当前文档，失败显示可重试提示 |
| Linux / Windows 桌面验收 | 全量 Rust 测试、CLI 渲染，再启动 AppImage 或安装并启动 Windows 安装包 | SteamOS x64 与 Windows x64，使用仓库 PDF fixture | 软件包自带 PDFium，无路径环境变量也能启动、打开并显示 PDF，关闭后可恢复阅读设置 |
| Android 阅读界面验收 | JS E2E + 真机安装 APK | 移动端视口、系统选择器中的 PDF | 阅读区铺满屏幕，无菜单栏、标签栏和常驻工具栏；左下角半透明圆形菜单可打开文件、切换/关闭文档、翻页、缩放、打开目录和设置；切回文档后恢复页内滚动位置；系统选择器返回后恢复沉浸式全屏 |
测试约束（来自全局规范）：每次改动后必须通过所有测试用例；禁止基于推论报告完成。

## 构建与发布

发布命令必须本地可复现，不依赖 `git push`，所有产物进入 `outputs/`。

```bash
cargo xtask build --target macos   --out outputs/macos
cargo xtask build --target linux   --out outputs/linux
cargo xtask build --target windows --out outputs/windows
cargo xtask build --target android --out outputs/android
```

产物形态（design.md 第 503-507 行）：
- macOS：`outputs/macos/pdfreader.app.tar.gz`，含 `.app`、`libpdfium.dylib` 与 `pdfreader-translation-helper`
- Linux x64：`outputs/linux/pdfreader.AppImage`，含 `libpdfium.so` 与 `NOTICE`；在提供 WebKitGTK 4.1 开发包的 Linux x64 环境构建。
- Linux 构建将 SHA256 校验过的 linuxdeploy `1-alpha-20251107-1` 缓存在 Cargo 目标目录的 `.tauri/` 下，通过 `cargo clean` 回收。AppImage 使用宿主机的 `libwayland-client.so.0`，与系统 EGL 驱动保持兼容。
- Linux 构建环境可通过 `.env` 中的 `APPIMAGETOOL_RUNTIME_FILE` 使用已校验的本地 AppImage runtime，供目标主机无法访问上游下载时使用。
- Windows x64：`outputs/windows/pdfreader-x64-setup.exe`，NSIS 安装包内含 `pdfium.dll` 与 `NOTICE`；在安装 MSVC C++ Build Tools 和 Windows SDK 的 Windows x64 环境构建，运行依赖 WebView2。
- 两个桌面包都在 `pdfium-licenses/` 资源目录附上 PDFium 发行归档中的许可证文本。
- Linux 与 Windows 构建目录也各自保留可单独阅读的 `NOTICE`。目标机本地验收目录可随产物清理，不入库。
- Android：`outputs/android/pdfreader-arm64-v8a-debug.apk`（P4 落地）
- Android 本机验证：`outputs/android/.env` 保存构建与测试环境，`outputs/android/open-from-menu.png` 保存验收截图；均不入库，用完可随构建产物清理。
- Android 沉浸式界面截图：`outputs/android/immersive-reader.png` 与 `outputs/android/floating-menu.png`；均不入库。

`xtask` 用 Rust 实现，禁止 shell 脚本堆积平台逻辑。`xtask/pdfium-lock.json`（P1 引入）记录 PDFium 版本、URL、SHA256、许可证输入。

签名边界：本地验收包不签名；macOS 公证、Linux AppImage 密钥、Windows 和 Android 签名等延后到明确发布需求时单独设计，密钥不进仓库。

## 清理策略

| 目标 | 命令 | 规则 |
| --- | --- | --- |
| Rust 编译产物 | `cargo clean` | 删除 `target/` |
| UI 依赖与产物 | `rm -rf src-ui/node_modules src-ui/dist` | 手动；CI 不自动 |
| Android 文件选择器构建产物 | `crates/pdfreader-android-picker/android/{.gradle,.tauri,build}/` | Gradle 生成缓存和构建产物，Tauri 复制 Android API；均不入库，由下次 Android 构建重新生成 |
| 构建产物 | `cargo xtask clean`（P1 实现）或 `rm -rf outputs/*` | 保留 `outputs/.gitkeep` |
| 渲染缓存 | 由 Rust Core 在文档关闭、内存压力或 `cargo xtask clean` 时回收 | UI 不得持久化 cache asset path；Windows 文件系统路径将文档 ID 中的冒号转为合法字符，IPC 和 settings JSON 保留原 ID |
| 文档身份索引 | `~/.pdfreader/config.json` 的 `document_ids` | 记录文件元数据 ID 到内容 ID 的映射，供重开时读取已迁移的设置；旧配置可缺省此字段 |
| Android 文件导入 | `cacheDir/pdfreader-imports/<UUID>/<文件名>` | 每次授权导入分配独立目录，使用文档提供者的显示名生成安全文件名；打开期间保留，由系统应用缓存清理回收；不得要求所有文件访问权限来完成系统选文件 |
| 日志 | `~/.pdfreader/logs/` 单文件 5 MB，最多 5 份轮转，保留 14 天 | 由 store 自动滚动 |
| 生词本 | `~/.pdfreader/vocabulary.json` | 全局用户数据；`cargo xtask clean` 不得删除，写入必须原子替换 |
| 第三方 fixture cache | `cargo xtask fetch-fixtures` 下载到受控 cache，再复制到 `fixtures/pdfs/third-party/` | SHA256 不匹配即删除并失败 |

CI 不允许临时从网络下载未锁定 fixture。

## 代码约束

- Unix 换行（`LF`），绝对禁止 DOS 换行。
- 行末无空字符、无 trailing whitespace。
- 密钥、token、密码不进代码、不进日志、不进 fixture。
- 禁止用 shell 脚本堆积平台逻辑（design.md 第 524 行）；所有跨平台构建逻辑放 `xtask/` 用 Rust 实现。
- 改完主动跑 format/lint/test，禁止以"让代码跑起来"为由注释掉报错。
- 任何功能必须有对应 CLI 接口和测试用例（design.md 第 408 行）。
- Rust：`unsafe_code = "deny"`，clippy `all` 启用。
- TS：strict mode，flat config ESLint。
- 阅读区底部浮动条使用随主题变化的半透明背景（60% 背景色，40% 透出页面）与轻度背景模糊；文字和可用按钮保持不透明，禁止对整个浮动条设置透明度。透明度调整不得改变翻页、缩放和导航行为。

## 版本基线（P0 启动当天 2026-07-06）

锁文件 `Cargo.lock` 与 `src-ui/pnpm-lock.yaml` 必须记录以下确切版本，禁止使用宽松范围（design.md 第 32 行）。

### Rust

| 依赖 | 版本 |
| --- | --- |
| rust toolchain | `1.94.0` |
| `tauri` | `2.11.5` |
| `tauri-build` | `2.6.3` |
| `tauri-plugin-dialog`（P1+） | `2.7.1` |
| `tauri-plugin-fs`（P1+） | `2.5.1` |
| `pdfium-render`（P1） | `0.9.2` |
| `arboard`（P3） | `3.6.1` |
| `sha2`（P3） | `0.10.9` |
| `clap` | `4.6.1` |
| `serde` | `1.0.228` |
| `serde_json` | `1.0.150` |
| `thiserror` | `2.0.18` |
| `anyhow` | `1.0.103` |
| `chrono` | `0.4.45` |

### npm

| 依赖 | 版本 |
| --- | --- |
| `@tauri-apps/api` | `2.11.1` |
| `@tauri-apps/cli` | `2.11.4` |
| `@tauri-apps/plugin-dialog`（P1+） | `2.7.1` |
| `@tauri-apps/plugin-fs`（P1+） | `2.5.1` |
| `react` / `react-dom` | `19.2.7` |
| `typescript` | `6.0.3` |
| `vite` | `8.1.3` |
| `@vitejs/plugin-react` | `6.0.3` |
| `vitest` | `4.1.9` |
| `@playwright/test` | `1.61.1` |
| `eslint` | `9.21.0` |
| `@types/react` | `19.2.17` |
| `@types/react-dom` | `19.2.3` |

## Android 环境状态

Android 默认使用沉浸式阅读布局：系统状态栏和导航栏隐藏，允许边缘滑动临时唤出；应用恢复焦点后重新隐藏。阅读区域无菜单栏、标签栏和常驻工具栏，唯一常驻入口为左下角半透明圆形菜单按钮，并避让安全区域。展开菜单承接文件打开、文档切换/关闭、翻页、缩放、目录和设置；菜单关闭及文档切换必须保留各文档阅读状态。Windows 在系统标题栏下将 Menu 与文档标签放在同一行，macOS 继续使用窗口标题栏内的 Menu，Linux 保留顶部菜单。核心能力继续通过已有 CLI 和 Rust 测试验证，移动布局通过 JS E2E 和真机验收验证。

P0 启动时本机环境（design.md 第 651 行）原状：NDK/JRE 缺失，`gen/android/` 仅占位。**现已就绪并落地 Android 构建**（详见 `env.md`）：

- `~/Library/Android/sdk` 存在；build-tools `34/35/36` 在位。
- NDK：**已装 r27c (`27.2.12479018`)**，Tauri 2 锁定版本。
- cmdline-tools：Homebrew `android-commandlinetools` 提供 `sdkmanager`（注意默认 SDK 根坑，见 `env.md`）。
- JDK：`openjdk@17` 已装（keg-only，需 `export JAVA_HOME="$(brew --prefix openjdk@17)"`）。
- Rust android targets：`aarch64-linux-android`（+ `cargo tauri android init` 自动补齐 armv7/i686/x86_64）。
- `cargo tauri android init` 已执行，`src-tauri/gen/android/` 为真实 Gradle 工程（含 `MainActivity.kt` 预加载 `libpdfium.so`、`jniLibs/arm64-v8a/`）。

构建命令：`cargo xtask build --target android --out outputs/android`（产物 `pdfreader-arm64-v8a-debug.apk`）。2026-10-14 真机验证：Android 16 从 Menu → Open file… 经系统选择器打开两份 PDF（28 页和 33 页），首屏位图加载、翻页、多 Tab 均通过；取消选择后保持第 2 页及滚动位置。APK 不再申请所有文件访问权限。

Android 文件打开已接 SAF/content-URI 导入：原生选择器在 Activity 创建时注册，选中文件复制到应用私有缓存后交给 PDFium；取消返回空结果，失败显示重新选择按钮。最近打开记录中的 content URI 也经过导入处理，读取授权失效时显示错误。

**已知移动端后续工作**：`copy_text`/`open_external_url` 在 Android 返回 unsupported，需接 `tauri-plugin-clipboard-manager` 与 `ACTION_VIEW` intent。

## 阶段交付对照

| 阶段 | 状态 | 关键产物 |
| --- | --- | --- |
| P0 工程骨架 | 已完成 | AGENTS.md、workspace、UI 骨架、Tauri 壳、CLI/xtask 骨架 |
| P1 打开与渲染 | 桌面 + Android 完成 | `xtask/pdfium-lock.json`、PDFium 主机二进制获取、`pdfreader render` CLI、outline/links/text-layer；Android arm64 PDFium `.so` 打包 + 渲染验证 |
| P2 目录、跳转、缩放 | 后端完成 | outline、link、`NavigationStack`、`DocumentSession`、`inspect` CLI、UI 目录树与导航 |
| P3 文本、复制、主题、持久化 | 后端完成（桌面） | `text_runs`、`viewport_to_pdf` 矩阵、`SelectionMachine`、arboard 剪贴板、`store`（原子读写/迁移/config/identity）、`text/copy/settings` CLI |
| P4 多 Tab、全屏与平台打包 | macOS、Linux x64、Windows x64、Android arm64 debug APK 已落地 | `SessionRegistry` 多会话隔离、Tauri 命令接线、`xtask build` 平台包、Android PDFium 绑定补丁与移动端 UI |
| P5 生词本 | 已完成 | 全局 `vocabulary.json`、`pdfreader vocab` CLI、选区 tooltip、macOS Translation helper；已用真实 PDF 验证系统翻译、落盘与重新选择命中 |

2026-12-04 桌面验收：在 Ubuntu 22.04 容器构建 AppImage，并在 SteamOS x64 的虚拟显示器运行。在 Windows x64 构建并安装 NSIS 包。两种平台均通过 Rust 工作区全量测试和 CLI 渲染，最终包均从启动参数打开三页 PDF、翻到第 2 页并在重启后恢复，运行时从软件包发现 PDFium。Windows 样本文件名包含中文与空格。
