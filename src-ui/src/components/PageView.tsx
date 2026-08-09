import { useRef, useState } from "react";
import { LinkOverlay } from "./LinkOverlay";
import { SelectionVocabularyTooltip } from "./SelectionVocabularyTooltip";
import { renderDevicePixelRatio } from "../lib/tauri";
import type {
  LinkAnnotation,
  RenderResult,
  SelectionResult,
  VocabularyEntry,
} from "../lib/types";
import type { VocabularyStatus } from "../hooks/useVocabulary";

interface PageViewProps {
  render: RenderResult | null;
  selection: SelectionResult | null;
  links: LinkAnnotation[];
  geometry: { width_pt: number; height_pt: number } | null;
  /** Current zoom factor so the bitmap is displayed at the correct CSS size
   *  regardless of whether this is a preview or full-DPR render. Defaults to 1
   *  for tests that do not care about zoom. */
  zoom?: number;
  loading: boolean;
  error: string | null;
  /** Reading-surface background applied to the page itself (Bug 7). */
  background?: string;
  onSelectStart?: () => void;
  onSelect?: (
    anchor: { x: number; y: number },
    focus: { x: number; y: number },
    viewport: { width: number; height: number },
  ) => void;
  onNavigateLink?: (page: number) => void;
  onOpenExternalLink?: (url: string) => void;
  vocabularyEntry?: VocabularyEntry | null;
  vocabularyStatus?: VocabularyStatus;
  vocabularyError?: string | null;
  onAddVocabulary?: () => void;
}

interface DragState {
  anchor: { x: number; y: number };
  pointerId: number;
}

/** Minimum distance a pointer must travel before pointerup commits a text
 *  selection. Smaller movements are treated as clicks (e.g. for link activation)
 *  rather than a drag-select (`design.md:296-297`). */
const DRAG_THRESHOLD_PX = 4;

/** A provisional selection rectangle in viewport CSS px, shown while the user
 *  is dragging (design.md:296-297 — the Extending state needs visible feedback
 *  before the backend round-trip on pointerup). */
