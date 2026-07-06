import type { RenderResult, SelectionResult } from "../lib/types";

interface PageViewProps {
  render: RenderResult | null;
  selection: SelectionResult | null;
  loading: boolean;
  error: string | null;
  onSelectStart?: () => void;
  onSelect?: (anchor: { x: number; y: number }, focus: { x: number; y: number }) => void;
}

/** Displays the rendered page bitmap returned by `render_page`. */
export function PageView({
  render,
  selection,
  loading,
  error,
  onSelectStart,
  onSelect,
}: PageViewProps) {
  if (loading) {
    return <div className="page-placeholder">Rendering…</div>;
  }
  if (error) {
    return (
      <div className="page-error" role="alert">
        {error}
      </div>
    );
  }
  if (!render) {
    return <div className="page-placeholder">Open a PDF to begin reading.</div>;
  }

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    onSelectStart?.();
    if ("setPointerCapture" in e.currentTarget) {
      e.currentTarget.setPointerCapture(e.pointerId);
    }
  };

  const pointerOffset = (e: React.PointerEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    return {
      x: e.clientX - rect.left,
      y: e.clientY - rect.top,
    };
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!onSelect) return;
    const point = pointerOffset(e);
    onSelect(point, point);
    if ("releasePointerCapture" in e.currentTarget) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
  };

  return (
    <div
      className="page-view"
      onPointerDown={handlePointerDown}
      onPointerUp={handlePointerUp}
      role="img"
      aria-label={`page ${render.page}`}
    >
      <img
        className="page-bitmap"
        src={render.cache_url}
        alt={`page ${render.page}`}
        width={render.width}
        height={render.height}
        data-testid="page-bitmap"
        draggable={false}
      />
      {selection && (
        <div className="selection-layer" data-testid="selection-layer">
          {selection.rects.map((rect, i) => {
            const [left, bottom, right, top] = rect;
            const width = right - left;
            const height = top - bottom;
            return (
              <div
                key={i}
                className="selection-rect"
                data-testid="selection-rect"
                style={{
                  left: `${left}px`,
                  bottom: `${bottom}px`,
                  width: `${width}px`,
                  height: `${height}px`,
                }}
              />
            );
          })}
        </div>
      )}
    </div>
  );
}
