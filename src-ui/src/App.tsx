import { useState } from "react";
import { OutlineTree } from "./components/OutlineTree";
import { PageView } from "./components/PageView";
import { SettingsPanel } from "./components/SettingsPanel";
import { Toolbar } from "./components/Toolbar";
import { useDocument } from "./hooks/useDocument";

function App() {
  const {
    state,
    open,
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
  } = useDocument();
  const [path, setPath] = useState("");
  const [showSettings, setShowSettings] = useState(false);

  const snapshot = state.snapshot;

  const handleSelect = (
    anchor: { x: number; y: number },
    focus: { x: number; y: number },
  ) => {
    if (!snapshot) return;
    const viewportFor = (p: { x: number; y: number }) => ({
      page: snapshot.current_page,
      x: p.x,
      y: p.y,
      zoom: state.zoom,
      viewport_width: snapshot.geometry.width_pt * state.zoom,
      viewport_height: snapshot.geometry.height_pt * state.zoom,
    });
    void selectText(viewportFor(anchor), viewportFor(focus));
  };

  return (
    <div className="app" style={{ fontFamily: state.fontFamily ?? undefined }}>
      <header className="top-bar">
        <input
          type="text"
          aria-label="pdf path"
          placeholder="/path/to/file.pdf"
          value={path}
          onChange={(e) => setPath(e.target.value)}
        />
        <button type="button" onClick={() => void open(path)} disabled={!path || state.loading}>
          Open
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
      <Toolbar
        page={snapshot?.current_page ?? 0}
        pageCount={snapshot?.page_count ?? 0}
        canGoBack={snapshot?.can_go_back ?? false}
        zoom={state.zoom}
        onZoomIn={() => void setZoom(state.zoom + 0.25)}
        onZoomOut={() => void setZoom(state.zoom - 0.25)}
        onBack={() => void back()}
      />
      <div className="main">
        <aside className="sidebar">
          {showSettings ? (
            <SettingsPanel
              theme={state.theme}
              background={state.background}
              fontFamily={state.fontFamily}
              uiFontScale={state.uiFontScale}
              onThemeChange={setTheme}
              onBackgroundChange={setBackground}
              onFontFamilyChange={setFontFamily}
              onUiFontScaleChange={setUiFontScale}
            />
          ) : (
            <OutlineTree nodes={state.outline} onNavigate={(page) => void goTo(page)} />
          )}
        </aside>
        <main
          className="reader"
          style={{ background: state.background }}
          data-theme={state.theme}
          onClick={() => clearSelection()}
        >
          <PageView
            render={state.render}
            selection={state.selection}
            loading={state.loading}
            error={state.error}
            onSelectStart={() => clearSelection()}
            onSelect={handleSelect}
          />
          {state.selection && (
            <button
              type="button"
              className="copy-button"
              onClick={() => void copySelection()}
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
