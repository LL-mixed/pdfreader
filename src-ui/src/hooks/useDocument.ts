import { useCallback, useEffect, useRef, useState } from "react";
import * as api from "../lib/tauri";
import type { DocumentSessionSnapshot, OutlineNode, RenderResult } from "../lib/types";

export interface DocumentState {
  snapshot: DocumentSessionSnapshot | null;
  outline: OutlineNode[];
  render: RenderResult | null;
  loading: boolean;
  error: string | null;
}

const idle: DocumentState = {
  snapshot: null,
  outline: [],
  render: null,
  loading: false,
  error: null,
};

/**
 * Drives the read loop for one document: open → fetch outline → render the
 * current page. Re-renders when the user navigates.
 */
export function useDocument() {
  const [state, setState] = useState<DocumentState>(idle);
  // Ref mirror of the current snapshot so stable callbacks avoid stale
  // closures while still seeing the latest document id.
  const snapshotRef = useRef<DocumentSessionSnapshot | null>(null);
  const renderPage = useCallback(async (snap: DocumentSessionSnapshot) => {
    const render = await api.renderPage(snap.document_id, snap.current_page, 1);
    setState((prev) => ({ ...prev, render }));
  }, []);

  const open = useCallback(
    async (path: string, page?: number) => {
      setState({ ...idle, loading: true });
      try {
        const snapshot = await api.openDocument(path, page);
        snapshotRef.current = snapshot;
        const outline = await api
          .getOutline(snapshot.document_id)
          .catch(() => [] as OutlineNode[]);
        const render = await api.renderPage(snapshot.document_id, snapshot.current_page, 1);
        setState({ snapshot, outline, render, loading: false, error: null });
        return snapshot;
      } catch (err) {
        setState({ ...idle, loading: false, error: String(err) });
        return null;
      }
    },
    [],
  );

  const goTo = useCallback(async (page: number) => {
    const current = snapshotRef.current;
    if (!current) return;
    setState((prev) => ({ ...prev, loading: true }));
    try {
      const snapshot = await api.navigateTo(current.document_id, { page, x: 0, y: 0 });
      snapshotRef.current = snapshot;
      await renderPage(snapshot);
      setState((prev) => ({ ...prev, snapshot, loading: false }));
    } catch (err) {
      setState((prev) => ({ ...prev, loading: false, error: String(err) }));
    }
  }, [renderPage]);

  const back = useCallback(async () => {
    const current = snapshotRef.current;
    if (!current) return;
    try {
      const snapshot = await api.navigationBack(current.document_id);
      snapshotRef.current = snapshot;
      await renderPage(snapshot);
      setState((prev) => ({ ...prev, snapshot }));
    } catch (err) {
      setState((prev) => ({ ...prev, error: String(err) }));
    }
  }, [renderPage]);

  // Close on unmount: best-effort flush of per-PDF settings (design.md:167-171).
  useEffect(() => {
    const id = snapshotRef.current?.document_id;
    if (!id) return;
    return () => {
      void api.closeDocument(id);
    };
  }, [state.snapshot?.document_id]);

  return { state, open, goTo, back };
}
