import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { previewDprMultiplier } from "../lib/tauri";

const invoke = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invoke(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn().mockResolvedValue(0),
}));

import { useTabs } from "./useTabs";
import type { DocumentSessionSnapshot, RenderResult } from "../lib/types";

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

const render1: RenderResult = {
  cache_url: "cache://localhost/doc-1/page-1-scale-1.png",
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
  vi.clearAllMocks();
});

describe("useTabs", () => {
  it("creates a pending tab while open_document is in flight and replaces it with the real tab", async () => {
    let resolveOpen: (value: DocumentSessionSnapshot) => void;
    const openPromise = new Promise<DocumentSessionSnapshot>((resolve) => {
      resolveOpen = resolve;
    });
    invoke.mockImplementation((cmd: string) => {
      if (cmd === "open_document") return openPromise;
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "render_page") return Promise.resolve(render1);
      if (cmd === "get_links") return Promise.resolve([]);
      return Promise.reject(new Error(`unhandled ${cmd}`));
    });

    const { result } = renderHook(() => useTabs());
    act(() => {
      void result.current.open("/tmp/x.pdf");
    });

    expect(result.current.state.tabs).toHaveLength(1);
    expect(result.current.state.tabs[0].pending).toBe(true);
    expect(result.current.state.tabs[0].loading).toBe(true);
    expect(result.current.state.activeId).toBe(result.current.state.tabs[0].id);

    await act(async () => {
      resolveOpen!(snapshot);
    });

    await waitFor(() => expect(result.current.state.tabs[0].pending).toBeFalsy());
    expect(result.current.state.tabs[0].snapshot?.document_id).toBe("doc-1");
    expect(result.current.state.tabs[0].render).toEqual(render1);
  });

  it("surfaces an error when open_document fails", async () => {
    invoke.mockRejectedValue(new Error("cannot open file"));
    const { result } = renderHook(() => useTabs());
    await act(async () => {
      await result.current.open("/bad.pdf");
    });
    await waitFor(() => expect(result.current.state.tabs[0].error).not.toBeNull());
    expect(result.current.state.tabs[0].loading).toBe(false);
    expect(result.current.state.tabs[0].snapshot?.path).toBe("/bad.pdf");
  });

  it("surfaces structured render_page errors as readable text", async () => {
    invoke.mockImplementation((cmd: string) => {
      if (cmd === "open_document") return Promise.resolve(snapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "render_page") {
        return Promise.reject({
          kind: "render_failed",
          message: "render failed for page 1: PDFium unavailable",
          reason: "PDFium unavailable",
        });
      }
      if (cmd === "get_links") return Promise.resolve([]);
      return Promise.reject(new Error(`unhandled ${cmd}`));
    });

    const { result } = renderHook(() => useTabs());
    await act(async () => {
      await result.current.open("/tmp/x.pdf");
    });

    await waitFor(() => {
      expect(result.current.state.tabs[0].error).toBe(
        "render failed for page 1: PDFium unavailable",
      );
    });
    expect(result.current.state.tabs[0].render).toBeNull();
  });

  it("surfaces close_document flush warnings as settingsWarning", async () => {
    invoke.mockImplementation((cmd: string) => {
      if (cmd === "open_document") return Promise.resolve(snapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "render_page") return Promise.resolve(render1);
      if (cmd === "get_links") return Promise.resolve([]);
      if (cmd === "close_document") {
        return Promise.resolve({
          settings_flushed: false,
          warning: "settings_not_flushed: disk full",
        });
      }
      return Promise.reject(new Error(`unhandled ${cmd}`));
    });

    const { result } = renderHook(() => useTabs());
    await act(async () => {
      await result.current.open("/tmp/x.pdf");
    });
    const id = result.current.state.tabs[0].id;

    await act(async () => {
      await result.current.closeTab(id);
    });

    expect(result.current.state.settingsWarning).toContain("disk full");
  });

  it("re-renders visible pages with the new background when setBackground is called", async () => {
    invoke.mockImplementation((cmd: string) => {
      if (cmd === "open_document") return Promise.resolve(snapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "render_page") return Promise.resolve(render1);
      if (cmd === "get_links") return Promise.resolve([]);
      if (cmd === "settings_set") return Promise.resolve(snapshot);
      return Promise.reject(new Error(`unhandled ${cmd}`));
    });

    const { result } = renderHook(() => useTabs());
    await act(async () => {
      await result.current.open("/tmp/x.pdf");
    });
    const id = result.current.state.tabs[0].id;
    invoke.mockClear();

    await act(async () => {
      await result.current.setBackground(id, "#FF0000");
    });

    await waitFor(() => expect(result.current.state.tabs[0].loading).toBe(false));
    expect(result.current.state.tabs[0].background).toBe("#FF0000");
    const renderCalls = invoke.mock.calls.filter((c) => c[0] === "render_page");
    // Lazy rendering: only the visible range is re-rendered (page 1 by default).
    // Each render carries the new background colour.
    expect(renderCalls.length).toBeGreaterThanOrEqual(1);
    for (const call of renderCalls) {
      expect((call[1] as { background: string }).background).toBe("#FF0000");
    }
  });

  it("clears all page renders when setZoom is called so every page uses the new zoom", async () => {
    invoke.mockImplementation((cmd: string) => {
      if (cmd === "open_document") return Promise.resolve(snapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "render_page") return Promise.resolve(render1);
      if (cmd === "get_links") return Promise.resolve([]);
      if (cmd === "settings_set") return Promise.resolve(snapshot);
      return Promise.reject(new Error(`unhandled ${cmd}`));
    });

    const { result } = renderHook(() => useTabs());
    await act(async () => {
      await result.current.open("/tmp/x.pdf");
    });
    const id = result.current.state.tabs[0].id;

    // Pre-render pages 1..3 so we can verify the cache is cleared globally.
    act(() => {
      result.current.setVisibleRange(id, 1, 3);
    });
    await waitFor(() => expect(Object.keys(result.current.state.tabs[0].renders).length).toBe(3));

    invoke.mockClear();
    act(() => {
      void result.current.setZoom(id, 2);
    });

    // All cached renders must be dropped immediately so scrolling does not show
    // stale-zoom pages.
    await waitFor(() => expect(Object.keys(result.current.state.tabs[0].renders).length).toBe(0));
    expect(result.current.state.tabs[0].zoom).toBe(2);

    // The visible range is re-rendered at the new zoom in the background.
    // The IPC scale is zoom × previewDprMultiplier(zoom) because previewDprMultiplier
    // caps the preview resolution for fast first paint.
    await waitFor(() => expect(invoke.mock.calls.some((c) => c[0] === "render_page")).toBe(true));
    const renderCalls = invoke.mock.calls.filter((c) => c[0] === "render_page");
    const expectedScale = 2 * previewDprMultiplier(2);
    for (const call of renderCalls) {
      expect((call[1] as { scale: number }).scale).toBe(expectedScale);
    }
  });

  it("closes a pending tab without invoking close_document", async () => {
    invoke.mockImplementation((cmd: string) => {
      if (cmd === "open_document") return new Promise(() => {});
      return Promise.reject(new Error(`unhandled ${cmd}`));
    });
    const { result } = renderHook(() => useTabs());
    act(() => {
      void result.current.open("/tmp/never.pdf");
    });
    const pendingId = result.current.state.tabs[0].id;
    act(() => {
      result.current.closeTab(pendingId);
    });
    expect(result.current.state.tabs).toHaveLength(0);
    expect(invoke.mock.calls.some((call) => call[0] === "close_document")).toBe(false);
  });
});
