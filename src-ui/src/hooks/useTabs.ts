import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { formatError } from "../lib/errors";
import * as api from "../lib/tauri";
import type {
  DocumentSessionSnapshot,
  LinkAnnotation,
  OutlineNode,
  RenderResult,
  SelectionResult,
  Theme,
  ViewportPoint,
} from "../lib/types";

/** Maximum time after `open_document` returns before the first page must be
 *  rendered or transition to an actionable error (design.md:236). */
const FIRST_PAGE_RENDER_TIMEOUT_MS = 15000;

export interface TabState {
  id: string;
  snapshot: DocumentSessionSnapshot;
  outline: OutlineNode[];
  /** Mirror of the current page's render (kept for tests / legacy readers). */
  render: RenderResult | null;
  /** All rendered page bitmaps, keyed by 1-based page number. */
  renders: Record<number, RenderResult>;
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
    linksByPage: {},
    links: [],
    selection: null,
    selectionPage: null,
    currentPage: snapshot.current_page,
    scrollTarget: snapshot.current_page,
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
  const pendingIdRef = useRef(0);

  const activeTab = state.tabs.find((t) => t.id === state.activeId) ?? null;

  const setActive = useCallback((id: string) => {
    setState((prev) => ({ ...prev, activeId: id }));
  }, []);

  const updateTab = useCallback(
    (id: string, patch: Partial<TabState>) => {
      setState((prev) => ({
        ...prev,
        tabs: prev.tabs.map((t) => (t.id === id ? { ...t, ...patch } : t)),
      }));
    },
    [],
  );

