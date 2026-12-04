import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { formatError } from "../lib/errors";
import * as api from "../lib/tauri";
import type {
  DocumentSessionSnapshot,
  LinkAnnotation,
  OutlineNode,
  PageGeometry,
  ReadingPosition,
  RenderResult,
  SelectionResult,
  Theme,
  ViewportPoint,
} from "../lib/types";

/** Maximum time after `open_document` returns before the first page must be
 *  rendered or transition to an actionable error (design.md:236). */
const FIRST_PAGE_RENDER_TIMEOUT_MS = 15000;
const COPY_SHORTCUT_EVENT = "copy-shortcut";
const EDITABLE_COPY_TARGET =
  "input, textarea, select, [contenteditable]:not([contenteditable='false'])";

function isEditableCopyTarget(target: EventTarget | null): boolean {
  return target instanceof Element && Boolean(target.closest(EDITABLE_COPY_TARGET));
}

export interface TabState {
  id: string;
  snapshot: DocumentSessionSnapshot;
  outline: OutlineNode[];
  /** Mirror of the current page's render (kept for tests / legacy readers). */
  render: RenderResult | null;
  /** All rendered page bitmaps, keyed by 1-based page number. */
  renders: Record<number, RenderResult>;
  /** Native geometry for each loaded page. PDF files may mix page sizes. */
  geometriesByPage: Record<number, PageGeometry>;
  /** Link annotations per page, keyed by 1-based page number. */
  linksByPage: Record<number, LinkAnnotation[]>;
  /** Mirror of the current page's link annotations. */
  links: LinkAnnotation[];
  selection: SelectionResult | null;
  /** Which page the active selection belongs to. */
  selectionPage: number | null;
  /** Locally-tracked current page (advanced by scroll without IPC). */
  currentPage: number;
  /** When non-null, the reader scrolls this page into view, then clears. */
  scrollTarget: number | null;
  /** Stable through tab updates and document ID promotion. */
  readingPosition: { current: ReadingPosition | null };
  zoom: number;
  theme: Theme;
  background: string;
  fontFamily: string | null;
  pdfFontFamily: string | null;
  foreground: string | null;
  uiFontScale: number;
  /** Range of pages to render (visible viewport ± margin). Only these pages
   *  are rendered; the rest show sized placeholders until scrolled into view. */
  visibleRange: { first: number; last: number };
  loading: boolean;
  error: string | null;
  pending?: boolean;
  copyFeedback: string | null;
}

export interface TabsState {
  tabs: TabState[];
  activeId: string | null;
  settingsWarning: string | null;
}

const clampZoom = (z: number) => Math.max(0.25, Math.min(5, z));
const clampFontScale = (s: number) => Math.max(0.85, Math.min(1.3, s));

function emptyTab(snapshot: DocumentSessionSnapshot): TabState {
  return {
    id: snapshot.document_id,
    snapshot,
    outline: [],
    render: null,
    renders: {},
    geometriesByPage: { [snapshot.geometry.page]: snapshot.geometry },
    linksByPage: {},
    links: [],
    selection: null,
    selectionPage: null,
    currentPage: snapshot.current_page,
    scrollTarget: snapshot.current_page,
    readingPosition: { current: null },
    zoom: clampZoom(snapshot.zoom),
    theme: snapshot.theme,
    background: snapshot.background,
    fontFamily: snapshot.font_family,
    pdfFontFamily: snapshot.pdf_font_family,
    foreground: snapshot.foreground,
    visibleRange: { first: snapshot.current_page, last: snapshot.current_page },
    uiFontScale: snapshot.ui_font_scale,
    loading: false,
    error: null,
    copyFeedback: null,
  };
}

function makePendingSnapshot(path: string): DocumentSessionSnapshot {
  return {
    document_id: "",
    path,
    page_count: 0,
    current_page: 0,
    geometry: { page: 0, width_pt: 0, height_pt: 0, rotation: 0 },
    can_go_back: false,
    zoom: 1,
    theme: "system",
    background: "#FFFFFF",
    font_family: null,
    pdf_font_family: null,
    foreground: null,
    ui_font_scale: 1,
  };
}

  type ZoomMap = { [id: string]: number };
  type BgMap = { [id: string]: string };
  type FgMap = { [id: string]: string | null };
  type DebounceMap = { [id: string]: ReturnType<typeof setTimeout> };
  /** Per-tab set of page numbers that have already been upgraded to full
   *  device-pixel-ratio resolution. Preview renders (dpr=1) are tracked by
   *  their ABSENCE here, so a page is upgraded at most once per open. */
  type UpgradedMap = { [id: string]: Set<number> };

