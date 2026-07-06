# Android 占位骨架

P0 阶段按 design.md 第 651 行要求，本目录仅作为占位，使 `src-tauri/gen/android/` 可被 Tauri 识别；不构建可运行 APK。

当前环境状态：
- `~/Library/Android/sdk` 存在，build-tools 34/36 在位。
- NDK、cmdline-tools、JRE 全部缺失，无法跑 `cargo tauri android init`。

环境就绪后必须执行：

```bash
cargo tauri android init
```

才能进入 P1 Android spike。
