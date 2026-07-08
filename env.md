# 开发环境备忘（Java / JDK / Android SDK / NDK）

> 给我自己（AI 助手）看，避免失忆犯傻。**每次涉及 Android 构建前先读本文件。**
> 最后核对日期：2026-07-08（NDK 已装、Android APK 已跑通）。重新核对命令见文末「复核脚本」。

## TL;DR（最常踩的坑）

1. **直接敲 `java -version` 会失败**，报 `Unable to locate a Java Runtime`。原因：所有 JDK 都是 Homebrew keg-only，**没有链接进 PATH**，环境里也没有 `JAVA_HOME`。要用必须显式指定路径。
2. **Android SDK 在 `~/Library/Android/sdk`**，但 `ANDROID_HOME` / `ANDROID_SDK_ROOT` 都是**空**。Gradle 能自己找到它（默认位置），但需要环境变量的脚本/CMake 要手动 export。
3. **NDK 已装 r27c**（`27.2.12479018`，Tauri 2 锁定版本），但装它的 Homebrew `sdkmanager` 默认往错误的 SDK 根写——必须带 `--sdk_root="$HOME/Library/Android/sdk"`，详见下方「Android NDK」。

---

## Java / JDK

### 现状
- `/usr/bin/java` 是 macOS 的 stub，**背后无运行时**，调用会报错。
- `/usr/libexec/java_home -V` 也找不到任何 JDK（Homebrew JDK 不在这里注册）。
- `JAVA_HOME` 环境变量**未设置**。

### 已安装的 JDK（全部 Homebrew，全部 keg-only，均未进 PATH）

| 用途 | 版本 | 路径 |
|---|---|---|
| `openjdk` (默认/最新) | **26.0.1** | `$(brew --prefix openjdk)` |
| `openjdk@21` (LTS) | 21.0.11 | `$(brew --prefix openjdk@21)` |
| `openjdk@17` (LTS) | 17.0.18 | `$(brew --prefix openjdk@17)` |
| `openjdk@11` (LTS) | 11.0.30 | `$(brew --prefix openjdk@11)` |

### 用法

**临时用某个 JDK**：
```sh
export JAVA_HOME="$(brew --prefix openjdk@17)"
export PATH="$JAVA_HOME/bin:$PATH"
java -version   # 现在能用了
```

**Android / Gradle 应该用哪个？**
- AGP（Android Gradle Plugin）目前要求 **JDK 17+**。
- **首选 `openjdk@17`**（LTS，最稳，AGP 主流支持）。
- 除非 Gradle/AGP 明确报「需要更高版本」，否则不要用 21/26（个别 kapt/ksp 场景在非 LTS 上偶尔出问题）。

**永久链接某个 JDK 到 PATH**（需要时才做）：
```sh
brew link --force openjdk@17
# 之后 java -version 直接可用；撤销：brew unlink openjdk@17
```

---

## Android SDK

### 现状
- **位置**：`~/Library/Android/sdk`（macOS 默认，Android Studio 会放这里）。
- `ANDROID_HOME` / `ANDROID_SDK_ROOT`：**均为空**。Gradle 靠默认位置自动发现，所以 `./gradlew` 能跑；但裸调 `sdkmanager` 或 CMake/NDK 脚本时需手动 export。

### 已安装的组件

| 组件 | 版本 |
|---|---|
| platforms | `android-34`, `android-36` |
| build-tools | `34.0.0`, `36.0.0`, `36.1.0` |
| platform-tools | `36.0.2` |
| cmdline-tools | 已装（版本目录在 Homebrew 侧，见下） |
| emulator | 已装 |

### 命令行工具来源（重要）

`sdkmanager` 和 `adb` 虽然能在 `$(brew --prefix)/bin` 调到，但来源不同：

| 命令 | 实际指向 |
|---|---|
| `sdkmanager` | `$(brew --prefix)/share/android-commandlinetools/cmdline-tools/latest/bin/sdkmanager`（Homebrew `android-commandlinetools`） |
| `adb` | `$(brew --caskroom)/android-platform-tools/36.0.2/platform-tools/adb`（Homebrew cask `android-platform-tools`） |

⚠️ **存在两套 platform-tools**：一套在 Homebrew Caskroom，一套在 `~/Library/Android/sdk/platform-tools`。两者版本一致（36.0.2），一般无碍，但若 adb 行为怪异，注意确认调的是哪一套。

### 用法