export function useTabs() {
  const [state, setState] = useState<TabsState>({
    tabs: [],
    activeId: null,
    settingsWarning: null,
  });
  const zoomRefs = useRef<ZoomMap>({});
  const bgRefs = useRef<BgMap>({});
  const fgRefs = useRef<FgMap>({});
  const debounceRefs = useRef<DebounceMap>({});
  const upgradedRefs = useRef<UpgradedMap>({});
  /** Transient ids are replaced with content-hash ids after open. Async work
   *  must resolve through this map before it writes frontend state. */
  const documentIdAliasesRef = useRef<Record<string, string>>({});
  /** Debounce timer for triggering the high-res upgrade after scroll settles. */
  const upgradeTimers = useRef<DebounceMap>({});
  /** Mirror of `state.tabs` kept current on every render, so timer callbacks
   *  (upgradeVisibleRange) read fresh tab state instead of a stale closure
   *  captured when the timer was scheduled. */
  const tabsRef = useRef<TabState[]>([]);
  tabsRef.current = state.tabs;
  const activeIdRef = useRef<string | null>(null);
  activeIdRef.current = state.activeId;
  const pendingIdRef = useRef(0);

  const resolveDocumentId = useCallback((id: string): string => {
    let resolved = id;
    const aliases = documentIdAliasesRef.current;
    while (aliases[resolved] && aliases[resolved] !== resolved) {
      resolved = aliases[resolved];
    }
    return resolved;
  }, []);

  const findTabByDocumentId = useCallback(
    (tabs: TabState[], id: string): TabState | undefined => {
      const currentId = resolveDocumentId(id);
      return tabs.find(
        (tab) => resolveDocumentId(tab.id) === currentId,
      );
    },
    [resolveDocumentId],
  );

  const activeTab = state.tabs.find((t) => t.id === state.activeId) ?? null;

  const setActive = useCallback((id: string) => {
    setState((prev) => ({ ...prev, activeId: id }));
  }, []);

  const updateTab = useCallback(
    (id: string, patch: Partial<TabState>) => {
      const currentId = resolveDocumentId(id);
      setState((prev) => ({
        ...prev,
        tabs: prev.tabs.map((t) => {
          if (resolveDocumentId(t.id) !== currentId) return t;
          return {
            ...t,
            ...patch,
            id: currentId,
            snapshot: {
              ...(patch.snapshot ?? t.snapshot),
              document_id: currentId,
            },
          };
        }),
        activeId:
          prev.activeId && resolveDocumentId(prev.activeId) === currentId
            ? currentId
            : prev.activeId,
      }));
    },
    [resolveDocumentId],
  );

  /** Render a single page and merge it into the renders/links maps.
   *
   *  Stale-scale guard (Bug 12): a page can have multiple in-flight renders
   *  at different scales — the open flow fires background renders at the
   *  initial zoom, then fit-width / manual zoom triggers a re-render at a new
   *  zoom. Whichever resolves last would otherwise win, so a slow 1.0-scale
   *  render can clobber a fresh fit-scale render and leave pages 2..N at the
   *  wrong scale. We drop any render whose requested scale no longer matches
   *  the tab's current desired zoom (`zoomRefs`).
   *
   *  `dprMultiplier` controls the bitmap resolution: omit for full
   *  device-pixel-ratio (crisp); pass `1` for a fast low-res preview in the
   *  two-phase progressive render. Both passes use the same `zoom`, so the
   *  stale-scale guard accepts either; the high-res upgrade simply overwrites
   *  the preview in `renders[page]`. */
  const renderPageInto = useCallback(
    async (
      id: string,
      page: number,
      scale: number,
      background: string,
      foreground?: string | null,
      dprMultiplier?: number,
    ) => {
      const render = await api.renderPage(
        id,
        page,
        scale,
        background,
        foreground ?? undefined,
        dprMultiplier,
      );
      const [links, geometry] = await Promise.all([
        api.getLinks(id, page).catch(() => [] as LinkAnnotation[]),
        api.getPageGeometry(id, page).catch(() => null),
      ]);
      // Stable identity can replace `id` while the render is in flight.
      const currentId = resolveDocumentId(id);
      // Drop renders requested at a zoom/background/foreground the user has
      // since moved away from (zoom race + bg/fg re-render races).
      const desired = zoomRefs.current[currentId];
      const desiredBg = bgRefs.current[currentId];
      const desiredFg = fgRefs.current[currentId];
      if (desired !== undefined && Math.abs(desired - scale) > 1e-6) return;
      if (desiredBg !== undefined && desiredBg !== background) return;
      if (desiredFg !== undefined && desiredFg !== (foreground ?? null)) return;
      // A full-resolution render marks the page upgraded. On a DPR=1 display,
      // a preview multiplier of 1 is already full resolution and must not cause
      // a redundant second render.
      const isFullResolution =
        dprMultiplier === undefined ||
        dprMultiplier >= api.renderDevicePixelRatio();
      if (isFullResolution) {
        upgradedRefs.current[currentId]?.add(page);
      }
      setState((prev) => ({
        ...prev,
        tabs: prev.tabs.map((t) => {
          if (resolveDocumentId(t.id) !== currentId) return t;
          // A preview and its high-resolution upgrade can overlap. Once the
          // full render has landed, never let a slower preview downgrade the
          // page back to a blurry bitmap.
          if (!isFullResolution && upgradedRefs.current[currentId]?.has(page)) return t;
          const renders = { ...t.renders, [page]: render };
          const geometriesByPage = geometry
            ? { ...t.geometriesByPage, [page]: geometry }
            : t.geometriesByPage;
          const linksByPage = { ...t.linksByPage, [page]: links };
          // Keep the current-page mirror in sync when it changes.
          const renderMirror = renders[t.currentPage] ?? t.render;
          const linksMirror = linksByPage[t.currentPage] ?? t.links;
          return {
            ...t,
            id: currentId,
            snapshot: { ...t.snapshot, document_id: currentId },
            renders,
            geometriesByPage,
            linksByPage,
            render: renderMirror,
            links: linksMirror,
          };
        }),
      }));
    },
    [resolveDocumentId],
  );

  const open = useCallback(
    async (path: string, page?: number) => {
      const tempId = `opening:${++pendingIdRef.current}`;
      const pending: TabState = {
        id: tempId,
        snapshot: makePendingSnapshot(path),
        outline: [],
        render: null,
        renders: {},
        geometriesByPage: {},
        linksByPage: {},
        links: [],
        selection: null,
        selectionPage: null,
        currentPage: page ?? 1,
        scrollTarget: page ?? 1,
        readingPosition: { current: null },
        zoom: 1,
    theme: "system",
    background: "#FFFFFF",
    fontFamily: null,
    pdfFontFamily: null,
    foreground: null,
    visibleRange: { first: page ?? 1, last: page ?? 1 },
    uiFontScale: 1,
    loading: true,
    error: null,
    pending: true,
        copyFeedback: null,
      };
      setState((prev) => ({
        ...prev,
        tabs: [...prev.tabs, pending],
        activeId: tempId,
      }));
      try {
        const snapshot = await api.openDocument(path, page);
        const existing = state.tabs.find((t) => t.id === snapshot.document_id);
        if (existing) {
          setState((prev) => ({
            ...prev,
            tabs: prev.tabs.filter((t) => t.id !== tempId),
            activeId: existing.id,
          }));
          return snapshot;
        }
        const tab = emptyTab(snapshot);
        tab.loading = true;
        setState((prev) => ({
          ...prev,
          tabs: [...prev.tabs.filter((t) => t.id !== tempId), tab],
          activeId: tab.id,
        }));
        zoomRefs.current[tab.id] = tab.zoom;
        bgRefs.current[tab.id] = tab.background;
        fgRefs.current[tab.id] = tab.foreground;
        upgradedRefs.current[tab.id] = new Set<number>();
        try {
          // Load the outline INDEPENDENTLY of the first-page render. If the
          // render fails (or times out), the outline must still be shown —
          // previously they were bundled in a Promise.all + race, so a render
          // failure silently discarded the outline too.
          void api
            .getOutline(tab.id)
            .then((outline) => updateTab(tab.id, { outline }))
            .catch(() => {});
          // Phase 1 preview: render the first page at dpr=1 so it appears fast
          // (the settle timer / setVisibleRange will upgrade it to full DPR
          // shortly after). This is the blocking first-paint path. The preview
          // multiplier is capped (see previewDprMultiplier) so on a wide tablet
          // where fit-width zoom is large the first paint is still fast.
          const renderPromise = api.renderPage(
            tab.id,
            tab.snapshot.current_page,
            tab.zoom,
            tab.background,
            tab.foreground ?? undefined,
            api.previewDprMultiplier(tab.zoom),
          );
          const linksPromise = api
            .getLinks(tab.id, tab.snapshot.current_page)
            .catch(() => [] as LinkAnnotation[]);
          const timeoutPromise = new Promise<never>((_, reject) => {
            setTimeout(
              () => reject(new Error("Timed out waiting for first page render")),
              FIRST_PAGE_RENDER_TIMEOUT_MS,
            );
          });
          const [render, links] = await Promise.race([
            Promise.all([renderPromise, linksPromise]),
            timeoutPromise,
          ]);
          updateTab(tab.id, {
            render,
            links,
            renders: { [tab.snapshot.current_page]: render },
            linksByPage: { [tab.snapshot.current_page]: links },
            loading: false,
          });
          // The first-page preview is not enough on a Retina/high-DPR display.
          // Upgrade it directly after first paint instead of relying on a
          // visible-range timer that may have fired before the preview landed.
          const previewMultiplier = api.previewDprMultiplier(tab.zoom);
          if (previewMultiplier >= api.renderDevicePixelRatio()) {
            upgradedRefs.current[tab.id]?.add(tab.snapshot.current_page);
          } else {
            void renderPageInto(
              tab.id,
              tab.snapshot.current_page,
              tab.zoom,
              tab.background,
              tab.foreground,
            ).catch(() => {
              /* keep the preview if the high-resolution pass fails */
            });
          }

          // Lazy rendering: only render pages near the viewport. The rest will
          // be rendered on demand as the user scrolls (via setVisibleRange →
          // renderVisiblePages). This avoids rendering hundreds of pages
          // upfront on large PDFs.
        } catch (err) {
          // A render timeout is not fatal — the render is still in flight in
          // the background and will populate the page when it lands. Don't
          // set an error (which would hide the page-stack); just stop
          // showing the loading spinner.
          const msg = err instanceof Error ? err.message : String(err);
          if (msg.includes("Timed out")) {
            updateTab(tab.id, { loading: false });
          } else {
            updateTab(tab.id, { loading: false, error: formatError(err) });
          }
        }
        return snapshot;
      } catch (err) {
        updateTab(tempId, { loading: false, error: formatError(err) });
        return null;
      }
    },
    [state.tabs, updateTab, renderPageInto],
  );

  const closeTab = useCallback(
    async (id: string) => {
      const tab = state.tabs.find((t) => t.id === id);
      let warning: string | null = null;
      if (tab && !tab.pending) {
        // Cancel any pending debounced settings call and flush the latest UI
        // state to the backend before closing (design.md:218-222).
        if (debounceRefs.current[id]) {
          clearTimeout(debounceRefs.current[id]);
          delete debounceRefs.current[id];
        }
        try {
          await api.settingsSet(id, {
            page: tab.currentPage,
            zoom: tab.zoom,
            theme: tab.theme,
            background: tab.background,
            font_family: tab.fontFamily,
            pdf_font_family: tab.pdfFontFamily,
            ui_font_scale: tab.uiFontScale,
          });
        } catch {
          // close_document below will still attempt to flush; the warning path
          // handles any remaining failure.
        }
        try {
          const result = await api.closeDocument(id);
          if (!result.settings_flushed && result.warning) {
            warning = result.warning;
          }
        } catch {
          // close_document failing is rare; the tab is still removed from UI.
        }
      }
      setState((prev) => {
        const tabs = prev.tabs.filter((t) => t.id !== id);
        const activeId = prev.activeId === id ? tabs[0]?.id ?? null : prev.activeId;
        return { tabs, activeId, settingsWarning: warning ?? prev.settingsWarning };
      });
      delete zoomRefs.current[id];
      delete bgRefs.current[id];
      delete fgRefs.current[id];
      delete upgradedRefs.current[id];
      if (debounceRefs.current[id]) clearTimeout(debounceRefs.current[id]);
      delete debounceRefs.current[id];
      if (upgradeTimers.current[id]) clearTimeout(upgradeTimers.current[id]);
      delete upgradeTimers.current[id];
    },
    [state.tabs],
  );

  const persistPatch = useCallback(
    (id: string, patch: Partial<TabState> & { zoom?: number }) => {
      const currentId = resolveDocumentId(id);
      updateTab(currentId, patch);
      if (debounceRefs.current[currentId]) {
        clearTimeout(debounceRefs.current[currentId]);
      }
      debounceRefs.current[currentId] = setTimeout(() => {
        void api.settingsSet(currentId, {
          zoom: patch.zoom ?? zoomRefs.current[currentId],
          theme: patch.theme,
          background: patch.background,
          foreground: patch.foreground,
          font_family: patch.fontFamily,
          pdf_font_family: patch.pdfFontFamily,
          ui_font_scale: patch.uiFontScale,
        });
      }, 500);
    },
    [resolveDocumentId, updateTab],
  );

  /** Render pages in [first, last] that are not yet rendered, with bounded
   *  concurrency. Used by setVisibleRange for lazy on-demand rendering.
   *
  /** Re-render the pages in [first,last] at the given zoom/bg/fg as low-res
   *  previews, with bounded concurrency, then schedule the full-DPR upgrade.
   *  Fully fire-and-forget (returns immediately, never blocks the caller) —
   *  used by setBackground/setForeground so a colour change doesn't freeze the
   *  UI while the re-renders run (Tauri dispatches IPC responses on the main
   *  thread, so awaiting a batch of renders would stall interaction). */
  /** Render pages in [first, last] that are not yet rendered, with bounded
   *  concurrency. Used by setVisibleRange for lazy on-demand rendering.
   *
   *  Two-phase progressive render: the first pass renders each newly-visible
   *  page at dpr=1 (a fast low-res preview, ~380ms vs ~2.7s on a phone), so the
   *  viewport fills quickly. A separate settle timer (upgradeVisibleRange)
   *  then promotes these pages to full device-pixel resolution once scrolling
   *  stops. On a DPR=1 display the preview already IS full resolution, so the
   *  upgrade is a no-op (dprMultiplier 1 === full dpr). */
  const renderRange = useCallback(
    async (id: string, first: number, last: number, tab: TabState) => {
      const pages: number[] = [];
      for (let p = first; p <= last; p++) {
        if (p < 1 || p > tab.snapshot.page_count) continue;
        if (tab.renders[p]) continue; // already rendered (preview or full)
        pages.push(p);
      }
      if (pages.length === 0) return;
      const CONCURRENCY = 3;
      let nextIdx = 0;
      const renderNext = async (): Promise<void> => {
        while (true) {
          const idx = nextIdx++;
          if (idx >= pages.length) return;
          // Phase 1: low-res preview (capped multiplier). Fast first paint.
          await renderPageInto(
            id,
            pages[idx],
            tab.zoom,
            tab.background,
            tab.foreground,
            api.previewDprMultiplier(tab.zoom),
          ).catch(() => {
            /* leave placeholder */
          });
        }
      };
      await Promise.all(
        Array.from(
          { length: Math.min(CONCURRENCY, pages.length) },
          () => renderNext(),
        ),
      );
    },
    [renderPageInto],
  );

  /** Upgrade already-rendered preview pages in the visible range to full
   *  device-pixel resolution. Called after scroll settles. Pages that are
   *  already upgraded (or not yet rendered) are skipped.
   *
   *  Only the page currently in view (and one neighbour) is upgraded at a time.
   *  Upgrading the whole ±3 pre-render window (7 pages) at full DPR is far too
   *  expensive on a wide tablet (~5s/page × 7 = 35s) and, because every render
   *  serializes through the single pdfium mutex, those queued upgrades would
   *  starve any new preview pass (e.g. a colour change) for tens of seconds.
   *  The other pages stay at preview quality and get upgraded when scrolled to. */
  const upgradeVisibleRange = useCallback(
    (id: string, first: number, last: number) => {
      const currentId = resolveDocumentId(id);
      const upgraded = upgradedRefs.current[currentId];
      if (!upgraded) return; // tab closed / not open
      // Read the LATEST tab state via the ref — this runs from a setTimeout
      // callback, so the closed-over `state.tabs` would be the snapshot from
      // when the timer was scheduled (possibly before previews landed), making
      // every page look unrendered and skipping the upgrade.
      const tab = findTabByDocumentId(tabsRef.current, currentId);
      if (!tab) return;
      // Centre on the page the user is actually reading; upgrade at most it
      // plus one neighbour rather than the whole pre-render window.
      const centre = tab.currentPage;
      const candidates = [centre, centre - 1, centre + 1].filter(
        (p) => p >= first && p <= last,
      );
      const pages: number[] = [];
      for (const p of candidates) {
        if (p < 1 || p > tab.snapshot.page_count) continue;
        if (!tab.renders[p]) continue; // not even previewed yet
        if (upgraded.has(p)) continue; // already full-res
        pages.push(p);
      }
      if (pages.length === 0) return;
      // Phase 2: full device-pixel-ratio (omit dprMultiplier). Lower
      // concurrency — these are expensive renders; one at a time avoids
      // starving the preview pass of newly-scrolled pages.
      const CONCURRENCY = 1;
      let nextIdx = 0;
      const upgradeNext = (): void => {
        const idx = nextIdx++;
        if (idx >= pages.length) return;
        void renderPageInto(
          currentId,
          pages[idx],
          tab.zoom,
          tab.background,
          tab.foreground,
        )
          .catch(() => {
            /* keep the preview */
          })
          .finally(upgradeNext);
      };
      for (let i = 0; i < CONCURRENCY && i < pages.length; i++) {
        upgradeNext();
      }
    },
    [findTabByDocumentId, renderPageInto, resolveDocumentId],
  );

  /** Re-render the pages in [first,last] at the given zoom/bg/fg as low-res
   *  previews, with bounded concurrency, then schedule the full-DPR upgrade.
   *  Fully fire-and-forget (returns immediately, never blocks the caller) —
   *  used by setBackground/setForeground/setZoom so a colour/zoom change
   *  doesn't freeze the UI while the re-renders run (Tauri dispatches IPC
   *  responses on the main thread, so awaiting a batch of renders would stall
   *  interaction). */
  const rerangePreview = useCallback(
    (
      id: string,
      first: number,
      last: number,
      zoom: number,
      background: string,
      foreground: string | null,
    ) => {
      const currentId = resolveDocumentId(id);
      const upgraded = upgradedRefs.current[currentId];
      if (!upgraded) return;
      const tab = findTabByDocumentId(tabsRef.current, currentId);
      if (!tab) return;
      const pages: number[] = [];
      for (let p = first; p <= last; p++) {
        if (p < 1 || p > tab.snapshot.page_count) continue;
        pages.push(p);
      }
      if (pages.length === 0) return;
      upgraded.clear();
      // Cap concurrency at 2: every render serializes through the single
      // pdfium mutex anyway, and queueing too many in-flight IPCs at once
      // floods the main thread with back-to-back responses, causing the very
      // jank we're trying to avoid.
      const CONCURRENCY = 2;
      let nextIdx = 0;
      const renderNext = (): void => {
        const idx = nextIdx++;
        if (idx >= pages.length) {
          // All previews landed — schedule the high-res upgrade.
          window.clearTimeout(upgradeTimers.current[currentId]);
          upgradeTimers.current[currentId] = window.setTimeout(() => {
            upgradeVisibleRange(currentId, first, last);
          }, 400);
          return;
        }
        void renderPageInto(
          currentId,
          pages[idx],
          zoom,
          background,
          foreground,
          api.previewDprMultiplier(zoom),
        )
          .catch(() => {
            /* keep old bitmap */
          })
          .finally(renderNext);
      };
      for (let i = 0; i < CONCURRENCY && i < pages.length; i++) {
        renderNext();
      }
    },
    [
      findTabByDocumentId,
      renderPageInto,
      resolveDocumentId,
      upgradeVisibleRange,
    ],
  );

  /** Invalidate every existing bitmap and immediately redraw the visible
   *  range plus the current page. Zoom, window-driven fit, background, and
   *  foreground changes all use this single refresh path. */
  const refreshRendering = useCallback(
    (
      id: string,
      tab: TabState,
      zoom: number,
      background: string,
      foreground: string | null,
    ) => {
      const currentId = resolveDocumentId(id);
      window.clearTimeout(upgradeTimers.current[currentId]);
      upgradedRefs.current[currentId]?.clear();
      setState((prev) => ({
        ...prev,
        tabs: prev.tabs.map((candidate) => {
          if (resolveDocumentId(candidate.id) !== currentId) return candidate;
          return { ...candidate, renders: {}, render: null };
        }),
      }));

      rerangePreview(
        currentId,
        tab.visibleRange.first,
        tab.visibleRange.last,
        zoom,
        background,
        foreground,
      );
      void renderPageInto(
        currentId,
        tab.currentPage,
        zoom,
        background,
        foreground,
      ).catch(() => {
        /* the visible-range pass can still replace the invalidated bitmap */
      });
    },
    [renderPageInto, rerangePreview, resolveDocumentId],
  );

  /** Called when the viewport scrolls to a new set of visible pages. Updates
   *  the visible range and triggers rendering of any unrendered pages in it. */
  const setVisibleRange = useCallback(
    (id: string, first: number, last: number) => {
      const currentId = resolveDocumentId(id);
      setState((prev) => ({
        ...prev,
        tabs: prev.tabs.map((t) => {
          if (resolveDocumentId(t.id) !== currentId) return t;
          if (
            t.visibleRange.first === first &&
            t.visibleRange.last === last
          )
            return t;
          return { ...t, visibleRange: { first, last } };
        }),
      }));
      // Render pages in the new range (reads tab from state for current
      // zoom/bg/fg).
      const tab = findTabByDocumentId(state.tabs, currentId);
      // Debounce the high-res upgrade: only promote pages to full DPR once the
      // visible range has been stable for a beat, so continuous scrolling does
      // not fire expensive full-resolution renders that would immediately be
      // scrolled away.
      const scheduleUpgrade = () => {
        if (!upgradedRefs.current[currentId]) return;
        window.clearTimeout(upgradeTimers.current[currentId]);
        upgradeTimers.current[currentId] = window.setTimeout(() => {
          upgradeVisibleRange(currentId, first, last);
        }, 400);
      };
      scheduleUpgrade();
      if (tab) {
        // The first timer can fire while slow previews are still rendering.
        // Re-arm it after the whole preview batch settles so every displayed
        // page gets a guaranteed path to full device-pixel resolution.
        void renderRange(currentId, first, last, tab).finally(scheduleUpgrade);
      }
    },
    [
      state.tabs,
      findTabByDocumentId,
      renderRange,
      resolveDocumentId,
      upgradeVisibleRange,
    ],
  );

  const setZoom = useCallback(
    (id: string, zoom: number) => {
      const currentId = resolveDocumentId(id);
      const tab = findTabByDocumentId(state.tabs, currentId);
      if (!tab) return;
      const next = clampZoom(zoom);
      zoomRefs.current[currentId] = next;
      updateTab(currentId, { zoom: next });
      persistPatch(currentId, { zoom: next });
      refreshRendering(
        currentId,
        tab,
        next,
        tab.background,
        tab.foreground,
      );
    },
    [
      state.tabs,
      findTabByDocumentId,
      persistPatch,
      refreshRendering,
      resolveDocumentId,
      updateTab,
    ],
  );

  const setTheme = useCallback(
    (id: string, theme: Theme) => {
      persistPatch(id, { theme });
    },
    [persistPatch],
  );

  const setBackground = useCallback(
    (id: string, background: string) => {
      const currentId = resolveDocumentId(id);
      const tab = findTabByDocumentId(state.tabs, currentId);
      if (!tab) return;
      bgRefs.current[currentId] = background;
      fgRefs.current[currentId] = tab.foreground;
      updateTab(currentId, { background });
      persistPatch(currentId, { background });
      const zoom = zoomRefs.current[currentId] ?? tab.zoom;
      refreshRendering(
        currentId,
        tab,
        zoom,
        background,
        tab.foreground,
      );
    },
    [
      state.tabs,
      findTabByDocumentId,
      persistPatch,
      refreshRendering,
      resolveDocumentId,
      updateTab,
    ],
  );

  const setForeground = useCallback(
    (id: string, foreground: string | null) => {
      const currentId = resolveDocumentId(id);
      const tab = findTabByDocumentId(state.tabs, currentId);
      if (!tab) return;
      bgRefs.current[currentId] = tab.background;
      fgRefs.current[currentId] = foreground;
      updateTab(currentId, { foreground });
      persistPatch(currentId, { foreground });
      const zoom = zoomRefs.current[currentId] ?? tab.zoom;
      refreshRendering(
        currentId,
        tab,
        zoom,
        tab.background,
        foreground,
      );
    },
    [
      state.tabs,
      findTabByDocumentId,
      persistPatch,
      refreshRendering,
      resolveDocumentId,
      updateTab,
    ],
  );

  const setFontFamily = useCallback(
    (id: string, fontFamily: string | null) => {
      persistPatch(id, { fontFamily });
    },
    [persistPatch],
  );

  const setPdfFontFamily = useCallback(
    (id: string, pdfFontFamily: string | null) => {
      persistPatch(id, { pdfFontFamily });
    },
    [persistPatch],
  );

  const setUiFontScale = useCallback(
    (id: string, scale: number) => {
      persistPatch(id, { uiFontScale: clampFontScale(scale) });
    },
    [persistPatch],
  );

  const goTo = useCallback(
    async (id: string, page: number) => {
      const tab = state.tabs.find((t) => t.id === id);
      if (!tab) return;
      try {
        const snapshot = await api.navigateTo(id, { page, x: 0, y: 0 });
        updateTab(id, {
          snapshot,
          geometriesByPage: {
            ...tab.geometriesByPage,
            [snapshot.geometry.page]: snapshot.geometry,
          },
          currentPage: snapshot.current_page,
          scrollTarget: snapshot.current_page,
          render: tab.renders[snapshot.current_page] ?? tab.render,
          links: tab.linksByPage[snapshot.current_page] ?? tab.links,
        });
        // Ensure the destination page is rendered even if background batch is
        // still in flight or the page was evicted.
        if (!tab.renders[snapshot.current_page]) {
          void renderPageInto(
            id,
            snapshot.current_page,
            zoomRefs.current[id] ?? tab.zoom,
            tab.background,
            tab.foreground,
          );
        }
      } catch (err) {
        updateTab(id, { error: formatError(err) });
      }
    },
    [state.tabs, renderPageInto, updateTab],
  );

  const back = useCallback(
    async (id: string) => {
      const tab = state.tabs.find((t) => t.id === id);
      if (!tab) return;
      try {
        const snapshot = await api.navigationBack(id);
        updateTab(id, {
          snapshot,
          geometriesByPage: {
            ...tab.geometriesByPage,
            [snapshot.geometry.page]: snapshot.geometry,
          },
          currentPage: snapshot.current_page,
          scrollTarget: snapshot.current_page,
          render: tab.renders[snapshot.current_page] ?? tab.render,
          links: tab.linksByPage[snapshot.current_page] ?? tab.links,
        });
        if (!tab.renders[snapshot.current_page]) {
          void renderPageInto(
            id,
            snapshot.current_page,
            zoomRefs.current[id] ?? tab.zoom,
            tab.background,
            tab.foreground,
          );
        }
      } catch (err) {
        updateTab(id, { error: formatError(err) });
      }
    },
    [state.tabs, renderPageInto, updateTab],
  );

  /** Track the visible page without adding it to the navigation history. */
  const setCurrentPage = useCallback(
    (id: string, page: number) => {
      const currentId = resolveDocumentId(id);
      const tab = findTabByDocumentId(tabsRef.current, id);
      if (!tab || tab.pending || tab.currentPage === page) return;
      setState((prev) => ({
        ...prev,
        tabs: prev.tabs.map((t) => {
          if (resolveDocumentId(t.id) !== currentId) return t;
          if (page === t.currentPage) return t;
          return {
            ...t,
            currentPage: page,
            render: t.renders[page] ?? t.render,
            links: t.linksByPage[page] ?? t.links,
          };
        }),
      }));
      void api.settingsSet(currentId, { page }).catch(() => {
        // Closing the tab flushes the latest reading state again.
      });
    },
    [findTabByDocumentId, resolveDocumentId],
  );

  /** Scroll the reader to a page without adding it to the navigation history.
   *  Updates the current page and sets the ContinuousView scroll target. */
  const scrollToPage = useCallback(
    (id: string, page: number) => {
      const tab = findTabByDocumentId(tabsRef.current, id);
      if (!tab || tab.pending) return;
      const currentId = resolveDocumentId(id);
      const clamped = Math.max(1, Math.min(tab.snapshot.page_count || page, page));
      setCurrentPage(id, clamped);
      setState((prev) => ({
        ...prev,
        tabs: prev.tabs.map((t) =>
          resolveDocumentId(t.id) === currentId ? { ...t, scrollTarget: clamped } : t,
        ),
      }));
    },
    [findTabByDocumentId, resolveDocumentId, setCurrentPage],
  );

  const consumeScrollTarget = useCallback((id: string) => {
    setState((prev) => ({
      ...prev,
      tabs: prev.tabs.map((t) =>
        t.id === id && t.scrollTarget != null ? { ...t, scrollTarget: null } : t,
      ),
    }));
  }, []);

  const selectText = useCallback(
    async (
      id: string,
      page: number,
      anchor: ViewportPoint,
      focus: ViewportPoint,
      autoCopy = false,
    ) => {
      try {
        const result = await api.hitTestSelection(id, anchor, focus);
        updateTab(id, { selection: result, selectionPage: page });
        // Double-click word selection: copy the selected word to the clipboard
        // immediately so the user doesn't have to click Copy.
        if (autoCopy && result.text.trim()) {
          try {
            await api.copyText(id, result.text);
            updateTab(id, { copyFeedback: "Copied!" });
            setTimeout(() => updateTab(id, { copyFeedback: null }), 2000);
          } catch {
            // Clipboard may be unavailable; selection highlight still shows.
          }
        }
      } catch (err) {
        updateTab(id, { error: formatError(err) });
      }
    },
    [updateTab],
  );

  const clearSelection = useCallback(
    (id: string) => {
      setState((prev) => ({
        ...prev,
        tabs: prev.tabs.map((t) =>
          t.id === id && (t.selection || t.selectionPage)
            ? { ...t, selection: null, selectionPage: null }
            : t,
        ),
      }));
    },
    [],
  );

  const copySelection = useCallback(
    async (id: string) => {
      const tab = findTabByDocumentId(tabsRef.current, id);
      if (!tab || !tab.selection) return;
      try {
        await api.copyText(id, tab.selection.text);
        updateTab(id, { copyFeedback: "Copied!" });
        setTimeout(() => {
          updateTab(id, { copyFeedback: null });
        }, 2000);
      } catch (err) {
        updateTab(id, { error: formatError(err) });
      }
    },
    [findTabByDocumentId, updateTab],
  );

  const copyActiveSelection = useCallback(() => {
    const activeId = activeIdRef.current;
    const activeSelection = activeId
      ? findTabByDocumentId(tabsRef.current, activeId)?.selection
      : null;
    if (!activeId || !activeSelection?.text.trim()) return false;

    void copySelection(activeId);
    return true;
  }, [copySelection, findTabByDocumentId]);

  useEffect(() => {
    const handleCopyShortcut = (event: KeyboardEvent) => {
      const isPrimaryCopy =
        (event.metaKey || event.ctrlKey) &&
        !event.altKey &&
        !event.shiftKey &&
        event.key.toLowerCase() === "c";
      if (!isPrimaryCopy) return;

      if (isEditableCopyTarget(event.target)) return;
      if (copyActiveSelection()) event.preventDefault();
    };

    window.addEventListener("keydown", handleCopyShortcut);
    return () => window.removeEventListener("keydown", handleCopyShortcut);
  }, [copyActiveSelection]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    listen(COPY_SHORTCUT_EVENT, () => {
      if (isEditableCopyTarget(document.activeElement)) {
        document.execCommand("copy");
        return;
      }
      copyActiveSelection();
    })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {
        // Native menu events only exist inside the desktop Tauri shell.
      });
    return () => {
      if (unlisten) unlisten();
    };
  }, [copyActiveSelection]);

  const openExternal = useCallback(
    async (url: string) => {
      // design.md:317 — show external-jump intent before handing off.
      const ok =
        typeof window !== "undefined" && typeof window.confirm === "function"
          ? window.confirm(`Open this link in your browser?\n\n${url}`)
          : true;
      if (!ok) return;
      try {
        await api.openExternalUrl(url);
      } catch (err) {
        setState((prev) => ({
          ...prev,
          tabs: prev.tabs.map((t) =>
            t.id === prev.activeId ? { ...t, error: formatError(err) } : t,
          ),
        }));
      }
    },
    [],
  );

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    listen("settings:saved", () => {
      setState((prev) => ({ ...prev, settingsWarning: null }));
    })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {
        // Tauri event listening is only available inside the Tauri shell;
        // tests run in jsdom and will hit this path.
      });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    listen("settings:save_failed", (event) => {
      const payload = event.payload as {
        document_id?: string;
        message?: string;
        retries_exhausted?: boolean;
      };
      const suffix = payload.retries_exhausted
        ? " Retries exhausted."
        : " Background retry running.";
      const message = payload.message
        ? `Settings not saved: ${payload.message}.${suffix}`
        : `Settings not saved.${suffix}`;
      setState((prev) => ({ ...prev, settingsWarning: message }));
    })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {
        // Tauri event listening is only available inside the Tauri shell;
        // tests run in jsdom and will hit this path.
      });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    listen("document:identity_changed", (event) => {
      const payload = event.payload as {
        old_document_id: string;
        new_document_id: string;
      };
      // Publish the alias and move render metadata immediately. In-flight
      // promises can settle before React commits the tab rename, so doing this
      // inside the state updater leaves a window where their results are lost.
      documentIdAliasesRef.current[payload.old_document_id] =
        payload.new_document_id;
      if (zoomRefs.current[payload.old_document_id] !== undefined) {
        zoomRefs.current[payload.new_document_id] =
          zoomRefs.current[payload.old_document_id];
        delete zoomRefs.current[payload.old_document_id];
      }
      if (bgRefs.current[payload.old_document_id] !== undefined) {
        bgRefs.current[payload.new_document_id] =
          bgRefs.current[payload.old_document_id];
        delete bgRefs.current[payload.old_document_id];
      }
      if (fgRefs.current[payload.old_document_id] !== undefined) {
        fgRefs.current[payload.new_document_id] =
          fgRefs.current[payload.old_document_id];
        delete fgRefs.current[payload.old_document_id];
      }
      if (upgradedRefs.current[payload.old_document_id] !== undefined) {
        upgradedRefs.current[payload.new_document_id] =
          upgradedRefs.current[payload.old_document_id];
        delete upgradedRefs.current[payload.old_document_id];
      }
      if (debounceRefs.current[payload.old_document_id] !== undefined) {
        debounceRefs.current[payload.new_document_id] =
          debounceRefs.current[payload.old_document_id];
        delete debounceRefs.current[payload.old_document_id];
      }
      if (upgradeTimers.current[payload.old_document_id] !== undefined) {
        upgradeTimers.current[payload.new_document_id] =
          upgradeTimers.current[payload.old_document_id];
        delete upgradeTimers.current[payload.old_document_id];
      }
      setState((prev) => {
        const tabs = prev.tabs.map((t) =>
          t.id === payload.old_document_id
            ? {
                ...t,
                id: payload.new_document_id,
                snapshot: { ...t.snapshot, document_id: payload.new_document_id },
              }
            : t,
        );
        return {
          tabs,
          activeId:
            prev.activeId === payload.old_document_id
              ? payload.new_document_id
              : prev.activeId,
          settingsWarning: prev.settingsWarning,
        };
      });
    })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {
        // Tauri event listening is only available inside the Tauri shell;
        // tests run in jsdom and will hit this path.
      });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  // Fallback: load the outline for the active tab if it hasn't been loaded
  // yet (e.g. the open-flow load was lost due to a race or render timeout).
  // This ensures the outline always appears eventually.
  useEffect(() => {
    const tab = activeTab;
    if (!tab || tab.pending || tab.outline.length > 0) return;
    let cancelled = false;
    void api
      .getOutline(tab.id)
      .then((outline) => {
        if (!cancelled && outline.length > 0) updateTab(tab.id, { outline });
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [activeTab?.id, activeTab?.pending, activeTab, updateTab]);

  const clearSettingsWarning = useCallback(() => {
    setState((prev) => ({ ...prev, settingsWarning: null }));
  }, []);

  return {
    state,
    activeTab,
    open,
    closeTab,
    switchTab: setActive,
    goTo,
    back,
    setZoom,
    setTheme,
    setBackground,
    setForeground,
    setVisibleRange,
    setFontFamily,
    setPdfFontFamily,
    setUiFontScale,
    selectText,
    clearSelection,
    copySelection,
    openExternal,
    clearSettingsWarning,
    setCurrentPage,
    scrollToPage,
    consumeScrollTarget,
  };
}