  /** Render a single page and merge it into the renders/links maps.
   *
   *  Stale-scale guard (Bug 12): a page can have multiple in-flight renders
   *  at different scales — the open flow fires background renders at the
   *  initial zoom, then fit-width / manual zoom triggers a re-render at a new
   *  zoom. Whichever resolves last would otherwise win, so a slow 1.0-scale
   *  render can clobber a fresh fit-scale render and leave pages 2..N at the
   *  wrong scale. We drop any render whose requested scale no longer matches
   *  the tab's current desired zoom (`zoomRefs`). */
  const renderPageInto = useCallback(
    async (
      id: string,
      page: number,
      scale: number,
      background: string,
      foreground?: string | null,
    ) => {
      const render = await api.renderPage(id, page, scale, background, foreground ?? undefined);
      const links = await api
        .getLinks(id, page)
        .catch(() => [] as LinkAnnotation[]);
      // Drop renders requested at a zoom/background/foreground the user has
      // since moved away from (zoom race + bg/fg re-render races).
      const desired = zoomRefs.current[id];
      const desiredBg = bgRefs.current[id];
      const desiredFg = fgRefs.current[id];
      if (desired !== undefined && Math.abs(desired - scale) > 1e-6) return;
      if (desiredBg !== undefined && desiredBg !== background) return;
      if (desiredFg !== undefined && desiredFg !== (foreground ?? null)) return;
      setState((prev) => ({
        ...prev,
        tabs: prev.tabs.map((t) => {
          if (t.id !== id) return t;
          const renders = { ...t.renders, [page]: render };
          const linksByPage = { ...t.linksByPage, [page]: links };
          // Keep the current-page mirror in sync when it changes.
          const renderMirror = renders[t.currentPage] ?? t.render;
          const linksMirror = linksByPage[t.currentPage] ?? t.links;
          return { ...t, renders, linksByPage, render: renderMirror, links: linksMirror };
        }),
      }));
    },
    [],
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
        linksByPage: {},
        links: [],
        selection: null,
        selectionPage: null,
        currentPage: page ?? 1,
        scrollTarget: page ?? 1,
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
        try {
          // Load the outline INDEPENDENTLY of the first-page render. If the
          // render fails (or times out), the outline must still be shown —
          // previously they were bundled in a Promise.all + race, so a render
          // failure silently discarded the outline too.
          // Load the outline independently of the first-page render so a render
          // failure/timeout can't discard it.
          void api
            .getOutline(tab.id)
            .then((outline) => updateTab(tab.id, { outline }))
            .catch(() => {});
          const renderPromise = api.renderPage(
            tab.id,
            tab.snapshot.current_page,
            tab.zoom,
            tab.background,
            tab.foreground ?? undefined,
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
      if (debounceRefs.current[id]) clearTimeout(debounceRefs.current[id]);
      delete debounceRefs.current[id];
    },
    [state.tabs],
  );

  const persistPatch = useCallback(
    (id: string, patch: Partial<TabState> & { zoom?: number }) => {
      updateTab(id, patch);
      if (debounceRefs.current[id]) clearTimeout(debounceRefs.current[id]);
      debounceRefs.current[id] = setTimeout(() => {
        void api.settingsSet(id, {
          zoom: patch.zoom ?? zoomRefs.current[id],
          theme: patch.theme,
          background: patch.background,
          foreground: patch.foreground,
          font_family: patch.fontFamily,
          pdf_font_family: patch.pdfFontFamily,
          ui_font_scale: patch.uiFontScale,
        });
      }, 500);
    },
    [updateTab],
  );

  /** Render pages in [first, last] that are not yet rendered, with bounded
   *  concurrency. Used by setVisibleRange for lazy on-demand rendering. */
  const renderRange = useCallback(
    (id: string, first: number, last: number, tab: TabState) => {
      const pages: number[] = [];
      for (let p = first; p <= last; p++) {
        if (p < 1 || p > tab.snapshot.page_count) continue;
        if (tab.renders[p]) continue; // already rendered
        pages.push(p);
      }
      if (pages.length === 0) return;
      const CONCURRENCY = 3;
      let nextIdx = 0;
      const renderNext = (): void => {
        const idx = nextIdx++;
        if (idx >= pages.length) return;
        void renderPageInto(
          id,
          pages[idx],
          tab.zoom,
          tab.background,
          tab.foreground,
        )
          .catch(() => {
            /* leave placeholder */
          })
          .finally(renderNext);
      };
      for (let i = 0; i < CONCURRENCY && i < pages.length; i++) {
        renderNext();
      }
    },
    // renderPageInto is used inside; the linter may flag it as unnecessary
    // because it's a stable useCallback, but we keep it for correctness.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [renderPageInto],
  );

  /** Called when the viewport scrolls to a new set of visible pages. Updates
   *  the visible range and triggers rendering of any unrendered pages in it. */
  const setVisibleRange = useCallback(
    (id: string, first: number, last: number) => {
      setState((prev) => ({
        ...prev,
        tabs: prev.tabs.map((t) => {
          if (t.id !== id) return t;
          if (
            t.visibleRange.first === first &&
            t.visibleRange.last === last
          )
            return t;
          return { ...t, visibleRange: { first, last } };
        }),
      }));
      // Render pages in the new range (reads tab from state for current
      // zoom/bg/fg — use a microtask to get the updated state).
      const tab = state.tabs.find((t) => t.id === id);
      if (tab) renderRange(id, first, last, tab);
    },
    [state.tabs, renderRange],
  );

  const setZoom = useCallback(
    async (id: string, zoom: number) => {
      const tab = state.tabs.find((t) => t.id === id);
      if (!tab) return;
      const next = clampZoom(zoom);
      zoomRefs.current[id] = next;
      // Do NOT clear renders — keep old bitmaps visible until the new ones
      // arrive (the stale-scale guard in renderPageInto drops renders at the
      // wrong scale). Clearing renders causes a placeholder flash (卡顿) and
      // because placeholders differ in size from bitmaps, the scroll position
      // jumps (偏移).
      updateTab(id, { zoom: next, loading: true });
      try {
        // Lazy: only re-render the visible range, not all pages.
        const { first, last } = tab.visibleRange;
        const pages: number[] = [];
        for (let p = first; p <= last; p++) {
          if (p >= 1 && p <= tab.snapshot.page_count) pages.push(p);
        }
        await Promise.all(
          pages.map((p) =>
            renderPageInto(id, p, next, tab.background, tab.foreground),
          ),
        );
        updateTab(id, { loading: false });
        persistPatch(id, { zoom: next });
      } catch (err) {
        updateTab(id, { loading: false, error: formatError(err) });
      }
    },
    [state.tabs, renderPageInto, updateTab, persistPatch],
  );

  const setTheme = useCallback(
    (id: string, theme: Theme) => {
      persistPatch(id, { theme });
    },
    [persistPatch],
  );

  const setBackground = useCallback(
    async (id: string, background: string) => {
      const tab = state.tabs.find((t) => t.id === id);
      if (!tab) return;
      // The paper colour is baked into the bitmap at render time, so a change
      // must re-render. Only re-render the visible range (lazy); other pages
      // will re-render on scroll with the new bg from the cache.
      bgRefs.current[id] = background;
      fgRefs.current[id] = tab.foreground;
      // Don't clear renders — keep old bitmaps visible (stale-bg guard drops
      // re-renders at the wrong bg). Avoids placeholder flash.
      updateTab(id, { background, loading: true });
      try {
        const { first, last } = tab.visibleRange;
        const zoom = zoomRefs.current[id] ?? tab.zoom;
        const pages: number[] = [];
        for (let p = first; p <= last; p++) {
          if (p >= 1 && p <= tab.snapshot.page_count) pages.push(p);
        }
        await Promise.all(
          pages.map((p) => renderPageInto(id, p, zoom, background, tab.foreground)),
        );
        updateTab(id, { loading: false });
        persistPatch(id, { background });
      } catch (err) {
        updateTab(id, { loading: false, error: formatError(err) });
      }
    },
    [state.tabs, renderPageInto, updateTab, persistPatch],
  );

  const setForeground = useCallback(
    async (id: string, foreground: string | null) => {
      const tab = state.tabs.find((t) => t.id === id);
      if (!tab) return;
      // The ink colour is baked into the bitmap at render time, so a change
      // must re-render. Only re-render the visible range (lazy).
      fgRefs.current[id] = foreground;
      // Don't clear renders — keep old bitmaps visible (stale-fg guard drops
      // re-renders at the wrong fg). Avoids placeholder flash.
      updateTab(id, { foreground, loading: true });
      try {
        const { first, last } = tab.visibleRange;
        const zoom = zoomRefs.current[id] ?? tab.zoom;
        const pages: number[] = [];
        for (let p = first; p <= last; p++) {
          if (p >= 1 && p <= tab.snapshot.page_count) pages.push(p);
        }
        await Promise.all(
          pages.map((p) => renderPageInto(id, p, zoom, tab.background, foreground)),
        );
        updateTab(id, { loading: false });
        persistPatch(id, { foreground });
      } catch (err) {
        updateTab(id, { loading: false, error: formatError(err) });
      }
    },
    [state.tabs, renderPageInto, updateTab, persistPatch],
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

  /** Advance the current page locally (continuous scroll — no back-stack
   *  entry, no IPC). Mirrors render/links from the maps. */
  const setCurrentPage = useCallback(
    (id: string, page: number) => {
      setState((prev) => ({
        ...prev,
        tabs: prev.tabs.map((t) => {
          if (t.id !== id) return t;
          if (page === t.currentPage) return t;
          return {
            ...t,
            currentPage: page,
            render: t.renders[page] ?? t.render,
            links: t.linksByPage[page] ?? t.links,
          };
        }),
      }));
    },
    [],
  );

  /** Scroll the reader to a page locally (continuous scroll — no back-stack
   *  entry, no IPC, design.md:558). Updates the current page and sets a
   *  scroll target the ContinuousView consumes. */
  const scrollToPage = useCallback(
    (id: string, page: number) => {
      setState((prev) => ({
        ...prev,
        tabs: prev.tabs.map((t) => {
          if (t.id !== id) return t;
          const total = t.snapshot.page_count;
          const clamped = Math.max(1, Math.min(total || page, page));
          if (clamped === t.currentPage && t.scrollTarget === clamped) return t;
          return {
            ...t,
            currentPage: clamped,
            scrollTarget: clamped,
            render: t.renders[clamped] ?? t.render,
            links: t.linksByPage[clamped] ?? t.links,
          };
        }),
      }));
    },
    [],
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
      const tab = state.tabs.find((t) => t.id === id);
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
    [state.tabs, updateTab],
  );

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
        if (zoomRefs.current[payload.old_document_id] !== undefined) {
          zoomRefs.current[payload.new_document_id] = zoomRefs.current[payload.old_document_id];
          delete zoomRefs.current[payload.old_document_id];
        }
        if (bgRefs.current[payload.old_document_id] !== undefined) {
          bgRefs.current[payload.new_document_id] = bgRefs.current[payload.old_document_id];
          delete bgRefs.current[payload.old_document_id];
        }
        if (debounceRefs.current[payload.old_document_id] !== undefined) {
          debounceRefs.current[payload.new_document_id] = debounceRefs.current[payload.old_document_id];
          delete debounceRefs.current[payload.old_document_id];
        }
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
