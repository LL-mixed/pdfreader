import { useEffect, useLayoutEffect, useRef, type ReactNode } from "react";
import { PageView } from "./PageView";
import type {
  LinkAnnotation,
  RenderResult,
  SelectionResult,
} from "../lib/types";

export interface ContinuousViewProps {
  /** True when a document tab is active (any tab, even loading). */
  hasDocument: boolean;
  /** Active document id (drives fit-width-on-open). */
  docId: string | null;
  pageCount: number;
  currentPage: number;
  /** Native page size in PDF points (uniform across pages). */
  pageWidthPt: number;
  pageHeightPt: number;
  /** Current zoom factor (rendered bitmap px = pt × zoom). */
  zoom: number;
  /** Rendered bitmaps keyed by 1-based page number. */
  renders: Record<number, RenderResult>;
  /** Link annotations keyed by 1-based page number. */
  linksByPage: Record<number, LinkAnnotation[]>;
  /** Active selection (already hit-tested), shown on `selectionPage`. */
  selection: SelectionResult | null;
  selectionPage: number | null;
  /** When non-null, the reader scrolls the page into view then clears. */
  scrollTarget: number | null;
  loading: boolean;
  error: string | null;
  theme: string;
  background: string;
  /** Recently-used paths, shown in the empty state. */
  recentPaths?: string[];
  onSelectStart?: () => void;
  onSelect?: (
    page: number,
    anchor: { x: number; y: number },
    focus: { x: number; y: number },
    viewport: { width: number; height: number },
  ) => void;
  onNavigateLink?: (page: number) => void;
  onOpenExternalLink?: (url: string) => void;
  onCurrentPageChange?: (page: number) => void;
  onConsumeScrollTarget?: () => void;
  onClearSelection?: () => void;
  onOpenRecent?: (path: string) => void;
  onCopy?: () => void;
  onFitWidth?: (readerWidthPx: number, pageWidthPt: number) => void;
  /** Optional floating controls docked to the bottom of the reader
   *  (page/zoom toolbar, Bug 9). */
  dock?: ReactNode;
  copyFeedback?: string | null;
}

/** Vertical gap (CSS px) between consecutive page slots. */
const PAGE_GAP_PX = 16;

/**
 * Continuous, scrollable page stack (design.md:321 — "虚拟化页面列表或单页
 * 连续滚动"). Replaces the single-page reader. Pages render lazily: the parent
 * populates `renders` as each `render_page` round-trip resolves, and slots
 * without a bitmap yet show a sized placeholder so the scrollbar is stable.
 *
 * The current page is derived from scroll position via a scroll listener
 * (continuous scroll does NOT enter the navigation back-stack, design.md:558).
 * Outline/link navigation sets `scrollTarget`, which scrolls the slot into view
 * and is then consumed.
 */
