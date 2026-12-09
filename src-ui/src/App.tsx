import { useCallback, useEffect, useRef, useState } from "react";
import { ContinuousView } from "./components/ContinuousView";
import { Menu } from "./components/Menu";
import { OutlineTree } from "./components/OutlineTree";
import { SettingsDialog } from "./components/SettingsDialog";
import { TabBar } from "./components/TabBar";
import { Toolbar } from "./components/Toolbar";
import { FullscreenControls } from "./components/FullscreenControls";
import { useFullscreen } from "./hooks/useFullscreen";
import { useTabs } from "./hooks/useTabs";
import { useVocabulary } from "./hooks/useVocabulary";
import * as api from "./lib/tauri";
import { formatError } from "./lib/errors";
import { documentName } from "./lib/path";
import type { RecentDocument } from "./lib/types";

function App() {
  const {
    state,
    activeTab,
    open,
    closeTab,
    switchTab,
    goTo,
    back,
    setZoom,
    setTheme,
    setBackground,
    setForeground,
    setVisibleRange,
    setFontFamily,
    setPdfFontFamily,
    setUiFontScale,
    selectText,
    clearSelection,
    copySelection,
    openExternal,
    clearSettingsWarning,
    setCurrentPage,
    scrollToPage,
    consumeScrollTarget,
  } = useTabs();
  const [path, setPath] = useState("");
  const [pickerError, setPickerError] = useState<string | null>(null);
  const [showSettings, setShowSettings] = useState(false);
  // On a narrow phone the outline sidebar would eat most of the screen (280px
  // vs a ~360px viewport), leaving the reader too narrow for a usable fit-width
  // zoom. Default it closed there; the user can re-open it via the floating
  // button, and it then overlays the reader instead of squeezing it (see CSS).
  const mobile = api.isAndroid();
  const [showSidebar, setShowSidebar] = useState(!mobile);
  const [sidebarWidth, setSidebarWidth] = useState<number>(() => {
    if (typeof localStorage === "undefined") return 280;
    const saved = localStorage.getItem("pdfreader:sidebarWidth");
    const n = saved ? parseInt(saved, 10) : NaN;
    return Number.isFinite(n) && n >= 180 && n <= 600 ? n : 280;
  });
  const sidebarWidthRef = useRef(sidebarWidth);
  sidebarWidthRef.current = sidebarWidth;
  const [recent, setRecent] = useState<RecentDocument[]>([]);
  const [fonts, setFonts] = useState<string[]>([]);
  const [recentFonts, setRecentFonts] = useState<string[]>([]);
  /** True once the user manually zooms (wheel/pinch or the +/− buttons).
   *  While false, ContinuousView re-fits the page width when the reader is
   *  resized (sidebar drag / window resize); once true it respects the chosen
   *  zoom. Reset when a document opens (Bug: resize 后 fit-width 不自动生效). */
  const userZoomedRef = useRef(false);
  /** Latest reader content-box size (CSS px), kept in sync by ContinuousView
   *  so the toolbar's fit-width / fit-page buttons can compute the target zoom
   *  without needing a ref into the reader element. */
  const readerSizeRef = useRef({ width: 0, height: 0 });

  const id = activeTab?.id;
  const snapshot = activeTab?.snapshot;
  const currentGeometry = activeTab
    ? activeTab.geometriesByPage[activeTab.currentPage] ?? snapshot?.geometry
    : undefined;
  const vocabulary = useVocabulary(activeTab?.selection?.text);
  const { fullscreen, toggle: toggleFullscreen, exit: exitFullscreen } = useFullscreen();

  // Curated system font list for the picker (design.md:243).
  useEffect(() => {
    api.listFonts().then(setFonts).catch(() => setFonts([]));
  }, []);

  // `open` is recreated whenever `state.tabs` changes (its `useCallback` deps
  // include the tabs array). Mount-once effects that call `open` would otherwise
  // capture a stale first render's `open` and miss later tab state, so they read
  // it through this ref instead (drag-drop, and the macOS open-files handler).
  const openRef = useRef(open);
  openRef.current = open;

  // macOS "Open With" / double-click: the OS sends the PDF path as a
  // `open-files` event (forwarded by the Rust RunEvent::Opened handler).
  // Open each PDF in its own tab.
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    (async () => {
      try {
        const { listen } = await import("@tauri-apps/api/event");
        unlisten = await listen<string[]>("open-files", (event) => {
          for (const p of event.payload) {
            if (p.toLowerCase().endsWith(".pdf")) void openRef.current(p);
          }
        });
        // Cold-start race: macOS fires `RunEvent::Opened` before the webview
        // finishes loading, so the emit above reached no listener. The backend
        // caches those paths; drain them now that our listener is registered.
        try {
          const pending = await api.getPendingOpenFiles();
          for (const p of pending) {
            if (p.toLowerCase().endsWith(".pdf")) void openRef.current(p);
          }
        } catch {
          // Older backend without the command, or outside the Tauri shell.
        }
      } catch {
        // Not in the Tauri shell (tests); no-op.
      }
    })();
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  // Track recently-used font families per session for the picker's Recent
  // optgroup. Surfaces the active tab's family plus any previously chosen.
  useEffect(() => {
    const current = activeTab?.fontFamily;
    if (!current) return;
    setRecentFonts((prev) =>
      [current, ...prev.filter((f) => f !== current)].slice(0, 5),
    );
  }, [activeTab?.fontFamily]);

  // Load the recent-documents list for the App Shell entry point
  // (design.md:182-186,359). Fails harmlessly outside the Tauri shell.
  useEffect(() => {
    api
      .listRecent()
      .then(setRecent)
      .catch(() => setRecent([]));
  }, [state.tabs.length]);

  // Drag-and-drop file opening (design.md:183). Tauri 2 surfaces webview drag
  // events via getCurrentWebview().onDragDropEvent; outside the shell the call
  // rejects and we skip wiring.
  //
  // The listener is registered ONCE (mount-only) and reads the latest `open`
  // through `openRef` (declared above, near the open-files effect). Previously
  // the effect depended on `open`, which is recreated whenever `state.tabs`
  // changes; each drop mutated tabs → `open` changed → the effect re-ran and
  // tried to clean up, but the async `unlisten` was still undefined at cleanup
  // time, so stale listeners leaked. One drop then fired every accumulated
  // listener, spawning many tabs and cascading until the app crashed (Bug 4).
  // The ref + mount-once pattern keeps exactly one listener.
  const openingPathsRef = useRef<Set<string>>(new Set());
  useEffect(() => {
    // Drag-and-drop file opening is a desktop affordance; on Android there is
    // no webview drag-drop surface (files are picked via the Menu / a picker).
    if (api.isAndroid()) return;
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    (async () => {
      try {
        const { getCurrentWebview } = await import("@tauri-apps/api/webview");
        const webview = getCurrentWebview();
        const stop = await webview.onDragDropEvent((event) => {
          if (event.payload.type !== "drop") return;
          const paths: unknown = (event.payload as { paths?: unknown }).paths;
          if (!Array.isArray(paths)) return;
          for (const p of paths) {
            if (typeof p !== "string" || !p.toLowerCase().endsWith(".pdf")) {
              continue;
            }
            // Defensive dedupe: if the same path is already being opened
            // (e.g. duplicate drop events), skip so we don't stack pending
            // tabs before the backend path-dedup resolves.
            if (openingPathsRef.current.has(p)) continue;
            openingPathsRef.current.add(p);
            void openRef.current(p).finally(() => {
              openingPathsRef.current.delete(p);
            });
          }
        });
        if (cancelled) {
          // Registered after the component unmounted/effect tore down; undo.
          stop();
        } else {
          unlisten = stop;
        }
      } catch {
        // Not in a Tauri shell (tests); drag-drop is unavailable.
      }
    })();
    return () => {
      cancelled = true;
      if (unlisten) unlisten();
    };
  }, []);

  const handleSelect = (
    page: number,
    anchor: { x: number; y: number },
    focus: { x: number; y: number },
    viewport: { width: number; height: number },
  ) => {
    if (!id || !snapshot) return;
    const viewportFor = (p: { x: number; y: number }) => ({
      page,
      x: p.x,
      y: p.y,
      zoom: activeTab.zoom,
      viewport_width: viewport.width,
      viewport_height: viewport.height,
    });
    // Double-click sends anchor == focus (zero-area). Treat that as a word
    // selection and auto-copy the word to the clipboard.
    const isWordSelect = anchor.x === focus.x && anchor.y === focus.y;
    void selectText(
      id,
      page,
      viewportFor(anchor),
      viewportFor(focus),
      isWordSelect,
    );
  };

  const handlePick = async () => {
    setPickerError(null);
    try {
      // Android: the `plugin-dialog` SAF picker crashes on launch with an
      // unregistered ActivityResultLauncher (tauri#15506), so use the dedicated
      // `pick_pdf` command which shows the picker via an eagerly-registered
      // launcher and returns a cache file path in one shot. Desktop uses the
      // native dialog directly.
      const path = api.isAndroid()
        ? await api.pickPdfAndroid()
        : await api.pickPdf();
      if (path) void open(path);
    } catch (err) {
      setPickerError(`Could not open the selected PDF. ${formatError(err)}`);
    }
  };

  /** Jump to an adjacent page locally (continuous scroll — no back-stack
   *  entry, design.md:558). */
  const jumpPage = (delta: number) => {
    if (!id || !activeTab) return;
    const total = activeTab.snapshot.page_count;
    if (total <= 0) return;
    const next = Math.max(1, Math.min(total, activeTab.currentPage + delta));
    if (next !== activeTab.currentPage) {
      scrollToPage(id, next);
    }
  };

  // Keyboard page navigation (design.md:719). In continuous mode this advances
  // the current page locally without entering the navigation back-stack.
  useEffect(() => {
    const handleKey = (e: KeyboardEvent) => {
      if (!id || !snapshot) return;
      const target = e.target as HTMLElement;
      if (
        target.tagName === "INPUT" ||
        target.tagName === "TEXTAREA" ||
        target.isContentEditable
      ) {
        return;
      }
      if (e.key === "Escape") {
        if (id && activeTab?.selection) {
          clearSelection(id);
        }
        return;
      }
      if (e.key === "PageDown" || e.key === "ArrowDown" || e.key === "ArrowRight") {
        e.preventDefault();
        jumpPage(1);
      } else if (e.key === "PageUp" || e.key === "ArrowUp" || e.key === "ArrowLeft") {
        e.preventDefault();
        jumpPage(-1);
      }
    };
    window.addEventListener("keydown", handleKey);
    return () => window.removeEventListener("keydown", handleKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id, snapshot, activeTab?.selection, activeTab?.currentPage, clearSelection]);

  const themeAttr = activeTab?.theme ?? "light";
  const recentPaths = recent.map((r) => r.path);

  const handleFitWidth = (readerWidthPx: number, pageWidthPt: number) => {
    if (!id || !activeTab || pageWidthPt <= 0) return;
    // The fit-once-per-open guard lives in ContinuousView (fitKeyRef); this
    // handler must stay re-callable so the ResizeObserver can re-fit on
    // sidebar/window resize (Bug: resize 后 fit-width 不自动生效). ContinuousView
    // already skips the resize re-fit once the user has manually zoomed.
    // `readerWidthPx` is the reader's clientWidth, which already EXCLUDES the
    // CSS horizontal padding — so use nearly all of it. Only a 2px margin so
    // the page edge isn't flush against the scrollbar.
    const target = Math.max(0, readerWidthPx - 2);
    let z = target / pageWidthPt;
    if (!Number.isFinite(z) || z <= 0) return;
    z = Math.max(0.25, Math.min(5, z));
    // Skip if the recomputed zoom is within ~5% of the current one. During the
    // initial mount the reader width wobbles by a few px as layout settles, and
    // each distinct zoom triggers a full re-render of the visible pages — the
    // < 0.01 threshold let through two near-identical fits (e.g. 0.574 then
    // 0.601), needlessly rendering page 1 twice. 5% is invisible to the eye
    // but collapses the wobble to a single render.
    const cur = activeTab.zoom;
    if (cur > 0 && Math.abs(z - cur) / cur < 0.05) return;
    void setZoom(id, z);
  };

  /** Stable callback for ContinuousView to report the visible page range.
   *  Must be useCallback (not inline) so ContinuousView's layout effect doesn't
   *  re-fire on every render. */
  const handleVisibleRangeChange = useCallback(
    (first: number, last: number) => {
      if (id) setVisibleRange(id, first, last);
    },
    [id, setVisibleRange],
  );

  /** Fit the whole page (width AND height) inside the reader, choosing the
   *  smaller of the width/height scales so nothing overflows. Reads the latest
   *  reader size from `readerSizeRef` (kept current by ContinuousView). */
  const handleFitPage = () => {
    if (!id || !activeTab) return;
    userZoomedRef.current = true;
    const pageWidthPt = currentGeometry?.width_pt ?? 0;
    const pageHeightPt = currentGeometry?.height_pt ?? 0;
    if (pageWidthPt <= 0 || pageHeightPt <= 0) return;
    const { width: rw, height: rh } = readerSizeRef.current;
    if (rw <= 0 || rh <= 0) return;
    // rw/rh are clientWidth/clientHeight, which already exclude the CSS
    // padding — only a tiny aesthetic margin is needed.
    const zW = (rw - 2) / pageWidthPt;
    const zH = (rh - 2) / pageHeightPt;
    let z = Math.min(zW, zH);
    if (!Number.isFinite(z) || z <= 0) return;
    z = Math.max(0.25, Math.min(5, z));
    if (Math.abs(z - activeTab.zoom) < 0.01) return;
    void setZoom(id, z);
  };

  /** Toolbar "fit width" — reads the latest reader width so it works from the
   *  button (not just from the ContinuousView open/resize callbacks). */
  const handleFitWidthButton = () => {
    if (!id || !activeTab) return;
    userZoomedRef.current = true;
    handleFitWidth(readerSizeRef.current.width, currentGeometry?.width_pt ?? 0);
  };

  /** Stable callback: ContinuousView reports its content-box size so the
   *  toolbar fit buttons can compute target zooms. Updates a ref only (no
   *  re-render), so it is safe to keep stable via useCallback. */
  const handleReaderSize = useCallback((width: number, height: number) => {
    readerSizeRef.current = { width, height };
  }, []);

  /** Apply a manual zoom (buttons, wheel/pinch) and record that the user has
   *  chosen one, so auto fit-width-on-resize stops overriding it (Bug: resize
   *  后 fit-width 不自动生效). */
  const userZoom = (next: number) => {
    if (!id) return;
    userZoomedRef.current = true;
    void setZoom(id, next);
  };

  /** Begin dragging the sidebar resizer (Bug 3). The sidebar is docked to the
   *  left edge so the pointer's clientX maps directly to its width. Window-
   *  level listeners keep tracking the drag past the resizer hit area and
   *  persist the final width to localStorage. */
  const startSidebarResize = (e: React.MouseEvent) => {
    e.preventDefault();
    const clamp = (w: number) => Math.max(180, Math.min(600, w));
    const onMove = (ev: MouseEvent) => {
      const w = clamp(ev.clientX);
      sidebarWidthRef.current = w;
      setSidebarWidth(w);
    };
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      try {
        localStorage.setItem(
          "pdfreader:sidebarWidth",
          String(sidebarWidthRef.current),
        );
      } catch {
        // localStorage unavailable (private mode); keep in-memory width only.
      }
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  /** Title-bar window dragging uses Tauri's native `data-tauri-drag-region`
   *  attribute (Bug 5). The runtime injects a document-level mousedown listener
   *  (drag.js) that, for clicks on drag-region elements, invokes the
   *  `plugin:window|start_dragging` IPC — the SAME path an explicit JS call
   *  would take, but the native handler also covers double-click-to-maximize
   *  and auto-skips BUTTON/INPUT/A elements. It is delegated on `document`, so
   *  it survives React re-renders.
   *
   *  The one real requirement is the `core:window:allow-start-dragging` ACL
   *  permission (in capabilities/default.json); without it the IPC is denied
   *  and the window never moves. `dragDropEnabled` (kept for drag-and-drop PDF
   *  opening) is a separate NSDraggingDestination code path and does not
   *  interfere. Interactive children opt out via `data-tauri-drag-region=
   *  "false" (Menu.tsx). */
  const readingControls = activeTab ? (
    <Toolbar
      page={activeTab.currentPage}
      pageCount={snapshot?.page_count ?? 0}
      canGoBack={snapshot?.can_go_back ?? false}
      zoom={activeTab.zoom}
      onZoomIn={() => userZoom(activeTab.zoom + 0.25)}
      onZoomOut={() => userZoom(activeTab.zoom - 0.25)}
      onFitWidth={handleFitWidthButton}
      onFitPage={handleFitPage}
      onBack={() => id && void back(id)}
      onPrevPage={() => jumpPage(-1)}
      onNextPage={() => jumpPage(1)}
    />
  ) : null;

  const desktopMenu = (
    <Menu
      path={path}
      onPathChange={setPath}
      onOpenPath={() => void open(path)}
      onOpenFile={handlePick}
      canOpen={!!path && !activeTab?.loading}
      hasDocument={!!snapshot}
      showSidebar={showSidebar}
      onToggleSidebar={() => setShowSidebar((s) => !s)}
      onToggleFullscreen={() => void toggleFullscreen()}
      showSettings={showSettings}
      onToggleSettings={() => setShowSettings((s) => !s)}
    />
  );
  const desktopTabs = (
    <TabBar
      tabs={state.tabs}
      activeId={state.activeId}
      onSwitch={switchTab}
      onClose={closeTab}
    />
  );

  return (
    <div
      className={`app ${fullscreen || mobile ? "fullscreen" : ""} ${mobile ? "mobile" : ""}`}
      data-theme={themeAttr}
      style={{
        fontFamily: activeTab?.fontFamily ?? undefined,
        fontSize: activeTab?.uiFontScale
          ? `${activeTab.uiFontScale * 100}%`
          : undefined,
      }}
    >
      {!fullscreen && !mobile && (api.isWindows() ? (
        <div className="tab-row">
          {desktopTabs}
          {desktopMenu}
        </div>
      ) : (
        <>
          <header className="top-bar" data-tauri-drag-region>
            {desktopMenu}
          </header>
          {desktopTabs}
        </>
      ))}

      {mobile && (
        <Menu
          floating
          path={path}
          onPathChange={setPath}
          onOpenPath={() => void open(path)}
          onOpenFile={handlePick}
          canOpen={!!path && !activeTab?.loading}
          hasDocument={!!snapshot}
          showSidebar={showSidebar}
          onToggleSidebar={() => setShowSidebar((s) => !s)}
          showSettings={showSettings}
          onToggleSettings={() => setShowSettings((s) => !s)}
          documentSwitcher={{
            documents: state.tabs.map((tab) => ({
              id: tab.id,
              title: documentName(tab.snapshot.path),
            })),
            activeId: state.activeId,
            onSwitch: switchTab,
            onClose: closeTab,
          }}
          readingControls={readingControls}
        />
      )}

      {pickerError && (
        <div className="settings-warning" role="alert">
          {pickerError}
          <button type="button" onClick={() => void handlePick()}>
            Choose PDF again
          </button>
          <button type="button" onClick={() => setPickerError(null)}>
            Dismiss
          </button>
        </div>
      )}

      {state.settingsWarning && (
        <div className="settings-warning" role="alert">
          {state.settingsWarning}
          <button type="button" onClick={clearSettingsWarning} aria-label="dismiss">
            Dismiss
          </button>
        </div>
      )}

      {fullscreen && !mobile && (
        <FullscreenControls
          onExit={exitFullscreen}
          onZoomIn={() => userZoom((activeTab?.zoom ?? 1) + 0.25)}
          onZoomOut={() => userZoom((activeTab?.zoom ?? 1) - 0.25)}
          onBack={() => id && void back(id)}
          canGoBack={snapshot?.can_go_back ?? false}
        />
      )}

      <div className="main">
        {showSidebar && (!fullscreen || mobile) && (
          <>
            <aside className="sidebar" style={{ width: sidebarWidth }}>
              <button
                type="button"
                className="sidebar-close"
                aria-label="Close sidebar"
                title="Close sidebar"
                onClick={() => setShowSidebar(false)}
              >
                ✕
              </button>
              <OutlineTree
                nodes={activeTab?.outline ?? []}
                onNavigate={(page) => id && void goTo(id, page)}
              />
            </aside>
            <div
              className="sidebar-resizer"
              role="separator"
              aria-orientation="vertical"
              aria-label="resize sidebar"
              onMouseDown={startSidebarResize}
            />
          </>
        )}
        <ContinuousView
          hasDocument={!!activeTab}
          docId={id ?? null}
          pageCount={snapshot?.page_count ?? 0}
          currentPage={activeTab?.currentPage ?? 0}
          pageWidthPt={snapshot?.geometry.width_pt ?? 0}
          pageHeightPt={snapshot?.geometry.height_pt ?? 0}
          zoom={activeTab?.zoom ?? 1}
          renders={activeTab?.renders ?? {}}
          geometriesByPage={activeTab?.geometriesByPage ?? {}}
          linksByPage={activeTab?.linksByPage ?? {}}
          selection={activeTab?.selection ?? null}
          selectionPage={activeTab?.selectionPage ?? null}
          scrollTarget={activeTab?.scrollTarget ?? null}
          readingPosition={activeTab?.readingPosition}
          loading={activeTab?.loading ?? false}
          error={activeTab?.error ?? null}
          theme={themeAttr}
          background={activeTab?.background ?? ""}
          recentPaths={recentPaths}
          dock={!fullscreen && !mobile ? readingControls : null}
          onSelectStart={() => id && clearSelection(id)}
          onSelect={handleSelect}
          onNavigateLink={(page) => id && void goTo(id, page)}
          onOpenExternalLink={(url) => void openExternal(url)}
          onCurrentPageChange={(page) => id && setCurrentPage(id, page)}
          onConsumeScrollTarget={() => id && consumeScrollTarget(id)}
          onClearSelection={() => id && clearSelection(id)}
          onOpenRecent={(p) => void open(p)}
          onCopy={() => id && void copySelection(id)}
          onFitWidth={handleFitWidth}
          onWheelZoom={(z) => id && void setZoom(id, z)}
          copyFeedback={activeTab?.copyFeedback ?? null}
          vocabularyEntry={vocabulary.entry}
          vocabularyStatus={vocabulary.status}
          vocabularyError={vocabulary.error}
          onAddVocabulary={() => void vocabulary.addSelected()}
          userZoomedRef={userZoomedRef}
          onReaderSize={handleReaderSize}
          onVisibleRangeChange={handleVisibleRangeChange}
        />
        {!showSidebar && !fullscreen && !mobile && (
          <button
            type="button"
            className="sidebar-fab"
            aria-label="Open sidebar"
            title="Open sidebar"
            onClick={() => setShowSidebar(true)}
          >
            ☰
          </button>
        )}
      </div>

      {showSettings && id && (
        <SettingsDialog
          theme={activeTab.theme}
          background={activeTab.background}
          foreground={activeTab.foreground}
          fontFamily={activeTab.fontFamily}
          pdfFontFamily={activeTab.pdfFontFamily}
          uiFontScale={activeTab.uiFontScale}
          fonts={fonts}
          recentFonts={recentFonts}
          onThemeChange={(theme) => setTheme(id, theme)}
          onBackgroundChange={(bg) => setBackground(id, bg)}
          onForegroundChange={(fg) => setForeground(id, fg)}
          onFontFamilyChange={(font) => setFontFamily(id, font)}
          onPdfFontFamilyChange={(font) => setPdfFontFamily(id, font)}
          onUiFontScaleChange={(scale) => setUiFontScale(id, scale)}
          onClose={() => setShowSettings(false)}
        />
      )}
    </div>
  );
}

export default App;
