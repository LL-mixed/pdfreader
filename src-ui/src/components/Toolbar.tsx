interface ToolbarProps {
  page: number;
  pageCount: number;
  canGoBack: boolean;
  onZoomIn: () => void;
  onZoomOut: () => void;
  onFitWidth: () => void;
  onFitPage: () => void;
  onBack: () => void;
  onPrevPage: () => void;
  onNextPage: () => void;
  zoom: number;
}

/** Compact reading toolbar: back, prev/next page, page indicator and zoom. */
export function Toolbar({
  page,
  pageCount,
  canGoBack,
  onZoomIn,
  onZoomOut,
  onFitWidth,
  onFitPage,
  onBack,
  onPrevPage,
  onNextPage,
  zoom,
}: ToolbarProps) {
  return (
    <div className="toolbar" role="toolbar" aria-label="reading controls">
      <button type="button" onClick={onBack} disabled={!canGoBack} title="Go back">
        ←
      </button>
      <button
        type="button"
        onClick={onPrevPage}
        disabled={page <= 1}
        title="Previous page"
        aria-label="previous page"
      >
        ‹
      </button>
      <span className="page-indicator" data-testid="page-indicator">
        {page} / {pageCount}
      </span>
      <button
        type="button"
        onClick={onNextPage}
        disabled={pageCount > 0 && page >= pageCount}
        title="Next page"
        aria-label="next page"
      >
        ›
      </button>
      <button type="button" onClick={onZoomOut} title="Zoom out" aria-label="zoom out">
        −
      </button>
      <span className="zoom-display" data-testid="zoom-display">
        {Math.round(zoom * 100)}%
      </span>
      <button type="button" onClick={onZoomIn} title="Zoom in" aria-label="zoom in">
        +
      </button>
      <button
        type="button"
        className="fit-button"
        onClick={onFitWidth}
        title="Fit page width to reader"
        aria-label="fit width"
      >
        ⤢
      </button>
      <button
        type="button"
        className="fit-button"
        onClick={onFitPage}
        title="Fit whole page to reader"
        aria-label="fit page"
      >
        ⤡
      </button>
    </div>
  );
}
