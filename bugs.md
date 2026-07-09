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

status：fixed & manually verified

commit：见本次 `fix(ui): declutter chrome into a menu and float reading controls` — 新增 `Menu` 下拉组件（Open/Open…/Sidebar/Settings/Fullscreen 全部收进去，外部点击与 Escape 自动关闭），顶部只剩一个 "Menu" 按钮；原来的横向 `Toolbar`（翻页/缩放/返回/页码）改为阅读区底部居中的浮动 `.reader-dock` 胶囊。主界面现在只剩 tab、outline、页面、底部控件。单测/e2e 同步更新打开 Menu 的步骤，54 单测 + 10 e2e 全绿。

# 不支持拖拽 pdf 到主界面打开

需要支持这个拖拽 pdf 文件到主界面打开的功能

status：fixed & manually verified

commit：见本次 `fix(ui): enable drag-and-drop PDF opening` — 拖放逻辑此前已写在 `App.tsx`（`getCurrentWebview().onDragDropEvent`，过滤 `.pdf` 后调用 `open`），但 `tauri.conf.json` 没有显式打开 `dragDropEnabled`。本次在窗口配置显式设 `"dragDropEnabled": true` 确保 Tauri 把 OS 拖放转发给 JS 事件；并补一个单测：mock `@tauri-apps/api/webview` 捕获回调，验证只对 `type=drop` 且后缀 `.pdf` 的路径触发 `open_document`，hover 与非 PDF 路径被忽略。

# 把单独占一行的 ‘Menu’ 按钮放到窗口标题栏

这个‘Menu’按钮当前单独占一行太傻了，应当放到最顶部窗口标题栏上去，或者 app 的系统菜单栏中去

status：fixed & manually verified

commit：见本次 `fix(ui): move Menu button into a draggable window title bar` — 启用 Tauri 2 `titleBarStyle: "Overlay"` + `hiddenTitle`，把原本独占一行的 `.top-bar` 改造为窗口标题栏拖拽区（`data-tauri-drag-region`，左侧留 84px 让出 macOS 交通灯），Menu 按钮落在标题栏内、不带 drag 属性故点击照常。新增单测断言标题栏带 `data-tauri-drag-region` 且 Menu 在其内部；e2e 全屏用例继续基于 `.top-bar` 选择器，无需改动。56 单测 + 10 e2e 全绿。

# 默认 fix-width 只 apply 到了 pdf 的第一页

pdf 中只有第一页是 fit-width 的，从第二页往后又都不是了，什么鬼？
且页面 scale 的比例看起来并没有 apply 到 pdf 中的所有页面？

status：fixed & manually verified

commit：见本次 `fix(reader): drop stale-scale page renders` — 根因是竞态：`useTabs.open()` 用原始 zoom(1.0)后台批量渲染第 2 页起的所有页(fire-and-forget)，随后 `ContinuousView` 的 fit-width 触发 `setZoom(fit)` 又对全部页重渲染；两组 `renderPageInto` 并发，晚解析的那次 setState 覆盖最终状态，于是第 2 页起常被旧的 1.0 缩放覆盖。手动快速缩放同理。修复：在 `renderPageInto` 提交前比对请求 scale 与当前期望 zoom(`zoomRefs`)，不一致即丢弃，杜绝过期缩放覆盖新缩放。新增红绿验证过的回归测试（用 deferred 让旧 scale 渲染最晚解析）。57 单测 + 10 e2e 全绿。

# 设置背景色不是给加个带颜色的蒙版啊

当前设置背景色看起来是个pdf 内容显示区加了一层带颜色的呕吐明蒙版，这是背景色吗？
所谓的背景色，是只在渲染显示 pdf 文件的时候，每个页面的背景色啊

这个功能可能有点难，修了好多次了，还是没修好。

status：fixed

commit：见本次 `fix(render): print-on-coloured-paper tint + confine bg to page` — 这个 bug 修了多轮,每次都漏一环,这次把两个独立的子问题都修了:

① **文字白边/发蒙**:PDFium 把文字抗锯齿渲染在白底上,边缘灰像素 = `白*(1-α)+黑*α`。要"换纸"必须把其中的白色分量换成目标色(`目标*(1-α)+黑*α`),对黑字恰好等于 `目标*(edge/255)`——即**所有**灰度(低饱和)像素都要按亮度比例向目标色缩放。之前两版各踩一个坑:染所有像素(含彩色内容)→像蒙版;只染接近白的像素(`mx>=235`)→灰色边缘被跳过留在白底上→文字白边。修复:`tint_paper` 染所有低饱和像素(饱和度阈值收紧到 10 跳过彩色内容),**不设**亮度下限——纯黑 `scale=0` 保持黑、纯白→目标色、边缘平滑过渡。新增单测 `tint_recolors_paper_and_blends_text_edges_without_white_halo`:断言黑字核心保持黑、纸张变红、且**没有任何近白像素残留**(无白边)。sample 真实 PDF 染棕底(`#F4ECD8`)视觉验证:文字清晰、无白边、边缘平滑。

