import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { PageView } from "./PageView";
import type {
  LinkAnnotation,
  PageGeometry,
  ReadingPosition,
  RenderResult,
  SelectionResult,
  VocabularyEntry,
} from "../lib/types";
import type { VocabularyStatus } from "../hooks/useVocabulary";

export interface ContinuousViewProps {
  /** True when a document tab is active (any tab, even loading). */
  hasDocument: boolean;
  /** Active document id (drives fit-width-on-open). */
  docId: string | null;
  pageCount: number;
  currentPage: number;
  /** Fallback native page size until a page-specific geometry is loaded. */
  pageWidthPt: number;
  pageHeightPt: number;
  /** Current zoom factor (rendered bitmap px = pt × zoom). */
  zoom: number;
  /** Rendered bitmaps keyed by 1-based page number. */
  renders: Record<number, RenderResult>;
  /** Native geometry keyed by page; mixed-size PDFs require per-page values. */
  geometriesByPage: Record<number, PageGeometry>;
  /** Link annotations keyed by 1-based page number. */
  linksByPage: Record<number, LinkAnnotation[]>;
  /** Active selection (already hit-tested), shown on `selectionPage`. */
  selection: SelectionResult | null;
  selectionPage: number | null;
  /** When non-null, the reader scrolls the page into view then clears. */
  scrollTarget: number | null;
  readingPosition?: { current: ReadingPosition | null };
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
  /** Ctrl/Cmd+wheel or trackpad pinch requests a new zoom (Bug 2). */
  onWheelZoom?: (nextZoom: number) => void;
  /** Optional floating controls docked to the bottom of the reader
   *  (page/zoom toolbar, Bug 9). */
  dock?: ReactNode;
  copyFeedback?: string | null;
  vocabularyEntry?: VocabularyEntry | null;
  vocabularyStatus?: VocabularyStatus;
  vocabularyError?: string | null;
  onAddVocabulary?: () => void;
  /** Shared with the parent so both the wheel zoom (here) and the toolbar +/−
   *  buttons (in App) can mark that the user has chosen a zoom, after which
   *  auto fit-width-on-resize must not override their choice (Bug: resize 后
   *  fit-width 不自动生效). Reset to false by the parent when a new document
   *  opens. */
  userZoomedRef?: React.MutableRefObject<boolean>;
  /** Reports the reader's current content-box size (CSS px) so the parent can
   *  drive fit-width / fit-page from the toolbar buttons. Fired on open and on
   *  every resize. */
  onReaderSize?: (width: number, height: number) => void;
  /** Reports the range of pages currently in (or near) the viewport so the
   *  parent can render only those pages (lazy/on-demand rendering for large
   *  PDFs). Fired on scroll, open, and resize. */
  onVisibleRangeChange?: (first: number, last: number) => void;
}

/** Vertical gap (CSS px) between consecutive page slots. */
const PAGE_GAP_PX = 16;
/** Pages rendered above/below the viewport for smooth scrolling. */
const VISIBLE_MARGIN = 3;

interface PageMetric {
  width: number;
  height: number;
  top: number;
  bottom: number;
  geometry: PageGeometry;
}

