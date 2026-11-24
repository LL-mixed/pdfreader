import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState, type ReactNode } from "react";

export interface MenuProps {
  path: string;
  onPathChange: (value: string) => void;
  onOpenPath: () => void;
  onOpenFile: () => void;
  canOpen: boolean;
  hasDocument: boolean;
  showSidebar: boolean;
  onToggleSidebar: () => void;
  onToggleFullscreen?: () => void;
  showSettings: boolean;
  onToggleSettings: () => void;
  floating?: boolean;
  readingControls?: ReactNode;
  documentSwitcher?: {
    documents: { id: string; title: string }[];
    activeId: string | null;
    onSwitch: (id: string) => void;
    onClose: (id: string) => void;
  };
}

/** Desktop dropdown or Android floating menu. */
export function Menu({
  path,
  onPathChange,
  onOpenPath,
  onOpenFile,
  canOpen,
  hasDocument,
  showSidebar,
  onToggleSidebar,
  onToggleFullscreen,
  showSettings,
  onToggleSettings,
  floating = false,
  readingControls,
  documentSwitcher,
}: MenuProps) {
  const [open, setOpen] = useState(false);
  const panelId = useId();
  const triggerRef = useRef<HTMLButtonElement>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const openFileRef = useRef<HTMLButtonElement>(null);

  const close = useCallback(() => {
    setOpen(false);
    triggerRef.current?.focus({ preventScroll: true });
  }, []);

  useLayoutEffect(() => {
    if (open) openFileRef.current?.focus({ preventScroll: true });
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        close();
      }
      const panel = panelRef.current;
      if (e.key !== "Tab" || !panel) return;
      const controls = panel.querySelectorAll<HTMLElement>("button:not(:disabled), input:not(:disabled)");
      const first = controls[0];
      const last = controls[controls.length - 1];
      const active = document.activeElement;
      if (!panel.contains(active) || active === (e.shiftKey ? first : last)) {
        e.preventDefault();
        (e.shiftKey ? last : first)?.focus();
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [close, open]);

  const run = (fn: () => void) => () => {
    close();
    fn();
  };

  return (
    <div
      className={`menu${floating ? " menu-floating" : ""}${open ? " menu-open" : ""}`}
      data-tauri-drag-region="false"
    >
      <button
        ref={triggerRef}
        type="button"
        className="menu-button"
        aria-controls={open ? panelId : undefined}
        aria-expanded={open}
        aria-label="Menu"
        // Inside the draggable title bar: opt out so clicks toggle the menu
        // rather than starting a window drag (Bug 5).
        data-tauri-drag-region="false"
        onClick={open ? close : () => setOpen(true)}
      >
        {floating ? (
          <svg width="24" height="24" viewBox="0 0 24 24" aria-hidden="true">
            <path
              d="M5 6h14M5 12h14M5 18h14"
              fill="none"
              stroke="currentColor"
              strokeWidth="2"
              strokeLinecap="round"
            />
          </svg>
        ) : "Menu"}
      </button>
      {open && (
        <>
          <div className="menu-backdrop" aria-hidden="true" onClick={close} />
          <div ref={panelRef} id={panelId} className="menu-panel" data-testid="menu-panel">
            <button
              ref={openFileRef}
              type="button"
              className="menu-item"
              onClick={run(onOpenFile)}
              aria-label="Open file"
            >
              Open file…
            </button>
            {!floating && (
              <div className="menu-row">
                <input
                  type="text"
                  aria-label="pdf path"
                  placeholder="/path/to/file.pdf"
                  value={path}
                  onChange={(e) => onPathChange(e.target.value)}
                />
                <button
                  type="button"
                  className="menu-item"
                  onClick={run(onOpenPath)}
                  disabled={!canOpen}
                >
                  Open
                </button>
              </div>
            )}
            {documentSwitcher && documentSwitcher.documents.length > 0 && (
              <section className="menu-documents" aria-label="Open documents">
                <div className="menu-heading">Open documents</div>
                {documentSwitcher.documents.map((doc) => (
                  <div className="menu-document" key={doc.id}>
                    <button
                      type="button"
                      className="menu-item menu-document-title"
                      aria-pressed={doc.id === documentSwitcher.activeId}
                      title={doc.title}
                      onClick={run(() => documentSwitcher.onSwitch(doc.id))}
                    >
                      {doc.title}
                    </button>
                    <button
                      type="button"
                      className="menu-item menu-document-close"
                      aria-label={`Close ${doc.title}`}
                      onClick={run(() => documentSwitcher.onClose(doc.id))}
                    >
                      ×
                    </button>
                  </div>
                ))}
              </section>
            )}
            {readingControls}
            <div className="menu-divider" />
            <button
              type="button"
              className="menu-item"
              aria-pressed={showSidebar}
              disabled={!hasDocument}
              onClick={run(onToggleSidebar)}
            >
              Sidebar
            </button>
            <button
              type="button"
              className="menu-item"
              aria-pressed={showSettings}
              disabled={!hasDocument}
              onClick={run(onToggleSettings)}
            >
              Settings
            </button>
            {onToggleFullscreen && (
              <button
                type="button"
                className="menu-item"
                disabled={!hasDocument}
                onClick={run(onToggleFullscreen)}
              >
                Fullscreen
              </button>
            )}
          </div>
        </>
      )}
    </div>
  );
}
