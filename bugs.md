# bugs - 2607080940

平台： macsos

# 界面太丑太乱

当前在主窗口上所有按钮，设置，outline，页面显示全部堆在一起。又丑又乱。需要重新整理归置

status：fixed

commit：2a01250 — 项目原本没有任何 CSS，所有元素用浏览器默认样式堆在一起。新增 `src-ui/src/styles.css`（flex 列式 app shell、横向 top-bar、tab 条、居中 toolbar、可滚动 sidebar、居中可滚动 reader），并在 `main.tsx` 引入，补 `vite-env.d.ts` 让 CSS 副作用导入通过类型检查。

# 页面显示只有单页

当前只显示一个 pdf 的单页，无法滚动，无法翻页

status：fixed

commit：6e497a4 — 原本只有单页渲染、无可见翻页入口（键盘翻页不可发现）。在 Toolbar 增加 Previous/Next 按钮并在首/末页自动禁用，App.tsx 接到 `navigate_to`；reader 区域借助 Bug 1 引入的 `overflow:auto` 可对超出视口的页面滚动。新增对应单测。

# theme 及颜色设置都不生效

现在设置背景颜色，字体等都没有任何效果，没有功能

status：fixed

commit：9d48a78 — 根因：没有任何 CSS 规则匹配 `[data-theme]`，所以 light/dark/system 主题切换毫无视觉效果；而背景/字体"不生效"主要是 Bug 1 缺布局导致无可视区域。将样式表改为基于 CSS 自定义属性，由 `.app` 上的 `data-theme`（dark 直接翻转，system 走 `prefers-color-scheme` 媒体查询）驱动整套 chrome 颜色；在 app 根节点也写 `data-theme` 让整个窗口响应主题；阅读区背景继续走每文档内联 `background`，与主题互不覆盖。47 单测 + 10 e2e 全绿。
