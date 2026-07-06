import { useState } from "react";
import { OutlineTree } from "./components/OutlineTree";
import { PageView } from "./components/PageView";
import { Toolbar } from "./components/Toolbar";
import { useDocument } from "./hooks/useDocument";

function App() {
  const { state, open, goTo, back } = useDocument();
  const [path, setPath] = useState("");
  const [zoom, setZoom] = useState(1);

  const snapshot = state.snapshot;

  return (
    <div className="app">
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
      </header>
      <Toolbar
        page={snapshot?.current_page ?? 0}
        pageCount={snapshot?.page_count ?? 0}
        canGoBack={snapshot?.can_go_back ?? false}
        zoom={zoom}
        onZoomIn={() => setZoom((z) => Math.min(5, z + 0.25))}
        onZoomOut={() => setZoom((z) => Math.max(0.25, z - 0.25))}
        onBack={() => void back()}
      />
      <div className="main">
        <aside className="sidebar">
          <OutlineTree nodes={state.outline} onNavigate={(page) => void goTo(page)} />
        </aside>
        <main className="reader">
          <PageView render={state.render} loading={state.loading} error={state.error} />
        </main>
      </div>
    </div>
  );
}

export default App;
