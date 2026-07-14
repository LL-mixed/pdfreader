import { useEffect, useRef, useState } from "react";

export interface MenuProps {
  path: string;
  onPathChange: (value: string) => void;
  onOpenPath: () => void;
  onOpenFile: () => void;
  canOpen: boolean;
  hasDocument: boolean;
  showSidebar: boolean;
  onToggleSidebar: () => void;
  onToggleFullscreen: () => void;
  showSettings: boolean;
  onToggleSettings: () => void;
}

/**
 * Single application-menu dropdown that keeps the main window clear except
 * for the outline, tab bar and page display area (Bug 9). The panel toggles
 * via the "Menu" button and closes after any action or on outside click.
 */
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
}: MenuProps) {
  const [open, setOpen] = useState(false);
  const wrapRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent | PointerEvent) => {
      if (!wrapRef.current) return;
      if (!wrapRef.current.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    // Defer registering the outside-click listener to the next macrotask. On
    // touch devices a tap fires touchstart→touchend, then the browser
    // synthesises mouse events; the synthesised mousedown/pointerdown can land
    // AFTER the click that opened the menu, so a listener attached synchronously
    // would catch that stray event and immediately close the menu it just opened
    // (the "tap shows press feedback but the panel never appears" bug). Waiting
    // a tick lets that event pass before we start watching for the NEXT outside
    // interaction. pointerdown covers touch directly; mousedown is the fallback
    // for desktop mice.
    let active = true;
    const register = () => {
      if (!active) return;
      document.addEventListener("pointerdown", onDown as EventListener);
      document.addEventListener("mousedown", onDown);
    };
    const timer = setTimeout(register, 0);
    document.addEventListener("keydown", onKey);
    return () => {
      active = false;
      clearTimeout(timer);
      document.removeEventListener("pointerdown", onDown as EventListener);
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const run = (fn: () => void) => () => {
    fn();
    setOpen(false);
  };

  return (
    <div className="menu" ref={wrapRef} data-tauri-drag-region="false">
      <button
        type="button"
        className="menu-button"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label="Menu"
        // Inside the draggable title bar: opt out so clicks toggle the menu
        // rather than starting a window drag (Bug 5).
        data-tauri-drag-region="false"
        onClick={() => setOpen((o) => !o)}
      >
        Menu
      </button>
      {open && (
        <div className="menu-panel" data-testid="menu-panel">
          <button
            type="button"
            className="menu-item"
            onClick={run(onOpenFile)}
            aria-label="Open file"
          >
            Open file…
          </button>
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
          <button
            type="button"
            className="menu-item"
            disabled={!hasDocument}
            onClick={run(onToggleFullscreen)}
          >
            Fullscreen
          </button>
        </div>
      )}
    </div>
  );
}
