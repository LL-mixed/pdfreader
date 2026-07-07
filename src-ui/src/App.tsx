import { useState } from "react";
import { OutlineTree } from "./components/OutlineTree";
import { PageView } from "./components/PageView";
import { SettingsPanel } from "./components/SettingsPanel";
import { TabBar } from "./components/TabBar";
import { Toolbar } from "./components/Toolbar";
import { FullscreenControls } from "./components/FullscreenControls";
import { useFullscreen } from "./hooks/useFullscreen";
import { useTabs } from "./hooks/useTabs";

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
    setUiFontScale,
    selectText,
    clearSelection,
    copySelection,
    openExternal,
  } = useTabs();
  const [path, setPath] = useState("");
  const [showSettings, setShowSettings] = useState(false);

  const id = activeTab?.id;
  const snapshot = activeTab?.snapshot;
  const { fullscreen, toggle: toggleFullscreen, exit: exitFullscreen } = useFullscreen();

  const handleSelect = (
    anchor: { x: number; y: number },
    focus: { x: number; y: number },
  ) => {
    if (!id || !snapshot) return;
    const viewportFor = (p: { x: number; y: number }) => ({
      page: snapshot.current_page,
      x: p.x,
      y: p.y,
      zoom: activeTab.zoom,
      viewport_width: snapshot.geometry.width_pt * activeTab.zoom,
      viewport_height: snapshot.geometry.height_pt * activeTab.zoom,
    });
    void selectText(id, viewportFor(anchor), viewportFor(focus));
  };

  return (
    <div
      className={`app ${fullscreen ? "fullscreen" : ""}`}
      style={{ fontFamily: activeTab?.fontFamily ?? undefined }}
    >
      {!fullscreen && (
        <header className="top-bar">
          <input
            type="text"
            aria-label="pdf path"
            placeholder="/path/to/file.pdf"
            value={path}
            onChange={(e) => setPath(e.target.value)}
          />
          <button
            type="button"
            onClick={() => void open(path)}
            disabled={!path || activeTab?.loading}
          >
            Open
          </button>
          <button
            type="button"
            onClick={() => void toggleFullscreen()}
            disabled={!snapshot}
          >
            Fullscreen
          </button>
          <button
            type="button"
            onClick={() => setShowSettings((s) => !s)}
            disabled={!snapshot}
            aria-pressed={showSettings}
          >
            Settings
          </button>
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

      {activeTab && !fullscreen && (
        <Toolbar
          page={snapshot?.current_page ?? 0}
          pageCount={snapshot?.page_count ?? 0}
          canGoBack={snapshot?.can_go_back ?? false}
          zoom={activeTab.zoom}
          onZoomIn={() => id && void setZoom(id, activeTab.zoom + 0.25)}
          onZoomOut={() => id && void setZoom(id, activeTab.zoom - 0.25)}
          onBack={() => id && void back(id)}
        />
      )}

      {fullscreen && (
        <FullscreenControls
          onExit={exitFullscreen}
          onZoomIn={() => id && void setZoom(id, (activeTab?.zoom ?? 1) + 0.25)}
          onZoomOut={() => id && void setZoom(id, (activeTab?.zoom ?? 1) - 0.25)}
          onBack={() => id && void back(id)}
          canGoBack={snapshot?.can_go_back ?? false}
        />
      )}

      <div className="main">
        {!fullscreen && (
          <aside className="sidebar">
            {showSettings && id ? (
              <SettingsPanel
                theme={activeTab.theme}
                background={activeTab.background}
                fontFamily={activeTab.fontFamily}
                uiFontScale={activeTab.uiFontScale}
                onThemeChange={(theme) => setTheme(id, theme)}
                onBackgroundChange={(bg) => setBackground(id, bg)}
                onFontFamilyChange={(font) => setFontFamily(id, font)}
                onUiFontScaleChange={(scale) => setUiFontScale(id, scale)}
              />
            ) : (
              <OutlineTree
                nodes={activeTab?.outline ?? []}
                onNavigate={(page) => id && void goTo(id, page)}
              />
            )}
          </aside>
        )}
        <main
          className="reader"
          style={{ background: activeTab?.background }}
          data-theme={activeTab?.theme}
          onClick={() => id && clearSelection(id)}
        >
          <PageView
            render={activeTab?.render ?? null}
            selection={activeTab?.selection ?? null}
            links={activeTab?.links ?? []}
            geometry={snapshot?.geometry ?? null}
            loading={activeTab?.loading ?? false}
            error={activeTab?.error ?? null}
            onSelectStart={() => id && clearSelection(id)}
            onSelect={handleSelect}
            onNavigateLink={(page) => id && void goTo(id, page)}
            onOpenExternalLink={(url) => void openExternal(url)}
          />
          {activeTab?.selection && id && (
            <button
              type="button"
              className="copy-button"
              onClick={() => void copySelection(id)}
            >
              Copy
            </button>
          )}
        </main>
      </div>
    </div>
  );
}

export default App;
