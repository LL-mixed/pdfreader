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
const FIRST_PAGE_RENDER_TIMEOUT_MS = 1500;

export interface TabState {
  id: string;
  snapshot: DocumentSessionSnapshot;
  outline: OutlineNode[];
  render: RenderResult | null;
  selection: SelectionResult | null;
  links: LinkAnnotation[];
  zoom: number;
  theme: Theme;
  background: string;
  fontFamily: string | null;
  uiFontScale: number;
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
    selection: null,
    links: [],
    zoom: clampZoom(snapshot.zoom),
    theme: snapshot.theme,
    background: snapshot.background,
    fontFamily: snapshot.font_family,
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
    ui_font_scale: 1,
  };
}

type ZoomMap = { [id: string]: number };
type DebounceMap = { [id: string]: ReturnType<typeof setTimeout> };

export function useTabs() {
  const [state, setState] = useState<TabsState>({
    tabs: [],
    activeId: null,
    settingsWarning: null,
  });
  const zoomRefs = useRef<ZoomMap>({});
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

  const renderForTab = useCallback(
    async (id: string, snap: DocumentSessionSnapshot, scale: number) => {
      const render = await api.renderPage(id, snap.current_page, scale);
      // Fetch link annotations for the page so the UI can render hot zones
      // (design.md:312-319). A missing link layer must not block rendering.
      const links = await api
        .getLinks(id, snap.current_page)
        .catch(() => [] as LinkAnnotation[]);
      updateTab(id, { render, links });
    },
    [updateTab],
  );

  const open = useCallback(
    async (path: string, page?: number) => {
      const tempId = `opening:${++pendingIdRef.current}`;
      const pending: TabState = {
        id: tempId,
        snapshot: makePendingSnapshot(path),
        outline: [],
        render: null,
        selection: null,
        links: [],
        zoom: 1,
        theme: "system",
        background: "#FFFFFF",
        fontFamily: null,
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
        try {
          const renderPromise = api.renderPage(tab.id, tab.snapshot.current_page, tab.zoom);
          const outlinePromise = api.getOutline(tab.id).catch(() => [] as OutlineNode[]);
          const linksPromise = api
            .getLinks(tab.id, tab.snapshot.current_page)
            .catch(() => [] as LinkAnnotation[]);
          const timeoutPromise = new Promise<never>((_, reject) => {
            setTimeout(
              () => reject(new Error("Timed out waiting for first page render")),
              FIRST_PAGE_RENDER_TIMEOUT_MS,
            );
          });
          const [outline, render, links] = await Promise.race([
            Promise.all([outlinePromise, renderPromise, linksPromise]),
            timeoutPromise,
          ]);
          updateTab(tab.id, { outline, render, links, loading: false });
        } catch (err) {
          updateTab(tab.id, { loading: false, error: formatError(err) });
        }
        return snapshot;
      } catch (err) {
        updateTab(tempId, { loading: false, error: formatError(err) });
        return null;
      }
    },
    [state.tabs, updateTab],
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
          font_family: patch.fontFamily,
          ui_font_scale: patch.uiFontScale,
        });
      }, 500);
    },
    [updateTab],
  );

  const setZoom = useCallback(
    async (id: string, zoom: number) => {
      const tab = state.tabs.find((t) => t.id === id);
      if (!tab) return;
      const next = clampZoom(zoom);
      zoomRefs.current[id] = next;
      updateTab(id, { zoom: next, loading: true });
      try {
        await renderForTab(id, tab.snapshot, next);
        updateTab(id, { loading: false });
        persistPatch(id, { zoom: next });
      } catch (err) {
        updateTab(id, { loading: false, error: formatError(err) });
      }
    },
    [state.tabs, renderForTab, updateTab, persistPatch],
  );

  const setTheme = useCallback(
    (id: string, theme: Theme) => {
      persistPatch(id, { theme });
    },
    [persistPatch],
  );

  const setBackground = useCallback(
    (id: string, background: string) => {
      persistPatch(id, { background });
    },
    [persistPatch],
  );

  const setFontFamily = useCallback(
    (id: string, fontFamily: string | null) => {
      persistPatch(id, { fontFamily });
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
      updateTab(id, { loading: true });
      try {
        const snapshot = await api.navigateTo(id, { page, x: 0, y: 0 });
        updateTab(id, { snapshot, loading: false });
        await renderForTab(id, snapshot, zoomRefs.current[id] ?? tab.zoom);
      } catch (err) {
        updateTab(id, { loading: false, error: formatError(err) });
      }
    },
    [state.tabs, renderForTab, updateTab],
  );

  const back = useCallback(
    async (id: string) => {
      const tab = state.tabs.find((t) => t.id === id);
      if (!tab) return;
      try {
        const snapshot = await api.navigationBack(id);
        updateTab(id, { snapshot });
        await renderForTab(id, snapshot, zoomRefs.current[id] ?? tab.zoom);
      } catch (err) {
        updateTab(id, { error: formatError(err) });
      }
    },
    [state.tabs, renderForTab, updateTab],
  );

  const selectText = useCallback(
    async (id: string, anchor: ViewportPoint, focus: ViewportPoint) => {
      try {
        const result = await api.hitTestSelection(id, anchor, focus);
        updateTab(id, { selection: result });
      } catch (err) {
        updateTab(id, { error: formatError(err) });
      }
    },
    [updateTab],
  );

  const clearSelection = useCallback(
    (id: string) => {
      updateTab(id, { selection: null });
    },
    [updateTab],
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
    setFontFamily,
    setUiFontScale,
    selectText,
    clearSelection,
    copySelection,
    openExternal,
    clearSettingsWarning,
  };
}
