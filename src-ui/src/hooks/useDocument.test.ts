import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// Mock the Tauri invoke bridge before importing the hook.
const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invoke(...args),
}));

import { useDocument } from "./useDocument";
import { renderDevicePixelRatio } from "../lib/tauri";
import type { DocumentSessionSnapshot, OutlineNode, RenderResult } from "../lib/types";

const snapshot: DocumentSessionSnapshot = {
  document_id: "doc-1",
  path: "/tmp/x.pdf",
  page_count: 3,
  current_page: 1,
  geometry: { page: 1, width_pt: 595, height_pt: 842, rotation: 0 },
  can_go_back: false,
  zoom: 1,
  theme: "light",
  background: "#FFFFFF",
    font_family: null,
    pdf_font_family: null,
    foreground: null,
    ui_font_scale: 1,
};

const outline: OutlineNode[] = [{ title: "Intro", page: 1, children: [] }];
const render1: RenderResult = {
  cache_url: "file:///cache/p1.png",
  page: 1,
  scale: 1,
  width: 595,
  height: 842,
  content_revision: 1,
};

beforeEach(() => {
  invoke.mockReset();
});

afterEach(() => {
  vi.useRealTimers();
  vi.clearAllMocks();
});

describe("useDocument", () => {
  it("opens a document and loads outline + first page render", async () => {
    invoke
      .mockResolvedValueOnce(snapshot) // open_document
      .mockResolvedValueOnce(outline) // get_outline
      .mockResolvedValueOnce(render1); // render_page

    const { result } = renderHook(() => useDocument());
    await act(async () => {
      await result.current.open("/tmp/x.pdf");
    });

    await waitFor(() => expect(result.current.state.render).not.toBeNull());
    expect(result.current.state.snapshot?.document_id).toBe("doc-1");
    expect(result.current.state.outline).toEqual(outline);
    expect(invoke).toHaveBeenNthCalledWith(1, "open_document", { path: "/tmp/x.pdf", page: null });
    expect(invoke).toHaveBeenNthCalledWith(2, "get_outline", { documentId: "doc-1" });
    expect(invoke).toHaveBeenNthCalledWith(3, "render_page", {
      documentId: "doc-1",
      page: 1,
      scale: renderDevicePixelRatio(),
      background: null,
      foreground: null,
    });
  });

  it("surfaces errors when open fails", async () => {
    invoke.mockRejectedValue(new Error("missing"));
    const { result } = renderHook(() => useDocument());
    await act(async () => {
      await result.current.open("/bad.pdf");
    });
    await waitFor(() => expect(result.current.state.error).not.toBeNull());
    expect(result.current.state.snapshot).toBeNull();
  });

  it("persists zoom changes via settings_set after debounce", async () => {
    vi.useFakeTimers();
    invoke
      .mockResolvedValueOnce(snapshot)
      .mockResolvedValueOnce([])
      .mockResolvedValueOnce(render1)
      .mockResolvedValueOnce({ ...snapshot, current_page: 1 })
      .mockResolvedValueOnce({ ...render1, scale: 1.25 })
      .mockResolvedValueOnce({ schema_version: 1, document_id: "doc-1", reading: { zoom: 1.25 } });

    const { result } = renderHook(() => useDocument());
    await act(async () => {
      await result.current.open("/tmp/x.pdf");
    });

    await act(async () => {
      await result.current.setZoom(1.25);
    });

    expect(result.current.state.zoom).toBe(1.25);
    expect(invoke).toHaveBeenCalledWith("render_page", {
      documentId: "doc-1",
      page: 1,
      scale: 1.25 * renderDevicePixelRatio(),
      background: null,
      foreground: null,
    });

    act(() => {
      vi.runAllTimers();
    });

    expect(invoke).toHaveBeenCalledWith("settings_set", {
      documentId: "doc-1",
      patch: { zoom: 1.25 },
    });

    vi.useRealTimers();
  });

  it("navigates to a page and re-renders", async () => {
    const navigated: DocumentSessionSnapshot = { ...snapshot, current_page: 3, can_go_back: true };
    const render3: RenderResult = { ...render1, page: 3, cache_url: "file:///cache/p3.png" };
    invoke
      .mockResolvedValueOnce(snapshot)
      .mockResolvedValueOnce([])
      .mockResolvedValueOnce(render1)
      .mockResolvedValueOnce(navigated)
      .mockResolvedValueOnce(render3);

    const { result } = renderHook(() => useDocument());
    await act(async () => {
      await result.current.open("/tmp/x.pdf");
    });
    await act(async () => {
      await result.current.goTo(3);
    });

    await waitFor(() => expect(result.current.state.snapshot?.current_page).toBe(3));
    expect(result.current.state.render?.cache_url).toBe("file:///cache/p3.png");
  });
});