interface LiveRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Displays the rendered page bitmap returned by `render_page`. */
export function PageView({
  render,
  selection,
  links,
  geometry,
  zoom = 1,
  loading,
  error,
  background,
  onSelectStart,
  onSelect,
  onNavigateLink,
  onOpenExternalLink,
  vocabularyEntry,
  vocabularyStatus,
  vocabularyError,
  onAddVocabulary,
}: PageViewProps) {
  const dragRef = useRef<DragState | null>(null);
  /** Wall-clock timestamp of the last committed drag/double-click
   *  selection. The synthetic `click` that the browser fires right after a
   *  pointerup would otherwise bubble to the reader's `onClick={onClearSelection}`
   *  and wipe the selection the user just made (Bug: 拖动鼠标没有正确选择文字).
   *  While this is fresh, the click handler stops propagation. */
  const justSelectedAtRef = useRef(0);
  const [liveRect, setLiveRect] = useState<LiveRect | null>(null);
  const [imgError, setImgError] = useState(false);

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
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== e.pointerId) return;
    // Draw a provisional rectangle from the anchor to the current pointer so
    // the user sees the Extending state immediately, without IPC spam. The
    // backend `hit_test_selection` is still only invoked on pointerup.
    const focus = pointerOffset(e);
    setLiveRect({
      left: Math.min(drag.anchor.x, focus.x),
      top: Math.min(drag.anchor.y, focus.y),
      width: Math.abs(focus.x - drag.anchor.x),
      height: Math.abs(focus.y - drag.anchor.y),
    });
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== e.pointerId) return;
    dragRef.current = null;
    setLiveRect(null);
    if ("releasePointerCapture" in e.currentTarget) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
    const focus = pointerOffset(e);
    const rect = e.currentTarget.getBoundingClientRect();
    const dx = focus.x - drag.anchor.x;
    const dy = focus.y - drag.anchor.y;
    if (Math.hypot(dx, dy) < DRAG_THRESHOLD_PX) {
      // Below the drag threshold: this is a click, not a selection. Link
      // clicks are handled by the LinkOverlay; the page itself should not
      // commit a text selection.
      return;
    }
    justSelectedAtRef.current = Date.now();
    onSelect?.(drag.anchor, focus, { width: rect.width, height: rect.height });
  };

  /** Swallow the synthetic click that follows a pointerup so it does not
   *  bubble to the reader's clear-on-click handler (Bug: 拖动选字被清掉). Only
   *  active briefly after a real selection; genuine clicks pass through. */
  const handleClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if (Date.now() - justSelectedAtRef.current < 400) {
      e.stopPropagation();
    }
  };

  /** Double-click selects the word at the cursor (Bug: 双击选词). We send a
   *  tiny anchor/focus pair centred on the click to the same backend
   *  `hit_test_selection` path used by drag-select; the backend resolves it to
   *  the word run(s) covering that point. */
  const handleDoubleClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if (!onSelect) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const cx = e.clientX - rect.left;
    const cy = e.clientY - rect.top;
    justSelectedAtRef.current = Date.now();
    onSelect(
      { x: cx, y: cy },
      { x: cx, y: cy },
      { width: rect.width, height: rect.height },
    );
    e.stopPropagation();
  };

  if (loading) {
    return <div className="page-placeholder">Rendering…</div>;
  }
  if (error || imgError) {
    return (
      <div className="page-error" role="alert">
        {error ?? "Failed to load page image."}
      </div>
    );
  }
  if (!render) {
    return <div className="page-placeholder">Open a PDF to begin reading.</div>;
  }

  // Display the bitmap at the page's true CSS size (pt × zoom). Preview renders
  // use a reduced dprMultiplier, so "bitmap pixels ÷ devicePixelRatio" would be
  // wrong; using the geometry-based target size keeps preview and full-DPR
  // bitmaps visually identical until the upgrade lands.
  const cssWidth = geometry
    ? geometry.width_pt * zoom
    : render.width / renderDevicePixelRatio();
  const cssHeight = geometry
    ? geometry.height_pt * zoom
    : render.height / renderDevicePixelRatio();
  const selectionZoom = geometry && geometry.width_pt > 0 ? zoom : 1;
  const tooltipStyle = selection?.rects.length
    ? (() => {
        const right = Math.max(...selection.rects.map((rect) => rect[2]));
        const bottom = Math.min(...selection.rects.map((rect) => rect[1]));
        return {
          left: `${Math.min(
            Math.max(8, right * selectionZoom + 8),
            Math.max(8, cssWidth - 288),
          )}px`,
          top: `${Math.min(
            Math.max(8, cssHeight - bottom * selectionZoom + 8),
            Math.max(8, cssHeight - 96),
          )}px`,
        };
      })()
    : undefined;

  return (
    <div
      className="page-view"
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onClick={handleClick}
      onDoubleClick={handleDoubleClick}
      role="group"
      aria-label={`page ${render.page}`}
      style={background ? { background } : undefined}
    >
      {/* render.width/height are full physical-pixel bitmap dimensions (the
          backend renders at scale × dpr); display at the CSS size by dividing
          back by the device pixel ratio, so the high-res bitmap is downscaled
          crisply instead of being stretched on high-DPR screens. */}
      <img
        className="page-bitmap"
        src={render.cache_url}
        alt={`page ${render.page}`}
        width={cssWidth}
        height={cssHeight}
        data-testid="page-bitmap"
        draggable={false}
        onError={() => setImgError(true)}
      />
      {geometry && onNavigateLink && onOpenExternalLink && (
        <LinkOverlay
          links={links}
          widthPt={geometry.width_pt}
          heightPt={geometry.height_pt}
          widthPx={cssWidth}
          heightPx={cssHeight}
          onNavigate={onNavigateLink}
          onOpenExternal={onOpenExternalLink}
        />
      )}
      {liveRect && (
        <div
          className="live-selection-rect"
          data-testid="live-selection-rect"
          style={{
            left: `${liveRect.left}px`,
            top: `${liveRect.top}px`,
            width: `${liveRect.width}px`,
            height: `${liveRect.height}px`,
          }}
        />
      )}
      {selection && (
        <div className="selection-layer" data-testid="selection-layer">
          {selection.rects.map((rect, i) => {
            // Selection rects come back in PDF user-space coordinates
            // (points), but the page is displayed at geometry.width_pt × zoom.
            // Without scaling, the highlight box is misplaced whenever zoom ≠ 1.
            // PDF origin is bottom-left; CSS `bottom` relative to this inset:0
            // layer has the same semantics, so the zoom factor is enough for
            // both axes.
            const [left, bottom, right, top] = rect;
            const z = selectionZoom;
            return (
              <div
                key={i}
                className="selection-rect"
                data-testid="selection-rect"
                style={{
                  left: `${left * z}px`,
                  bottom: `${bottom * z}px`,
                  width: `${(right - left) * z}px`,
                  height: `${(top - bottom) * z}px`,
                }}
              />
            );
          })}
        </div>
      )}
      {selection && vocabularyStatus && (
        <SelectionVocabularyTooltip
          term={selection.text}
          entry={vocabularyEntry ?? null}
          status={vocabularyStatus}
          error={vocabularyError ?? null}
          onAdd={onAddVocabulary}
          style={tooltipStyle}
        />
      )}
    </div>
  );
}
