# 目标
实现一个跨平台的 pdf reader；

# 目标平台

需要支持 macos，linux，android

# 目标功能

## 1 支持自定义字体

## 2 支持自定义页面背景，颜色风格（dark/light)

## 3 不需要支持页面预览，但需要支持 pdf 文件的目录

## 4 支持选择 pdf 中的文本，支持复制选中的文本到剪贴板

## 5 支持全屏展示和多 tab 展示多个 pdf 文档

## 6 直接 pdf 内 hyref 跳转与返回

## 7 支持 per-pdf 的设置持久化到 ~/.pdfreader/

## 8 支持页面、字体缩放

## 9 支持全局生词本与中文释义

选中文本后可通过快捷键加入 `~/.pdfreader/vocabulary.json`；再次选中已收录
文本时，在选区旁展示原文和中文释义。macOS 自动释义使用系统 Translation
framework/service；其他平台和不支持的系统版本允许通过 CLI 手工写入释义。

# 目录，构建与发布

分别将目标平台的二进制构建部件放到 outputs 目录下去

# 验证出口

以 MacOS 平台作为主要目标平台，逐项验证上述目标功能确保每一项功能都能达成；
MacOS 上的 app 要能够正确打开 pdf 文件并正确解析，渲染展示；以 sample.pdf 作为测试文件；

# 潜在 bug

当前代码在 macos 上 app 可以运行，但是无法渲染 pdf 文件，通过过‘open’对话框选中 pdf 文件后没有任何效果，选中的 pdf 文件并没有被正确渲染显示。
