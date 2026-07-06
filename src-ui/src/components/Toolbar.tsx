interface ToolbarProps {
  page: number;
  pageCount: number;
  canGoBack: boolean;
  onZoomIn: () => void;
  onZoomOut: () => void;
  onBack: () => void;
  zoom: number;
}

/** Compact reading toolbar: page indicator, zoom controls and a back button. */
export function Toolbar({
  page,
  pageCount,
  canGoBack,
  onZoomIn,
  onZoomOut,
  onBack,
  zoom,
}: ToolbarProps) {
  return (
    <div className="toolbar" role="toolbar" aria-label="reading controls">
      <button type="button" onClick={onBack} disabled={!canGoBack} title="Go back">
        ←
      </button>
      <span className="page-indicator" data-testid="page-indicator">
        {page} / {pageCount}
      </span>
      <button type="button" onClick={onZoomOut} title="Zoom out" aria-label="zoom out">
        −
      </button>
      <span className="zoom-display" data-testid="zoom-display">
        {Math.round(zoom * 100)}%
      </span>
      <button type="button" onClick={onZoomIn} title="Zoom in" aria-label="zoom in">
        +
      </button>
    </div>
  );
}
