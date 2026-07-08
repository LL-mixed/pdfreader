import { useCallback, useEffect, useRef, useState } from "react";
import { formatError } from "../lib/errors";
import * as api from "../lib/tauri";
import type {
  DocumentSessionSnapshot,
  OutlineNode,
  RenderResult,
  SelectionResult,
  Theme,
  ViewportPoint,
} from "../lib/types";

export interface DocumentState {
  snapshot: DocumentSessionSnapshot | null;
  outline: OutlineNode[];
  render: RenderResult | null;
  selection: SelectionResult | null;
  zoom: number;
  theme: Theme;
  background: string;
  fontFamily: string | null;
  pdfFontFamily: string | null;
  uiFontScale: number;
  loading: boolean;
  error: string | null;
}

const idle: DocumentState = {
  snapshot: null,
  outline: [],
  render: null,
  selection: null,
  zoom: 1,
  theme: "system",
  background: "#FFFFFF",
  fontFamily: null,
  pdfFontFamily: null,
  uiFontScale: 1,
  loading: false,
  error: null,
};

const clampZoom = (z: number) => Math.max(0.25, Math.min(5, z));
const clampFontScale = (s: number) => Math.max(0.85, Math.min(1.3, s));

/**
 * Drives the read loop for one document: open → fetch outline → render the
 * current page. Re-renders when the user navigates.
 */
export function useDocument() {
  const [state, setState] = useState<DocumentState>(idle);
  // Ref mirror of the current snapshot so stable callbacks avoid stale
  // closures while still seeing the latest document id.
  const snapshotRef = useRef<DocumentSessionSnapshot | null>(null);
  const zoomRef = useRef<number>(1);
  const debounceRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const renderPage = useCallback(async (snap: DocumentSessionSnapshot, scale: number) => {
    const render = await api.renderPage(snap.document_id, snap.current_page, scale);
    setState((prev) => ({ ...prev, render }));
  }, []);

  const open = useCallback(
    async (path: string, page?: number) => {
      setState({ ...idle, loading: true });
      try {
        const snapshot = await api.openDocument(path, page);
        snapshotRef.current = snapshot;
        const initialZoom = clampZoom(snapshot.zoom);
        zoomRef.current = initialZoom;
        const outline = await api
          .getOutline(snapshot.document_id)
          .catch(() => [] as OutlineNode[]);
        const render = await api.renderPage(
          snapshot.document_id,
          snapshot.current_page,
          initialZoom,
        );
        setState({
          snapshot,
          outline,
          render,
          selection: null,
          zoom: initialZoom,
          theme: snapshot.theme,
          background: snapshot.background,
          fontFamily: snapshot.font_family,
          pdfFontFamily: snapshot.pdf_font_family,
          uiFontScale: snapshot.ui_font_scale,
          loading: false,
          error: null,
        });
        return snapshot;
      } catch (err) {
        setState({ ...idle, loading: false, error: formatError(err) });
        return null;
      }
    },
    [],
  );

  const persistPatch = useCallback(
    (patch: Partial<DocumentState> & { zoom?: number }) => {
      const current = snapshotRef.current;
      if (!current) return;
      setState((prev) => ({ ...prev, ...patch }));
      if (debounceRef.current) clearTimeout(debounceRef.current);
      debounceRef.current = setTimeout(() => {
        void api.settingsSet(current.document_id, {
          zoom: patch.zoom ?? zoomRef.current,
          theme: patch.theme,
          background: patch.background,
          font_family: patch.fontFamily,
          pdf_font_family: patch.pdfFontFamily,
          ui_font_scale: patch.uiFontScale,
        });
      }, 500);
    },
    [],
  );

  const setZoom = useCallback(
    async (zoom: number) => {
      const current = snapshotRef.current;
      if (!current) return;
      const next = clampZoom(zoom);
      zoomRef.current = next;
      setState((prev) => ({ ...prev, zoom: next, loading: true }));
      try {
        await renderPage(current, next);
        setState((prev) => ({ ...prev, loading: false }));
        persistPatch({ zoom: next });
      } catch (err) {
        setState((prev) => ({ ...prev, loading: false, error: formatError(err) }));
      }
    },
    [renderPage, persistPatch],
  );

  const setTheme = useCallback(
    (theme: Theme) => {
      persistPatch({ theme });
    },
    [persistPatch],
  );

  const setBackground = useCallback(
    (background: string) => {
      persistPatch({ background });
    },
    [persistPatch],
  );

  const setFontFamily = useCallback(
    (fontFamily: string | null) => {
      persistPatch({ fontFamily });
    },
    [persistPatch],
  );

  const setUiFontScale = useCallback(
    (scale: number) => {
      persistPatch({ uiFontScale: clampFontScale(scale) });
    },
    [persistPatch],
  );

  const goTo = useCallback(
    async (page: number) => {
      const current = snapshotRef.current;
      if (!current) return;
      setState((prev) => ({ ...prev, loading: true }));
      try {
        const snapshot = await api.navigateTo(current.document_id, { page, x: 0, y: 0 });
        snapshotRef.current = snapshot;
        await renderPage(snapshot, zoomRef.current);
        setState((prev) => ({ ...prev, snapshot, loading: false }));
      } catch (err) {
        setState((prev) => ({ ...prev, loading: false, error: formatError(err) }));
      }
    },
    [renderPage],
  );

  const back = useCallback(async () => {
    const current = snapshotRef.current;
    if (!current) return;
    try {
      const snapshot = await api.navigationBack(current.document_id);
      snapshotRef.current = snapshot;
      await renderPage(snapshot, zoomRef.current);
      setState((prev) => ({ ...prev, snapshot }));
    } catch (err) {
      setState((prev) => ({ ...prev, error: formatError(err) }));
    }
  }, [renderPage]);

  const selectText = useCallback(
    async (anchor: ViewportPoint, focus: ViewportPoint) => {
      const current = snapshotRef.current;
      if (!current) return;
      try {
        const result = await api.hitTestSelection(current.document_id, anchor, focus);
        setState((prev) => ({ ...prev, selection: result }));
      } catch (err) {
        setState((prev) => ({ ...prev, error: formatError(err) }));
      }
    },
    [],
  );

  const clearSelection = useCallback(() => {
    setState((prev) => ({ ...prev, selection: null }));
  }, []);

  const copySelection = useCallback(async () => {
    const current = snapshotRef.current;
    if (!current || !state.selection) return;
    try {
      await api.copyText(current.document_id, state.selection.text);
    } catch (err) {
      setState((prev) => ({ ...prev, error: formatError(err) }));
    }
  }, [state.selection]);

  // Close on unmount: best-effort flush of per-PDF settings (design.md:167-171).
  useEffect(() => {
    const id = snapshotRef.current?.document_id;
    if (!id) return;
    return () => {
      void api.closeDocument(id);
    };
  }, [state.snapshot?.document_id]);

  return {
    state,
    open,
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
  };
}