export function ContinuousView({
  hasDocument,
  docId,
  pageCount,
  currentPage,
  pageWidthPt,
  pageHeightPt,
  zoom,
  renders,
  linksByPage,
  selection,
  selectionPage,
  scrollTarget,
  loading,
  error,
  theme,
  background,
  recentPaths,
  onSelectStart,
  onSelect,
  onNavigateLink,
  onOpenExternalLink,
  onCurrentPageChange,
  onConsumeScrollTarget,
  onClearSelection,
  onOpenRecent,
  onCopy,
  onFitWidth,
  dock,
  copyFeedback,
}: ContinuousViewProps) {
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const slotRefs = useRef<Array<HTMLDivElement | null>>([]);
  const fitKeyRef = useRef<string | null>(null);

  // Fit the first page width to the reader on open (Bug 8). Runs once per
  // document id. Skipped in jsdom (clientWidth 0) so tests stay deterministic.
  useLayoutEffect(() => {
    if (!docId || !pageWidthPt) return;
    if (fitKeyRef.current === docId) return;
    const el = scrollRef.current;
    if (!el) return;
    const readerWidth = el.clientWidth;
    if (readerWidth <= 0) return; // no layout (jsdom) — leave zoom as-is
    fitKeyRef.current = docId;
    onFitWidth?.(readerWidth, pageWidthPt);
  }, [docId, pageWidthPt, onFitWidth]);

  // Scroll-driven current-page tracking. Continuous scroll never calls the
  // backend; it only updates the local current page for the indicator. In
  // jsdom there is no layout so this is a no-op and the current page is
  // advanced by explicit navigation only — which is what tests assert.
  const handleScroll = (e: React.UIEvent<HTMLDivElement>) => {
    if (!onCurrentPageChange || pageCount === 0) return;
    const el = e.currentTarget;
    const slotHeight = pageHeightPt * zoom + PAGE_GAP_PX;
    if (slotHeight <= 0) return;
    const idx = Math.round(el.scrollTop / slotHeight) + 1;
    const clamped = Math.max(1, Math.min(pageCount, idx));
    if (clamped !== currentPage) onCurrentPageChange(clamped);
  };

  // Scroll a target page into view (outline / link / keyboard jump).
  useEffect(() => {
    if (scrollTarget == null) return;
    const node = slotRefs.current[scrollTarget - 1];
    if (node && typeof node.scrollIntoView === "function") {
      node.scrollIntoView({ block: "start", behavior: "auto" });
    }
    onConsumeScrollTarget?.();
  }, [scrollTarget, onConsumeScrollTarget]);

  // Empty state: no document open.
  if (!hasDocument) {
    return (
      <div className="reader-wrap">
        <main
          className="reader"
          data-theme={theme}
          style={{ background }}
          onClick={onClearSelection}
        >
          {recentPaths && recentPaths.length > 0 ? (
            <div className="recent-docs" data-testid="recent-docs">
              <h2>Recent documents</h2>
              <ul>
                {recentPaths.map((p) => (
                  <li key={p}>
                    <button
                      type="button"
                      className="recent-doc"
                      onClick={(e) => {
                        e.stopPropagation();
                        onOpenRecent?.(p);
                      }}
                    >
                      {p}
                    </button>
                  </li>
                ))}
              </ul>
            </div>
          ) : (
            <div className="page-placeholder">Open a PDF to begin reading.</div>
          )}
        </main>
      </div>
    );
  }

  const pageWidthPx = pageWidthPt * zoom;
  const pageHeightPx = pageHeightPt * zoom;

  return (
    <div className="reader-wrap">
    <main
      ref={scrollRef}
      className="reader"
      data-theme={theme}
      style={{ background }}
      onScroll={handleScroll}
      onClick={onClearSelection}
    >
      {loading && (
        <div className="reader-overlay" role="status" aria-live="polite">
          Rendering…
        </div>
      )}
      {error && (
        <div className="page-error" role="alert">
          {error}
        </div>
      )}
      {!error && pageCount > 0 && (
        <div className="page-stack" data-testid="page-stack">
          {Array.from({ length: pageCount }, (_, i) => {
            const page = i + 1;
            const render = renders[page] ?? null;
            const links = linksByPage[page] ?? [];
            const geometry =
              pageWidthPt > 0 && pageHeightPt > 0
                ? { width_pt: pageWidthPt, height_pt: pageHeightPt }
                : null;
            return (
              <div
                key={page}
                className="page-slot"
                data-page-number={page}
                data-testid="page-slot"
                ref={(el) => {
                  slotRefs.current[i] = el;
                }}
                style={{
                  width: pageWidthPx ? `${pageWidthPx}px` : undefined,
                  minHeight: pageHeightPx ? `${pageHeightPx}px` : undefined,
                }}
              >
                {render ? (
                  <PageView
                    render={render}
                    selection={
                      selectionPage === page ? selection : null
                    }
                    links={links}
                    geometry={geometry}
                    loading={false}
                    error={null}
                    background={background}
                    onSelectStart={onSelectStart}
                    onSelect={(anchor, focus, viewport) =>
                      onSelect?.(page, anchor, focus, viewport)
                    }
                    onNavigateLink={onNavigateLink}
                    onOpenExternalLink={onOpenExternalLink}
                  />
                ) : (
                  <div
                    className="page-placeholder page-placeholder-slot"
                    data-testid={`page-placeholder-${page}`}
                  >
                    Page {page}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
      {selection && onCopy && (
        <button
          type="button"
          className="copy-button"
          onClick={(e) => {
            e.stopPropagation();
            onCopy();
          }}
        >
          Copy
        </button>
      )}
      {copyFeedback && (
        <div className="copy-feedback" role="status" aria-live="polite">
          {copyFeedback}
        </div>
      )}
      </main>
      {dock && <div className="reader-dock">{dock}</div>}
    </div>
  );
}
