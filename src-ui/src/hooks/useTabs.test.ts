import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { previewDprMultiplier } from "../lib/tauri";

const invoke = vi.fn();
const eventListeners = new Map<
  string,
  (event: { payload: unknown }) => void
>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invoke(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(
    (event: string, callback: (event: { payload: unknown }) => void) => {
      eventListeners.set(event, callback);
      return Promise.resolve(() => {});
    },
  ),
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
  eventListeners.clear();
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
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

  it("renders a newly opened desktop page at full device resolution", async () => {
    vi.spyOn(window, "devicePixelRatio", "get").mockReturnValue(2);
    invoke.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "open_document") return Promise.resolve(snapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "get_links") return Promise.resolve([]);
      if (cmd === "render_page") {
        const { scale } = args as { scale: number };
        return Promise.resolve({
          ...render1,
          cache_url: `cache://localhost/doc-1/page-1-scale-${scale}.png`,
          scale,
          width: Math.round(595 * scale),
          height: Math.round(842 * scale),
        });
      }
      return Promise.reject(new Error(`unhandled ${cmd}`));
    });

    const { result } = renderHook(() => useTabs());
    await act(async () => {
      await result.current.open("/tmp/x.pdf");
    });

    await waitFor(() => expect(result.current.state.tabs[0].render?.scale).toBe(2));
    const scales = invoke.mock.calls
      .filter((call) => call[0] === "render_page")
      .map((call) => (call[1] as { scale: number }).scale);
    expect(scales).toEqual([2]);
  });

  it("stores geometry for each lazily rendered page", async () => {
    const landscape = {
      page: 2,
      width_pt: 842,
      height_pt: 595,
      rotation: 0,
    };
    invoke.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "open_document") return Promise.resolve(snapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "get_links") return Promise.resolve([]);
      if (cmd === "get_page_geometry") return Promise.resolve(landscape);
      if (cmd === "render_page") {
        const page = (args as { page: number }).page;
        return Promise.resolve({
          ...render1,
          page,
          width: page === 2 ? 1684 : 1190,
          height: page === 2 ? 1190 : 1684,
          scale: 2,
        });
      }
      return Promise.reject(new Error(`unhandled ${cmd}`));
    });

    const { result } = renderHook(() => useTabs());
    await act(async () => {
      await result.current.open("/tmp/x.pdf");
    });
    act(() => result.current.setVisibleRange("doc-1", 2, 2));

    await waitFor(() => {
      expect(result.current.state.tabs[0].geometriesByPage[2]).toEqual(landscape);
    });
  });

  it("keeps an in-flight high-resolution upgrade across document id migration", async () => {
    vi.spyOn(window, "devicePixelRatio", "get").mockReturnValue(2);
    const transientSnapshot = {
      ...snapshot,
      document_id: "transient:doc-1",
    };
    let resolvePreview!: (render: RenderResult) => void;
    const previewPromise = new Promise<RenderResult>((resolve) => {
      resolvePreview = resolve;
    });
    let renderCount = 0;
    invoke.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "open_document") return Promise.resolve(transientSnapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "get_links") return Promise.resolve([]);
      if (cmd === "render_page") {
        renderCount += 1;
        if (renderCount === 1) return previewPromise;
        const { scale } = args as { scale: number };
        return Promise.resolve({
          ...render1,
          cache_url: `cache://localhost/stable/page-1-scale-${scale}.png`,
          scale,
          width: Math.round(595 * scale),
          height: Math.round(842 * scale),
        });
      }
      return Promise.reject(new Error(`unhandled ${cmd}`));
    });

    const { result } = renderHook(() => useTabs());
    let openPromise!: Promise<DocumentSessionSnapshot | null>;
    act(() => {
      openPromise = result.current.open("/tmp/x.pdf");
    });
    await waitFor(() => {
      expect(result.current.state.tabs[0]?.id).toBe("transient:doc-1");
    });

    act(() => {
      eventListeners.get("document:identity_changed")?.({
        payload: {
          old_document_id: "transient:doc-1",
          new_document_id: "sha256:stable-doc-1",
        },
      });
    });
    await waitFor(() => {
      expect(result.current.state.tabs[0]?.id).toBe("sha256:stable-doc-1");
    });

    await act(async () => {
      resolvePreview({
        ...render1,
        cache_url: "cache://localhost/stable/page-1-scale-2.png",
        scale: 2,
        width: 1190,
        height: 1684,
      });
      await openPromise;
    });

    await waitFor(() => {
      expect(result.current.state.tabs[0]?.render?.scale).toBe(2);
    });
    expect(result.current.state.tabs[0]?.renders[1]?.scale).toBe(2);
  });

  it("finishes opening when identity changes before the first render returns", async () => {
    vi.spyOn(window, "devicePixelRatio", "get").mockReturnValue(2);
    const transientSnapshot = {
      ...snapshot,
      document_id: "transient:doc-1",
    };
    let identityEmitted = false;
    invoke.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "open_document") return Promise.resolve(transientSnapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "get_links") return Promise.resolve([]);
      if (cmd === "render_page") {
        if (!identityEmitted) {
          identityEmitted = true;
          eventListeners.get("document:identity_changed")?.({
            payload: {
              old_document_id: "transient:doc-1",
              new_document_id: "sha256:stable-doc-1",
            },
          });
        }
        const { scale } = args as { scale: number };
        return Promise.resolve({
          ...render1,
          cache_url: `cache://localhost/stable/page-1-scale-${scale}.png`,
          scale,
          width: Math.round(595 * scale),
          height: Math.round(842 * scale),
        });
      }
      return Promise.reject(new Error(`unhandled ${cmd}`));
    });

    const { result } = renderHook(() => useTabs());
    await waitFor(() => {
      expect(eventListeners.has("document:identity_changed")).toBe(true);
    });
    await act(async () => {
      await result.current.open("/tmp/x.pdf");
    });

    await waitFor(() => {
      expect(result.current.state.tabs[0]?.loading).toBe(false);
    });
    expect(result.current.state.tabs[0]?.id).toBe("sha256:stable-doc-1");
    expect(result.current.state.tabs[0]?.snapshot.document_id).toBe(
      "sha256:stable-doc-1",
    );
    expect(result.current.state.tabs[0]?.render?.scale).toBe(2);
  });

  it("renders the current page at full DPR when a stale id requests fit-width", async () => {
    vi.spyOn(window, "devicePixelRatio", "get").mockReturnValue(2);
    const transientSnapshot = {
      ...snapshot,
      document_id: "transient:doc-1",
    };
    let identityEmitted = false;
    invoke.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "open_document") return Promise.resolve(transientSnapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "get_links") return Promise.resolve([]);
      if (cmd === "settings_set") return Promise.resolve(snapshot);
      if (cmd === "render_page") {
        if (!identityEmitted) {
          identityEmitted = true;
          eventListeners.get("document:identity_changed")?.({
            payload: {
              old_document_id: "transient:doc-1",
              new_document_id: "sha256:stable-doc-1",
            },
          });
        }
        const { page, scale } = args as { page: number; scale: number };
        return Promise.resolve({
          ...render1,
          cache_url: `cache://localhost/stable/page-${page}-scale-${scale}.png`,
          page,
          scale,
          width: Math.round(595 * scale),
          height: Math.round(842 * scale),
        });
      }
      return Promise.reject(new Error(`unhandled ${cmd}`));
    });

    const { result } = renderHook(() => useTabs());
    await waitFor(() => {
      expect(eventListeners.has("document:identity_changed")).toBe(true);
    });
    await act(async () => {
      await result.current.open("/tmp/x.pdf");
    });
    invoke.mockClear();

    act(() => {
      result.current.setZoom("transient:doc-1", 1.5);
    });

    await waitFor(() => {
      expect(result.current.state.tabs[0]?.zoom).toBe(1.5);
      expect(result.current.state.tabs[0]?.renders[1]?.scale).toBe(3);
    });
    const renderScales = invoke.mock.calls
      .filter((call) => call[0] === "render_page")
      .map((call) => (call[1] as { scale: number }).scale);
    expect(renderScales).toContain(3);
  });

  it("re-arms the high-resolution upgrade after slow lazy previews finish", async () => {
    vi.useFakeTimers();
    vi.spyOn(window, "devicePixelRatio", "get").mockReturnValue(2);
    vi.spyOn(window.navigator, "userAgent", "get").mockReturnValue(
      "Mozilla/5.0 (Linux; Android 15)",
    );
    const previewResolvers = new Map<number, () => void>();
    let delayLazyPreviews = false;
    invoke.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "open_document") return Promise.resolve(snapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "get_links") return Promise.resolve([]);
      if (cmd === "render_page") {
        const { page, scale } = args as { page: number; scale: number };
        const rendered = {
          ...render1,
          cache_url: `cache://localhost/doc-1/page-${page}-scale-${scale}.png`,
          page,
          scale,
          width: Math.round(595 * scale),
          height: Math.round(842 * scale),
        };
        if (delayLazyPreviews && page > 1 && scale === 1) {
          return new Promise<RenderResult>((resolve) => {
            previewResolvers.set(page, () => resolve(rendered));
          });
        }
        return Promise.resolve(rendered);
      }
      return Promise.reject(new Error(`unhandled ${cmd}`));
    });

    const { result } = renderHook(() => useTabs());
    await act(async () => {
      await result.current.open("/tmp/x.pdf");
    });
    delayLazyPreviews = true;
    invoke.mockClear();

    act(() => {
      result.current.setVisibleRange("doc-1", 1, 3);
    });
    await act(async () => {
      vi.advanceTimersByTime(400);
    });
    expect(
      invoke.mock.calls.some(
        (call) =>
          call[0] === "render_page" &&
          (call[1] as { page: number; scale: number }).page === 2 &&
          (call[1] as { page: number; scale: number }).scale === 2,
      ),
    ).toBe(false);

    await act(async () => {
      previewResolvers.get(2)?.();
      previewResolvers.get(3)?.();
      await Promise.resolve();
    });
    await act(async () => {
      vi.advanceTimersByTime(400);
      await Promise.resolve();
    });

    expect(
      invoke.mock.calls.some(
        (call) =>
          call[0] === "render_page" &&
          (call[1] as { page: number; scale: number }).page === 2 &&
          (call[1] as { page: number; scale: number }).scale === 2,
      ),
    ).toBe(true);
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
    invoke.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "open_document") return Promise.resolve(snapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "render_page") {
        const background = (args as { background: string }).background;
        return Promise.resolve({
          ...render1,
          cache_url: `cache://localhost/doc-1/bg-${background}.png`,
        });
      }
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
    await waitFor(() => {
      expect(result.current.state.tabs[0].renders[1]?.cache_url).toContain(
        "bg-#FF0000.png",
      );
    });
    expect(result.current.state.tabs[0].zoom).toBe(1);
    const renderCalls = invoke.mock.calls.filter((c) => c[0] === "render_page");
    // Lazy rendering: only the visible range is re-rendered (page 1 by default).
    // Each render carries the new background colour.
    expect(renderCalls.length).toBeGreaterThanOrEqual(1);
    for (const call of renderCalls) {
      expect((call[1] as { background: string }).background).toBe("#FF0000");
    }
  });

  it("re-renders visible pages immediately when setForeground is called", async () => {
    invoke.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "open_document") return Promise.resolve(snapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "render_page") {
        const foreground =
          (args as { foreground?: string }).foreground ?? "default";
        return Promise.resolve({
          ...render1,
          cache_url: `cache://localhost/doc-1/fg-${foreground}.png`,
        });
      }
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

    act(() => {
      result.current.setForeground(id, "#00FF00");
    });

    await waitFor(() => {
      expect(result.current.state.tabs[0].renders[1]?.cache_url).toContain(
        "fg-#00FF00.png",
      );
    });
    expect(result.current.state.tabs[0].foreground).toBe("#00FF00");
    expect(result.current.state.tabs[0].zoom).toBe(1);
    expect(invoke).toHaveBeenCalledWith(
      "render_page",
      expect.objectContaining({ foreground: "#00FF00" }),
    );
  });

  it("clears all page renders when setZoom is called so every page uses the new zoom", async () => {
    vi.spyOn(window, "devicePixelRatio", "get").mockReturnValue(2);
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

    // Desktop visible pages render directly at full DPR; no stretched preview
    // is allowed into state.
    await waitFor(() =>
      expect(
        invoke.mock.calls.some(
          (c) =>
            c[0] === "render_page" &&
            (c[1] as { scale: number }).scale === 4,
        ),
      ).toBe(true),
    );
    const renderCalls = invoke.mock.calls.filter((c) => c[0] === "render_page");
    const expectedScale = 2 * previewDprMultiplier(2);
    expect(expectedScale).toBe(4);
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

  it("copies the active PDF selection with the primary copy shortcut", async () => {
    invoke.mockImplementation((cmd: string) => {
      if (cmd === "open_document") return Promise.resolve(snapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "render_page") return Promise.resolve(render1);
      if (cmd === "get_links") return Promise.resolve([]);
      if (cmd === "hit_test_selection") {
        return Promise.resolve({
          rects: [[10, 20, 30, 40]],
          text: "precise words",
        });
      }
      if (cmd === "copy_text") return Promise.resolve();
      return Promise.reject(new Error(`unhandled ${cmd}`));
    });

    const { result } = renderHook(() => useTabs());
    await act(async () => {
      await result.current.open("/tmp/x.pdf");
    });
    const id = result.current.state.tabs[0].id;
    await act(async () => {
      await result.current.selectText(
        id,
        1,
        {
          page: 1,
          x: 10,
          y: 20,
          zoom: 1,
          viewport_width: 595,
          viewport_height: 842,
        },
        {
          page: 1,
          x: 30,
          y: 40,
          zoom: 1,
          viewport_width: 595,
          viewport_height: 842,
        },
      );
    });
    invoke.mockClear();

    const event = new KeyboardEvent("keydown", {
      key: "c",
      metaKey: true,
      bubbles: true,
      cancelable: true,
    });
    act(() => {
      window.dispatchEvent(event);
    });

    expect(event.defaultPrevented).toBe(true);
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("copy_text", {
        documentId: id,
        text: "precise words",
      });
    });
    await waitFor(() => {
      expect(result.current.state.tabs[0].copyFeedback).toBe("Copied!");
    });
  });

  it("copies the active PDF selection from the native macOS menu event", async () => {
    invoke.mockImplementation((cmd: string) => {
      if (cmd === "open_document") return Promise.resolve(snapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "render_page") return Promise.resolve(render1);
      if (cmd === "get_links") return Promise.resolve([]);
      if (cmd === "hit_test_selection") {
        return Promise.resolve({ rects: [[10, 20, 30, 40]], text: "menu word" });
      }
      if (cmd === "copy_text") return Promise.resolve();
      return Promise.reject(new Error(`unhandled ${cmd}`));
    });

    const { result } = renderHook(() => useTabs());
    await act(async () => {
      await result.current.open("/tmp/x.pdf");
    });
    const id = result.current.state.tabs[0].id;
    await act(async () => {
      await result.current.selectText(
        id,
        1,
        {
          page: 1,
          x: 10,
          y: 20,
          zoom: 1,
          viewport_width: 595,
          viewport_height: 842,
        },
        {
          page: 1,
          x: 30,
          y: 40,
          zoom: 1,
          viewport_width: 595,
          viewport_height: 842,
        },
      );
    });
    invoke.mockClear();

    act(() => {
      eventListeners.get("copy-shortcut")?.({ payload: null });
    });

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("copy_text", {
        documentId: id,
        text: "menu word",
      });
    });
  });

  it("leaves the primary copy shortcut native inside editable controls", async () => {
    invoke.mockImplementation((cmd: string) => {
      if (cmd === "open_document") return Promise.resolve(snapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "render_page") return Promise.resolve(render1);
      if (cmd === "get_links") return Promise.resolve([]);
      if (cmd === "hit_test_selection") {
        return Promise.resolve({ rects: [[10, 20, 30, 40]], text: "PDF text" });
      }
      if (cmd === "copy_text") return Promise.resolve();
      return Promise.reject(new Error(`unhandled ${cmd}`));
    });

    const { result } = renderHook(() => useTabs());
    await act(async () => {
      await result.current.open("/tmp/x.pdf");
    });
    const id = result.current.state.tabs[0].id;
    await act(async () => {
      await result.current.selectText(
        id,
        1,
        {
          page: 1,
          x: 10,
          y: 20,
          zoom: 1,
          viewport_width: 595,
          viewport_height: 842,
        },
        {
          page: 1,
          x: 30,
          y: 40,
          zoom: 1,
          viewport_width: 595,
          viewport_height: 842,
        },
      );
    });
    invoke.mockClear();

    const input = document.createElement("input");
    document.body.append(input);
    const event = new KeyboardEvent("keydown", {
      key: "c",
      metaKey: true,
      bubbles: true,
      cancelable: true,
    });
    act(() => {
      input.dispatchEvent(event);
    });
    input.remove();

    expect(event.defaultPrevented).toBe(false);
    expect(invoke).not.toHaveBeenCalledWith("copy_text", expect.anything());
  });
});