**给需要环境变量的工具 export**：
```sh
export ANDROID_HOME="$HOME/Library/Android/sdk"
export ANDROID_SDK_ROOT="$ANDROID_HOME"
export PATH="$ANDROID_HOME/platform-tools:$ANDROID_HOME/cmdline-tools/latest/bin:$PATH"
```

**列已装组件**：
```sh
sdkmanager --list_installed
```

---

## Android NDK

### 现状：**已安装 r27c (27.2.12479018)**
- 装在 `~/Library/Android/sdk/ndk/27.2.12479018`（Tauri 2 锁定的 NDK 版本）。
- ⚠️ 安装坑：Homebrew 的 `sdkmanager`（`$(brew --prefix)/bin/sdkmanager`）默认把包装进 **Homebrew 自己的 SDK 根**（`$(brew --prefix)/share/android-commandlinetools/`），而不是 `$ANDROID_HOME`。Gradle/Tauri 用的是 `~/Library/Android/sdk`，所以必须显式带 `--sdk_root`：
  ```sh
  "$(brew --prefix)/share/android-commandlinetools/cmdline-tools/latest/bin/sdkmanager" \
    --sdk_root="$HOME/Library/Android/sdk" "ndk;27.2.12479018"
  ```
- 装好后导出环境变量（构建 APK 必需）：
  ```sh
  export ANDROID_HOME="$HOME/Library/Android/sdk"
  export ANDROID_SDK_ROOT="$ANDROID_HOME"
  export NDK_HOME="$ANDROID_HOME/ndk/27.2.12479018"
  export ANDROID_NDK_ROOT="$NDK_HOME"
  export JAVA_HOME="$(brew --prefix openjdk@17)"
  export PATH="$JAVA_HOME/bin:$PATH"
  ```
- Rust android target 也已装：`rustup target add aarch64-linux-android`（`cargo tauri android init` 会自动补装 armv7/i686/x86_64，全 4 个 ABI 都有）。

### 历史（曾是「未安装」）
P0 启动时 NDK 缺失，`src-tauri/gen/android/` 仅占位。现已通过上述步骤装好并跑通 arm64-v8a debug APK 构建（见 `outputs/android/`）。

## Android 构建（P4 落地）

环境就绪后，构建 arm64-v8a debug APK：
```sh
cargo xtask fetch-pdfium-target --target android-arm64   # 预取 libpdfium.so 到 jniLibs
cargo xtask build --target android --out outputs/android  # 调 cargo tauri android build --debug --target aarch64
# 产物：outputs/android/pdfreader-arm64-v8a-debug.apk
```
或直接：`cargo tauri android build --debug --target aarch64`（从 src-tauri/ 跑）。

### 已知限制（移动端后续工作）
- **文件打开**：`open_document` 走文件系统路径，而 Android scoped storage 默认禁止 app 读 `/sdcard/...`（`errno 13 Permission denied`）。当前只能打开 app 私有目录（`/data/data/com.pdfreader/files/`）下的 PDF。生产路径需接 Storage Access Framework / `tauri-plugin-dialog` 的 content-URI picker，把选中文件的流拷进私有目录再 open。
- **剪贴板**：`copy_text` 在 Android 返回 "unsupported"（arboard 无 Android backend），需接 `tauri-plugin-clipboard-manager`。
- **外链打开**：`open_external_url` 在 Android 返回 "unsupported"（`open` crate 无 Android backend），需接 `ACTION_VIEW` intent。

---

## 复核脚本（怀疑环境被改动时跑一遍）

```sh
echo "--- java in PATH ---"; java -version 2>&1 | head -1
echo "--- JAVA_HOME ---"; echo "${JAVA_HOME:-(unset)}"
echo "--- brew JDKs ---"; for f in openjdk openjdk@11 openjdk@17 openjdk@21; do echo -n "$f: "; "$(brew --prefix "$f")/bin/java" -version 2>&1 | head -1; done
echo "--- android env ---"; echo "ANDROID_HOME=${ANDROID_HOME:-(unset)}"; echo "ANDROID_SDK_ROOT=${ANDROID_SDK_ROOT:-(unset)}"
echo "--- SDK dir ---"; ls "$HOME/Library/Android/sdk" 2>/dev/null
echo "--- NDK dir ---"; ls "$HOME/Library/Android/sdk/ndk" 2>/dev/null && echo "(empty = NDK not installed)"
echo "--- ndk env ---"; echo "NDK_HOME=${NDK_HOME:-(unset)}"
```

---

## 环境基线（主机）
- macOS darwin 25.5.0 arm64 (Apple Silicon)
- Shell: zsh
- 包管理: Homebrew (`$(brew --prefix)`)
