# PDF Reader

PDF Reader 是一款跨平台的本地 PDF 阅读器。可以在多个文档标签间切换、从目录跳转，并在重开时恢复上次的阅读位置和设置。阅读界面使用 Tauri 和 React，PDF 由 Rust 和 PDFium 渲染。

## 阅读功能

- 连续滚动、多标签、全屏、目录跳转与返回。
- 浅色和深色主题、自定义页面前景和背景、独立调节页面缩放和界面字体大小。
- 选择 PDF 文本，并在桌面端复制到剪贴板。
- 全局生词本。macOS 26 及以上可选中文本并按 `⌘⌥V`，用系统翻译获取中文释义。也可通过 CLI 手动添加释义。

安装或解压应用后，从 **Menu → Open file…** 选择 PDF。Android 在左下角打开浮动菜单，通过系统文件选择器选取 PDF。Android 暂不支持复制到剪贴板和打开外部链接。

## 从源码构建

在仓库根目录执行命令。项目锁定 Rust `1.94.0` 和 pnpm `11.10.0`，前端已在 Node.js 22.23 上验证。先准备对应平台的系统依赖并安装前端依赖。 [Tauri 2 系统依赖](https://v2.tauri.app/start/prerequisites/)

```sh
pnpm --dir src-ui install --frozen-lockfile
```

| 平台 | 构建命令 | 产物 |
| --- | --- | --- |
| macOS（Apple Silicon / Intel） | `cargo xtask build --target macos --out outputs/macos` | `outputs/macos/pdfreader.app.tar.gz` |
| Linux x64 | `cargo xtask build --target linux --out outputs/linux` | `outputs/linux/pdfreader.AppImage` |
| Windows x64 | `cargo xtask build --target windows --out outputs/windows` | `outputs/windows/pdfreader-x64-setup.exe` |
| Android arm64 | `cargo xtask build --target android --out outputs/android` | `outputs/android/pdfreader-arm64-v8a-debug.apk` |

桌面包在对应平台构建，应用包内自带 PDFium。macOS 和 Android 打包前需安装 Tauri 的 Cargo CLI，确保 `cargo tauri --version` 可运行。Android 还需要 JDK 17、Android SDK 和 NDK r27c。 [构建与发布](AGENTS.md#构建与发布) · [Android 环境](env.md) · [Corepack 配置](AGENTS.md#开发命令)

## 命令行

首次运行需要解析 PDF 的命令前，获取 PDFium，并将命令输出中的 `PDFIUM_DYNAMIC_LIB_PATH` 设为当前终端的环境变量。

```sh
cargo xtask fetch-pdfium
```

用仓库内的测试 PDF 试跑。`open` 输出页数和页面尺寸，`text` 提取第一页文字。

```sh
cargo run -p pdfreader-cli -- open fixtures/pdfs/generated/single_page_text.pdf --page 1
cargo run -p pdfreader-cli -- text fixtures/pdfs/generated/single_page_text.pdf --page 1
cargo run -p pdfreader-cli -- --help
```

## 开发与验证

设置 `PDFIUM_DYNAMIC_LIB_PATH` 后，可用 `pnpm --dir src-ui run tauri:dev` 启动桌面开发版。测试覆盖 Rust 工作区、前端单测和浏览器端到端流程。 [开发命令](AGENTS.md#开发命令) · [测试策略](AGENTS.md#测试策略) · [架构与数据存储](docs/design.md)

## 许可证

项目自有代码采用 MIT 或 Apache-2.0 双许可证，可任选其一。 [MIT](LICENSE-MIT) · [Apache-2.0](LICENSE-APACHE)

第三方组件保留各自的许可证。 [pdfium-render](vendor/pdfium-render/LICENSE.md) · [Lato 字体](vendor/pdfium-render/test/OFL-Lato.txt)
