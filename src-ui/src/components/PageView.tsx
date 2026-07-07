import { useRef } from "react";
import { LinkOverlay } from "./LinkOverlay";
import type { LinkAnnotation, RenderResult, SelectionResult } from "../lib/types";

interface PageViewProps {
  render: RenderResult | null;
  selection: SelectionResult | null;
  links: LinkAnnotation[];
  geometry: { width_pt: number; height_pt: number } | null;
  loading: boolean;
  error: string | null;
  onSelectStart?: () => void;
  onSelect?: (anchor: { x: number; y: number }, focus: { x: number; y: number }) => void;
  onNavigateLink?: (page: number) => void;
  onOpenExternalLink?: (url: string) => void;
}

interface DragState {
  anchor: { x: number; y: number };
  pointerId: number;
}

/** Displays the rendered page bitmap returned by `render_page`. */
export function PageView({
  render,
  selection,
  links,
  geometry,
  loading,
  error,
  onSelectStart,
  onSelect,
  onNavigateLink,
  onOpenExternalLink,
}: PageViewProps) {
  const dragRef = useRef<DragState | null>(null);

  const pointerOffset = (e: React.PointerEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    return {
      x: e.clientX - rect.left,
      y: e.clientY - rect.top,
    };
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    onSelectStart?.();
    dragRef.current = {
      anchor: pointerOffset(e),
      pointerId: e.pointerId,
    };
    if ("setPointerCapture" in e.currentTarget) {
      e.currentTarget.setPointerCapture(e.pointerId);
    }
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragRef.current || dragRef.current.pointerId !== e.pointerId) return;
    // Live selection updates can be wired here once the backend supports
    // streaming partial ranges; for now we only commit on pointerup.
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== e.pointerId) return;
    dragRef.current = null;
    if ("releasePointerCapture" in e.currentTarget) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
    onSelect?.(drag.anchor, pointerOffset(e));
  };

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

  return (
    <div
      className="page-view"
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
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
      {geometry && onNavigateLink && onOpenExternalLink && (
        <LinkOverlay
          links={links}
          widthPt={geometry.width_pt}
          heightPt={geometry.height_pt}
          widthPx={render.width}
          heightPx={render.height}
          onNavigate={onNavigateLink}
          onOpenExternal={onOpenExternalLink}
        />
      )}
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