function pageIndexAtOffset(metrics: PageMetric[], offset: number): number {
  if (metrics.length === 0) return 0;
  let low = 0;
  let high = metrics.length - 1;
  while (low < high) {
    const mid = Math.ceil((low + high) / 2);
    if (metrics[mid].top <= offset) low = mid;
    else high = mid - 1;
  }
  return low;
}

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
  geometriesByPage,
  linksByPage,
  selection,
  selectionPage,
  scrollTarget,
  readingPosition,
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
  onWheelZoom,
  dock,
  copyFeedback,
  vocabularyEntry,
  vocabularyStatus,
  vocabularyError,
  onAddVocabulary,
  userZoomedRef: userZoomedRefProp,
  onReaderSize,
  onVisibleRangeChange,
}: ContinuousViewProps) {
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const slotRefs = useRef<Array<HTMLDivElement | null>>([]);
  /** Documents that have already been fit-to-width once. Stored as a Set (not
   *  a single value) so switching tabs does NOT re-fit — re-fitting triggers
   *  setZoom → re-render every page, which is the tab-switch stutter. */
  const fittedRef = useRef<Set<string>>(new Set());
  const zoomRef = useRef(zoom);
  const prevZoomRef = useRef(zoom);
  const prevReadingPositionRef = useRef(readingPosition);
  zoomRef.current = zoom;
  /** Once the user manually zooms a document (wheel/pinch or the +/- buttons),
   *  automatic fit-width stops overriding their choice — even when the sidebar
   *  or window is later resized (Bug: resize 后 fit-width 不自动生效 applies only
   *  while the user has not chosen a zoom themselves). Reset per document. */
  const localUserZoomedRef = useRef(false);
  const userZoomedRef = userZoomedRefProp ?? localUserZoomedRef;
  const panRef = useRef({ active: false, x: 0, y: 0 });
  const [isPanning, setIsPanning] = useState(false);

  const pageMetrics = useMemo(() => {
    let top = 0;
    return Array.from({ length: pageCount }, (_, index): PageMetric => {
      const page = index + 1;
      const rendered = renders[page];
      const inferredWidth =
        rendered && rendered.scale > 0 ? rendered.width / rendered.scale : 0;
      const inferredHeight =
        rendered && rendered.scale > 0 ? rendered.height / rendered.scale : 0;
      const geometry = geometriesByPage[page] ?? {
        page,
        width_pt: inferredWidth || pageWidthPt,
        height_pt: inferredHeight || pageHeightPt,
        rotation: 0,
      };
      const width = geometry.width_pt * zoom;
      const height = geometry.height_pt * zoom;
      const metric = { width, height, top, bottom: top + height, geometry };
      top = metric.bottom + PAGE_GAP_PX;
      return metric;
    });
  }, [geometriesByPage, pageCount, pageHeightPt, pageWidthPt, renders, zoom]);

  /** Compute which pages are in/near the viewport and notify the parent so it
   *  can render only those (lazy rendering for large PDFs). */
  const reportVisibleRange = useCallback(
    (el: HTMLDivElement) => {
      if (!onVisibleRangeChange || pageMetrics.length === 0) return;
      const firstInView = pageIndexAtOffset(pageMetrics, el.scrollTop) + 1;
      const lastInView =
        pageIndexAtOffset(pageMetrics, el.scrollTop + el.clientHeight) + 1;
      const first = Math.max(1, firstInView - VISIBLE_MARGIN);
      const last = Math.min(pageCount, lastInView + VISIBLE_MARGIN);
      onVisibleRangeChange(first, last);
    },
    [onVisibleRangeChange, pageCount, pageMetrics],
  );

  useLayoutEffect(() => {
    const previousZoom = prevZoomRef.current;
    prevZoomRef.current = zoom;
    const el = scrollRef.current;
    if (!el || error || pageCount === 0) return;

    if (prevReadingPositionRef.current !== readingPosition) {
      prevReadingPositionRef.current = readingPosition;
      // The same scroll container is reused across tabs. Restore before paint.
      if (scrollTarget !== null) return;
      const saved = readingPosition?.current;
      const slot = saved && slotRefs.current[saved.page - 1];
      el.scrollTop = saved && slot ? slot.offsetTop + saved.offset * zoom : 0;
      el.scrollLeft = saved ? saved.scrollLeft * zoom : 0;
      reportVisibleRange(el);
    } else if (previousZoom > 0 && previousZoom !== zoom) {
      el.scrollTop *= zoom / previousZoom;
    }
  }, [error, pageCount, readingPosition, reportVisibleRange, scrollTarget, zoom]);

  // Reset the per-document "user has zoomed" flag when the document changes.
  useEffect(() => {
    userZoomedRef.current = false;
  }, [docId, userZoomedRef]);

  // Fit the first page width to the reader on open (Bug 8). Runs once per
  // document id — once a document has been fit it is NOT re-fit on tab switch
  // (that would trigger setZoom → re-render every page = the tab-switch
  // stutter). Skipped in jsdom (clientWidth 0) so tests stay deterministic.
  useLayoutEffect(() => {
    if (!docId || !pageWidthPt) return;
    if (fittedRef.current.has(docId)) return;
    const el = scrollRef.current;
    if (!el) return;
    const readerWidth = el.clientWidth;
    if (readerWidth <= 0) return; // no layout (jsdom) — leave zoom as-is
    fittedRef.current.add(docId);
    onReaderSize?.(readerWidth, el.clientHeight);
    onFitWidth?.(readerWidth, pageWidthPt);
    // Report the initial visible range so the parent renders the first pages.
    reportVisibleRange(el);
  }, [docId, pageWidthPt, onFitWidth, onReaderSize, reportVisibleRange]);

  // Re-fit the page width when the reader's width changes (sidebar drag,
  // window resize) — but only while the user has not manually zoomed (Bug:
  // resize 后 fit-width 不自动生效). A ResizeObserver tracks the reader element.
  // The fit is DEBOUNCED: a sidebar drag fires dozens of resize callbacks per
  // second, and each fit re-renders every page, so firing on every frame makes
  // the drag visibly jittery (Bug: fit-width 顿挫). Instead we wait until the
  // width has been stable for ~250ms, then fit once.
  useEffect(() => {
    if (!pageWidthPt || !onFitWidth) return;
    const el = scrollRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    let prevWidth = el.clientWidth;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const ro = new ResizeObserver((entries) => {
      const entry = entries[0];
      const width = entry ? entry.contentRect.width : el.clientWidth;
      const height = entry ? entry.contentRect.height : el.clientHeight;
      if (width > 0) onReaderSize?.(width, height);
      if (userZoomedRef.current) return;
      if (width <= 0 || width === prevWidth) return;
      prevWidth = width;
      clearTimeout(timer);
      timer = setTimeout(() => onFitWidth(width, pageWidthPt), 250);
    });
    ro.observe(el);
    return () => {
      clearTimeout(timer);
      ro.disconnect();
    };
  }, [pageWidthPt, onFitWidth, userZoomedRef, onReaderSize]);

  // Ctrl/Cmd+wheel and trackpad pinch zoom (Bug 2). macOS delivers pinch as a
  // wheel event with ctrlKey set, so the ctrlKey check covers both. Attached
  // as a native non-passive listener so we can preventDefault and stop the
  // browser from pinching the whole page. Plain wheel falls through to native
  // overflow scrolling.
  useEffect(() => {
    const el = scrollRef.current;
    if (!el || !onWheelZoom) return;
    let last = 0;
    const handle = (e: WheelEvent) => {
      if (!(e.ctrlKey || e.metaKey)) return;
      e.preventDefault();
      const now = Date.now();
      // Throttle: re-rendering every page per wheel tick is expensive, so
      // coalesce rapid pinch/wheel streams into ~12 updates/second.
      if (now - last < 80) return;
      last = now;
      const factor = e.deltaY < 0 ? 1.15 : 1 / 1.15;
      const next = Math.max(0.25, Math.min(5, zoomRef.current * factor));
      if (Math.abs(next - zoomRef.current) < 0.001) return;
      // The user is choosing a zoom, so auto-fit-on-resize must stop.
      userZoomedRef.current = true;
      onWheelZoom(next);
    };
    el.addEventListener("wheel", handle, { passive: false });
    return () => el.removeEventListener("wheel", handle);
  }, [onWheelZoom, userZoomedRef]);

  // Middle-mouse-drag panning (Bug 2). Hold the middle button and move to pan
  // the viewport when the page is zoomed past the window. Trackpad two-finger
  // scroll already works via the native overflow:auto container; this covers
  // the mouse user. Window-level listeners keep tracking the drag even if the
  // cursor leaves the reader mid-pan.
  useEffect(() => {
    const onMove = (e: MouseEvent) => {
      if (!panRef.current.active) return;
      const dx = e.clientX - panRef.current.x;
      const dy = e.clientY - panRef.current.y;
      panRef.current.x = e.clientX;
      panRef.current.y = e.clientY;
      const el = scrollRef.current;
      if (el) {
        el.scrollLeft -= dx;
        el.scrollTop -= dy;
      }
    };
    const onUp = () => {
      if (panRef.current.active) {
        panRef.current.active = false;
        setIsPanning(false);
      }
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    return () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
  }, []);

  const handleMouseDown = (e: React.MouseEvent<HTMLDivElement>) => {
    if (e.button !== 1) return; // middle button only
    // Suppress the browser's middle-click autoscroll cursor.
    e.preventDefault();
    panRef.current = { active: true, x: e.clientX, y: e.clientY };
    setIsPanning(true);
  };

  // Scroll-driven current-page tracking. Continuous scroll never calls the
  // backend; it only updates the local current page for the indicator. In
  // jsdom there is no layout so this is a no-op and the current page is
  // advanced by explicit navigation only — which is what tests assert.
  const handleScroll = (e: React.UIEvent<HTMLDivElement>) => {
    if (pageMetrics.length === 0) return;
    const el = e.currentTarget;
    const page = pageIndexAtOffset(pageMetrics, el.scrollTop) + 1;
    const slot = slotRefs.current[page - 1];
    if (readingPosition && slot) {
      readingPosition.current = {
        page,
        offset: (el.scrollTop - slot.offsetTop) / zoom,
        scrollLeft: el.scrollLeft / zoom,
      };
    }
    if (onCurrentPageChange && page !== currentPage) onCurrentPageChange(page);
    reportVisibleRange(el);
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

  return (
    <div className="reader-wrap">
    <main
      ref={scrollRef}
      className={`reader${isPanning ? " panning" : ""}`}
      data-theme={theme}
      onScroll={handleScroll}
      onMouseDown={handleMouseDown}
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
            const metric = pageMetrics[i];
            const geometry =
              metric.geometry.width_pt > 0 && metric.geometry.height_pt > 0
                ? metric.geometry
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
                  width: metric.width ? `${metric.width}px` : undefined,
                  minHeight: metric.height ? `${metric.height}px` : undefined,
                }}
              >
                {render ? (
                  <PageView
                    render={render}
                    zoom={zoom}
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
                    vocabularyEntry={vocabularyEntry}
                    vocabularyStatus={vocabularyStatus}
                    vocabularyError={vocabularyError}
                    onAddVocabulary={onAddVocabulary}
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
