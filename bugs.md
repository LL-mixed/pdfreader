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

# 当前还没有‘连续页’显示的功

现在仍然是现实单个页面，需要点击 tab 下方的‘前一页’/‘后一页’才能翻页。需要实现显示连续页功能。

status：fixed

commit：见本次 `fix(ui): implement continuous scrollable page stack` — 新增 `ContinuousView` 组件作为可滚动的连续页面堆栈（design.md:321 "虚拟化页面列表或单页连续滚动"）。`useTabs` 增加 `renders`/`linksByPage` 多页渲染映射、本地 `currentPage`/`scrollTarget` 与 `scrollToPage`；打开文档后后台批量渲染其余页，缩放时重渲染全部页。连续滚动只更新本地页码不入返回栈（design.md:558），大纲/链接跳转才调用 `navigate_to` 入栈并滚动到目标页。47 单测 + 10 e2e 全绿。

# 页面下方的超链接现实为方块

为什么显示为方块？

status：fixed

commit：见本次 `fix(ui): style link hot zones as transparent overlays` — 根因：`styles.css` 从未给 `.link-overlay`/`.link-zone` 任何样式，链接热区是 `<button>`，直接继承了浏览器默认按钮外观（灰底+边框+圆角），所以肉眼看到一个个方块。新增 `.link-overlay`（绝对定位、`pointer-events:none`）与 `.link-zone`（透明背景、无边框、`pointer-events:auto`、hover 时淡蓝高亮），让热区默认不可见、悬停才提示。

# outline 侧栏无法关闭/打开

需要能够按需关闭，打开 outline 侧栏

status：fixed

commit：见本次 `fix(ui): add outline sidebar toggle` — 侧栏原本在非全屏下常驻。新增 `showSidebar` 状态与 top-bar 的 "Sidebar" 切换按钮（`aria-pressed`，文档未打开时禁用）；关闭后 `.sidebar` 不渲染、阅读区自动占满。点 "Settings" 会自动把侧栏带出来，保证设置入口可达。新增单测覆盖开关。

# 背景颜色设置后只影响页面边框

背景颜色的设置应该要能够影响 pdf 页面本身的背景，而不是当前这样，页面背景还是白色，仅仅给‘白色背景的页面’外圈改变颜色

status：fixed

commit：见本次 `fix(ui): tint the page surface with the reading background` — 根因：`.page-view` 写死 `background:#ffffff` 且不透明位图盖在上面，所以背景色只染到 `.reader` 的外圈空白。给 `PageView` 增加 `background` 属性内联到 `.page-view`，CSS 里给 `.page-bitmap` 设 `mix-blend-mode: multiply` 并给 `.page-view` 加 `isolation:isolate`（限定混合只对本页），白色页面区域于是被选定的阅读底色着色（默认白色时无变化）。

# 显示pdf 页面的初始宽度未适配显示区宽度

现实 一个 pdf 时，初始显示页面应该是 fit-width 风格

status：fixed

commit：见本次 `fix(ui): fit page width to reader on open` — 之前打开就用 `snapshot.zoom`（默认 1.0）按原始点尺寸渲染，页面要么偏小要么溢出。`ContinuousView` 新增 `useLayoutEffect`：每个文档首次出现时测量 `.reader` 的 `clientWidth`，回调 `onFitWidth`；`App` 用 `(readerWidth-48)/pageWidthPt` 计算 fit-width 缩放并 `setZoom`（同一文档只 fit 一次，避免切 tab 时覆盖用户手动缩放）。jsdom 下 `clientWidth=0` 自动跳过，测试不受影响；新增 fit-width 单测。

# 主要界面仍然太乱不够清爽

把主界面除了 outline，tab，页面显示区之外的其他元素全部归置到其他入口比如菜单中去，不要摆在主界面上
页面翻页和缩放放到页面显示区的底部去

status：fixed

commit：见本次 `fix(ui): declutter chrome into a menu and float reading controls` — 新增 `Menu` 下拉组件（Open/Open…/Sidebar/Settings/Fullscreen 全部收进去，外部点击与 Escape 自动关闭），顶部只剩一个 "Menu" 按钮；原来的横向 `Toolbar`（翻页/缩放/返回/页码）改为阅读区底部居中的浮动 `.reader-dock` 胶囊。主界面现在只剩 tab、outline、页面、底部控件。单测/e2e 同步更新打开 Menu 的步骤，54 单测 + 10 e2e 全绿。

# 不支持拖拽 pdf 到主界面打开

需要支持这个拖拽 pdf 文件到主界面打开的功能

status：fixed

commit：见本次 `fix(ui): enable drag-and-drop PDF opening` — 拖放逻辑此前已写在 `App.tsx`（`getCurrentWebview().onDragDropEvent`，过滤 `.pdf` 后调用 `open`），但 `tauri.conf.json` 没有显式打开 `dragDropEnabled`。本次在窗口配置显式设 `"dragDropEnabled": true` 确保 Tauri 把 OS 拖放转发给 JS 事件；并补一个单测：mock `@tauri-apps/api/webview` 捕获回调，验证只对 `type=drop` 且后缀 `.pdf` 的路径触发 `open_document`，hover 与非 PDF 路径被忽略。

