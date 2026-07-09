import { useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ContinuousView } from "./components/ContinuousView";
import { Menu } from "./components/Menu";
import { OutlineTree } from "./components/OutlineTree";
import { SettingsPanel } from "./components/SettingsPanel";
import { TabBar } from "./components/TabBar";
import { Toolbar } from "./components/Toolbar";
import { FullscreenControls } from "./components/FullscreenControls";
import { useFullscreen } from "./hooks/useFullscreen";
import { useTabs } from "./hooks/useTabs";
import * as api from "./lib/tauri";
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
  const [showSettings, setShowSettings] = useState(false);
  const [showSidebar, setShowSidebar] = useState(true);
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

  const id = activeTab?.id;
  const snapshot = activeTab?.snapshot;
  const { fullscreen, toggle: toggleFullscreen, exit: exitFullscreen } = useFullscreen();

  // Curated system font list for the picker (design.md:243).
  useEffect(() => {
    api.listFonts().then(setFonts).catch(() => setFonts([]));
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
  // through a ref. Previously the effect depended on `open`, which is recreated
  // whenever `state.tabs` changes; each drop mutated tabs → `open` changed →
  // the effect re-ran and tried to clean up, but the async `unlisten` was still
  // undefined at cleanup time, so stale listeners leaked. One drop then fired
  // every accumulated listener, spawning many tabs and cascading until the app
  // crashed (Bug 4). The ref + mount-once pattern keeps exactly one listener.
  const openRef = useRef(open);
  openRef.current = open;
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
    void selectText(id, page, viewportFor(anchor), viewportFor(focus));
  };

  const handlePick = async () => {
    try {
      const picked = await api.pickPdf();
      if (picked) void open(picked);
    } catch {
      // Dialog plugin unavailable; the path text input still works.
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
    // Reserve the reader's 24px side padding so the page does not touch the
    // edges.
    const target = Math.max(0, readerWidthPx - 48);
    let z = target / pageWidthPt;
    if (!Number.isFinite(z) || z <= 0) return;
    z = Math.max(0.25, Math.min(5, z));
    if (Math.abs(z - activeTab.zoom) < 0.01) return;
    void setZoom(id, z);
  };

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

  /** Start an OS window drag from the custom title bar (Bug 5).
   *
   *  Two mechanisms run together because neither alone is reliable here:
   *  - `data-tauri-drag-region` (set on the header) is Tauri's native delegated
   *    listener, BUT it is defeated by `dragDropEnabled: true`, which we keep
   *    so drag-and-dropping a PDF onto the window still opens it. The OS
   *    intercepts the drag as a potential file-drop gesture.
   *  - The explicit `startDragging()` IPC call is the workaround: it is a
   *    direct command unaffected by dragDropEnabled. It previously failed
   *    silently because `core:window:default` did not grant
   *    `allow-start-dragging`; that permission is now in
   *    `capabilities/default.json`, so the call reaches the OS. A static
   *    import (no dynamic `import()`) keeps it as fast as possible since the
   *    drag must begin within the mousedown gesture.
   *  Interactive children (Menu button/inputs) opt out via `closest`, and the
   *  Menu also carries `data-tauri-drag-region="false"`. */
  const handleTitleBarMouseDown = (e: React.MouseEvent) => {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement;
    if (target.closest("button, input, [role='separator'], .menu-panel")) {
      return;
    }
    getCurrentWindow()
      .startDragging()
      .catch(() => {
        // Outside the Tauri shell (tests); nothing to drag.
      });
  };

  const mobile = api.isAndroid();

  return (
    <div
      className={`app ${fullscreen ? "fullscreen" : ""} ${mobile ? "mobile" : ""}`}
      data-theme={themeAttr}
      style={{
        fontFamily: activeTab?.fontFamily ?? undefined,
        fontSize: activeTab?.uiFontScale
          ? `${activeTab.uiFontScale * 100}%`
          : undefined,
      }}
    >
      {!fullscreen && (
        <header
          className="top-bar"
          {...(mobile
            ? {}
            : {
                "data-tauri-drag-region": true,
                onMouseDown: handleTitleBarMouseDown,
              })}
        >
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
            onToggleSettings={() => {
              setShowSettings((s) => !s);
              setShowSidebar(true);
            }}
          />
        </header>
      )}

      {!fullscreen && (
        <TabBar
          tabs={state.tabs}
          activeId={state.activeId}
          onSwitch={switchTab}
          onClose={closeTab}
        />
      )}

      {state.settingsWarning && (
        <div className="settings-warning" role="alert">
          {state.settingsWarning}
          <button type="button" onClick={clearSettingsWarning} aria-label="dismiss">
            Dismiss
          </button>
        </div>
      )}

      {fullscreen && (
        <FullscreenControls
          onExit={exitFullscreen}
          onZoomIn={() => userZoom((activeTab?.zoom ?? 1) + 0.25)}
          onZoomOut={() => userZoom((activeTab?.zoom ?? 1) - 0.25)}
          onBack={() => id && void back(id)}
          canGoBack={snapshot?.can_go_back ?? false}
        />
      )}

      <div className="main">
        {showSidebar && !fullscreen && (
          <>
            <aside className="sidebar" style={{ width: sidebarWidth }}>
              {showSettings && id ? (
                <SettingsPanel
                  theme={activeTab.theme}
                  background={activeTab.background}
                  fontFamily={activeTab.fontFamily}
                  pdfFontFamily={activeTab.pdfFontFamily}
                  uiFontScale={activeTab.uiFontScale}
                  fonts={fonts}
                  recentFonts={recentFonts}
                  onThemeChange={(theme) => setTheme(id, theme)}
                  onBackgroundChange={(bg) => setBackground(id, bg)}
                  onFontFamilyChange={(font) => setFontFamily(id, font)}
                  onPdfFontFamilyChange={(font) => setPdfFontFamily(id, font)}
                  onUiFontScaleChange={(scale) => setUiFontScale(id, scale)}
                />
              ) : (
                <OutlineTree
                  nodes={activeTab?.outline ?? []}
                  onNavigate={(page) => id && void goTo(id, page)}
                />
              )}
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
          linksByPage={activeTab?.linksByPage ?? {}}
          selection={activeTab?.selection ?? null}
          selectionPage={activeTab?.selectionPage ?? null}
          scrollTarget={activeTab?.scrollTarget ?? null}
          loading={activeTab?.loading ?? false}
          error={activeTab?.error ?? null}
          theme={themeAttr}
          background={activeTab?.background ?? ""}
          recentPaths={recentPaths}
          dock={
            activeTab && !fullscreen ? (
              <Toolbar
                page={activeTab.currentPage}
                pageCount={snapshot?.page_count ?? 0}
                canGoBack={snapshot?.can_go_back ?? false}
                zoom={activeTab.zoom}
                onZoomIn={() => userZoom(activeTab.zoom + 0.25)}
                onZoomOut={() => userZoom(activeTab.zoom - 0.25)}
                onBack={() => id && void back(id)}
                onPrevPage={() => jumpPage(-1)}
                onNextPage={() => jumpPage(1)}
              />
            ) : null
          }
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
          userZoomedRef={userZoomedRef}
        />
      </div>
    </div>
  );
}

export default App;