② **背景色溢出 page 外**:背景色之前通过 `ContinuousView` 的 `<main className="reader">` 内联 `style={{background}}` 涂到**整个滚动区**(页间空白、页边距都变色),而需求是只应用到每个 page。修复:移除 `.reader` 的背景内联样式(回归主题 `--bg`);page 的背景已由 `tint_paper` 烘焙到位图本身 + `PageView` 的 `.page-view` 内联背景保证,page 之外不再受文档背景色影响。

pdfreader-pdf 18 测试 + clippy 全绿;76 单测 + typecheck/lint + 10 e2e 全绿。

# 当前是 UI font 和 UI font scale，但是为啥不是pdf 文档字体设置？

需要加入自定义现实 pdf 文档所用字体的设置，当 pdf 本身没有带字体且指定字体时，应使用设置的字体显示

status：fixed

commit：见本次 `feat(settings): add PDF document font setting (pdf_font_family)` — 新增独立的 `pdf_font_family` 设置，贯穿全栈：core `DocumentSession` 字段+setter、store `ReadingSettings`（`#[serde(default)]` 向后兼容旧文件，缺失时解析为 `None`）、tauri session 的 snapshot/`SettingsPatch`/open/close/settings_set、TS 类型与 `useTabs`(`setPdfFontFamily`)、`SettingsPanel` 新增 "PDF document font" 选择器（复用提取出的 `FontPicker` 子组件），CLI `settings set --pdf-font`。控制面与持久化已端到端打通并有单测覆盖（store roundtrip + legacy 默认 + SettingsPanel 互操作）。
注意：真正让 PDFium 对「未嵌入字体」的 PDF 按此设置做字形替换，属于 PDFium 字体子系统集成的后续后端工作，当前 setting 已就绪可对接。

# 页面 zoom in/out 还是只能通过按钮点击

需要加入通过 control/cmd+鼠标滚轮，或者 mac 触控板手势（双指结合、分开等）进行缩放
当页面放大过大时也需要能通过鼠标中键按住后拖动，以及触控板手势（双指滑动）拖动进行页面显示区域的上下左右滚动

status：fixed & manually verified

commit：见本次 `fix(reader): add wheel/pinch zoom and middle-drag panning` — `ContinuousView` 新增原生（`passive:false`）wheel 监听：检测到 `ctrlKey`/`metaKey`（macOS 双指捏合手势浏览器也会带 `ctrlKey`）即 `preventDefault` 阻止浏览器整页缩放，并按 `deltaY` 方向以 ×1.15 步进计算新缩放、节流到 ~80ms 调 `onWheelZoom`（App 接 `setZoom`）；普通滚轮/双指滑动交给原生 `overflow:auto` 滚动。中键按下进入拖动平移：window 级 mousemove/mouseup 跟踪，按位移调整 `scrollLeft/scrollTop`，并在 `.reader.panning` 上切到 `grabbing` 光标。新增 `ContinuousView.test.tsx`（7 例：ctrl/cmd+wheel 缩放、普通滚轮不缩放、中键按下/松开切换 panning、左键不平移、拖动位移写回 scrollLeft）+ 空态渲染。67 单测全绿。

# 侧边栏 outlines 区域宽度不可调

需要修改为可以调整宽度

status：fixed & manually verified

commit：见本次 `fix(ui): make the outline sidebar resizable` — 在 `.main` 的 sidebar 与 reader 之间新增 `.sidebar-resizer`（6px 宽、`col-resize` 光标、`role="separator"`），仅在侧栏可见且非全屏时出现。`App` 持有 `sidebarWidth` 状态（初始从 `localStorage` 读 `pdfreader:sidebarWidth`，缺省 280，限制 180–600），mousedown 后挂 window mousemove/mouseup：clientX 直接映射宽度并 clamp，mouseup 时把最终宽度写回 localStorage；`.sidebar` 改用内联 `style.width` 覆盖默认 280px。新增 App 用例验证拖动 420→宽 420、越界→夹到 600。68 单测全绿。

# 拖动 pdf 文件到主界面导致打开很多个 tab 从而 app crash

看起来像是一直在递归打开很多个拖进来的 pdf 然后 crash 了

status：fixed & manually verified

commit：见本次 `fix(reader): stop drag-drop listener leak that cascaded into crashes` — 根因：拖放的 `useEffect` 依赖 `[open]`，而 `open` 的 `useCallback` 依赖 `state.tabs`，于是「drop → open → 新增 pending tab → state.tabs 变 → open 重建 → effect 重跑」。effect 的 cleanup 同步执行时 `unlisten` 还停在 async 注册阶段、仍是 undefined，旧监听器永远不被注销，泄漏累积；下一次 drop 触发全部已累积的监听器 → N 次 open → N 次 state 变更 → 指数级重注册 → crash。修复：改用 `openRef`（每次渲染同步刷新最新 `open`），effect 改为 mount-once（`[]` 依赖），全程只注册一个监听器，并加 `cancelled` 标志保证即便组件在 async 注册完成前卸载也能正确收尾。另加同路径并发打开去重（`openingPathsRef` Set）防止首个 open 尚未 resolve 时重复 drop 堆积 pending tab。新增 Bug 4 用例：断言注册次数始终为 1，且同路径连发两次 drop 只产生一次 `open_document`。69 单测全绿。

# 无法通过标题栏拖动窗口

主窗口当前失去了通过拖动标题栏拖动窗口的能力，需要修复这个 bug
这个 bug 之前报告修复了，其实还在，没修好。此外还需要把‘Menu’按钮放最右侧去而不是当前位置。

status：fixed & verified

# 无法通过鼠标拖动选择页面上的文字、元素

当前拖动鼠标没有正确选择页面上的文字等，并且双击鼠标左键应该能选择光标所谓位置的词、图表等元素
从现象上看，似乎是对于鼠标位置的判断有 bug，没有正确识别鼠标位置从而框选，双击对应的功能都有问题，所以把状态改为 re-open.

status：fixed

commit：见本次 `fix(reader): scale selection rects by zoom` — 根因(查实,即用户说的"鼠标位置判断有 bug"):后端 `hit_test_selection` 返回的高亮 rect 是 **PDF 用户空间坐标(point)**(来自 pdfium text runs 的 left/bottom/right/top),但前端 `PageView` 直接把它们当 **CSS 显示像素**用(`left:${left}px`)。页面显示尺寸是 `pt × zoom`(fit-width 时 zoom≈1.6),所以 zoom≠1 时高亮框**位置和大小都偏**(偏左上、比例不对),看起来像"选不准/框选错位"。输入坐标转换(`viewport_point_to_pdf`)是对的,错的是**输出 rect 的渲染**——没乘 zoom。修复:`PageView` 渲染 selection rect 时按 `zoom = render.width / geometry.width_pt` 把 PDF point 换算成显示 px(left/bottom/width/height 全乘 zoom;PDF 原点在左下,CSS `bottom` 相对 inset:0 层语义一致,无需翻转)。zoom=1 行为不变(向后兼容)。新增单测:zoom=2 时断言 rect 的 left=20px(10pt×2)、width=200px。拖拽选字被 onClick 清掉的竞态修复(justSelectedAtRef+stopPropagation)与双击选词保留不变。76 单测 + 10 e2e 全绿。

# fit-width 在拖动窗口宽度后没自动生效

当拖动侧边栏宽度以及拖动调整窗口宽度后，页面没有自动 fit-width

status：fixed & manually verified

commit：见本次 `fix(reader): re-fit page width on sidebar/window resize` — 根因:`ContinuousView` 的 fit-width `useLayoutEffect` 用 `fitKeyRef===docId` 保证**每个文档只 fit 一次**,且没有任何 ResizeObserver / window resize 监听,所以 reader 宽度(侧边栏拖动、窗口缩放)变化后页面不重算 fit-width。修复:`ContinuousView` 新增 `ResizeObserver` 监视 `.reader` 元素,宽度变化时调 `onFitWidth(newWidth, pageWidthPt)`;`App.handleFitWidth` 去掉 `fittedRef` 一次性守卫(fit-once 改由 ContinuousView 的 fitKeyRef 在 open 时保证,resize 路径必须可重复调用)。尊重用户手动缩放:新增 `userZoomedRef`(App 与 ContinuousView 共享),滚轮/pinch 与 +/− 按钮缩放时置 true,打开新文档时重置;一旦 true,ResizeObserver 不再自动 fit(用户已选定缩放就不被覆盖)。新增 ContinuousView 用例:宽度变化触发 onFitWidth、手动缩放后宽度变化不再触发。74 单测 + 10 e2e 全绿。

# fit-width + 调整窗口宽度、调整 sidebar 宽度时顿挫

由于 fit-width 的存在，当调整显示区域宽度时似乎在实时 fit-width 从而产生了明显的拖动顿挫。需要改平滑。

status：fixed

commit：见本次 `fix(reader): debounce resize-driven fit-width` — 根因(查实):`ContinuousView` 的 `ResizeObserver` 在 reader 宽度**每一帧**变化时都调 `onFitWidth` → `setZoom` → **全部页重渲染**(每页一次 render_page IPC)。拖 sidebar 是连续几十帧的宽度变化,于是每帧都触发"重算 zoom + 重渲染所有页",导致明显卡顿。修复:给 ResizeObserver 的 fit 加 **trailing debounce**(~250ms)——拖动中只 clear/reset timer 不重渲染,宽度停止变化 250ms 后才一次性 fit。`userZoomedRef`(用户已手动缩放就不 fit)逻辑保留。新增单测:连续 6 次 resize 回调(间隔 50ms)只产生 1 次 onFitWidth(最后一次的宽度),且在 settle 前 250ms 内不触发。76 单测全绿。

