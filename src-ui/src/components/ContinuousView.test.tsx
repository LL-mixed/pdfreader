import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ContinuousView } from "./ContinuousView";
import type { PageGeometry, RenderResult } from "../lib/types";

const render1: RenderResult = {
  cache_url: "data:image/png;base64,iVBORw0KGgo=",
  page: 1,
  scale: 1,
  width: 595,
  height: 842,
  content_revision: 1,
};

function renderDoc(overrides: Record<string, unknown> = {}) {
  const props = {
    hasDocument: true,
    docId: "d1",
    pageCount: 1,
    currentPage: 1,
    pageWidthPt: 595,
    pageHeightPt: 842,
    zoom: 1,
    renders: { 1: render1 },
    geometriesByPage: {},
    linksByPage: {},
    selection: null,
    selectionPage: null,
    scrollTarget: null,
    loading: false,
    error: null,
    theme: "light",
    background: "#ffffff",
    ...overrides,
  };
  return render(<ContinuousView {...props} />);
}

describe("ContinuousView zoom & pan gestures (Bug 2)", () => {
  it("ctrl+wheel zooms in and reports the next zoom", () => {
    const onWheelZoom = vi.fn();
    renderDoc({ onWheelZoom });
    const reader = document.querySelector(".reader") as HTMLElement;
    fireEvent.wheel(reader, { ctrlKey: true, deltaY: -100 });
    expect(onWheelZoom).toHaveBeenCalledTimes(1);
    const next = onWheelZoom.mock.calls[0][0] as number;
    expect(next).toBeGreaterThan(1);
    expect(next).toBeLessThanOrEqual(5);
  });

  it("cmd+wheel also zooms", () => {
    const onWheelZoom = vi.fn();
    renderDoc({ onWheelZoom });
    const reader = document.querySelector(".reader") as HTMLElement;
    fireEvent.wheel(reader, { metaKey: true, deltaY: 100 });
    expect(onWheelZoom).toHaveBeenCalledTimes(1);
    expect(onWheelZoom.mock.calls[0][0] as number).toBeLessThan(1);
  });

  it("plain wheel (no modifier) does not invoke the zoom callback", () => {
    const onWheelZoom = vi.fn();
    renderDoc({ onWheelZoom });
    const reader = document.querySelector(".reader") as HTMLElement;
    fireEvent.wheel(reader, { deltaY: -100 });
    expect(onWheelZoom).not.toHaveBeenCalled();
  });

  it("middle-mouse-down toggles the panning state and is released on mouseup", () => {
    renderDoc();
    const reader = document.querySelector(".reader") as HTMLElement;
    expect(reader.className).not.toContain("panning");
    fireEvent.mouseDown(reader, { button: 1 });
    expect(reader.className).toContain("panning");
    // Pan ends on a window mouseup.
    act(() => {
      window.dispatchEvent(new MouseEvent("mouseup"));
    });
    expect(reader.className).not.toContain("panning");
  });

  it("left-click does not start panning", () => {
    renderDoc();
    const reader = document.querySelector(".reader") as HTMLElement;
    fireEvent.mouseDown(reader, { button: 0 });
    expect(reader.className).not.toContain("panning");
  });

  it("moving the mouse while panning adjusts the scroll position", () => {
    renderDoc();
    const reader = document.querySelector(".reader") as HTMLElement;
    // jsdom ignores scrollLeft writes by default, so intercept the property
    // to observe the assignment the pan handler performs.
    let captured: number | undefined;
    Object.defineProperty(reader, "scrollLeft", {
      configurable: true,
      get: () => 0,
      set: (v: number) => {
        captured = v;
      },
    });
    fireEvent.mouseDown(reader, { button: 1, clientX: 100, clientY: 100 });
    act(() => {
      window.dispatchEvent(
        new MouseEvent("mousemove", { clientX: 140, clientY: 110 }),
      );
    });
    expect(captured).toBe(-40);
  });
});

describe("ContinuousView re-fit width on resize (Bug: resize 后 fit-width 不自动生效)", () => {
  // jsdom has no ResizeObserver; provide a controllable stub whose callback
  // can be fired manually.
  let roCallback:
    | ((entries: { contentRect: { width: number } }[]) => void)
    | null = null;
  beforeEach(() => {
    roCallback = null;
    vi.useFakeTimers();
    (globalThis as unknown as { ResizeObserver: unknown }).ResizeObserver = class {
      constructor(cb: (e: { contentRect: { width: number } }[]) => void) {
        roCallback = cb;
      }
      observe() {}
      unobserve() {}
      disconnect() {}
    };
  });
  afterEach(() => {
    vi.useRealTimers();
    delete (globalThis as unknown as { ResizeObserver?: unknown }).ResizeObserver;
  });

  it("re-fits the page width after the resize settles (debounced)", () => {
    const onFitWidth = vi.fn();
    renderDoc({ onFitWidth });
    onFitWidth.mockClear();
    expect(roCallback).not.toBeNull();
    act(() => {
      roCallback?.([{ contentRect: { width: 800 } }]);
    });
    // The fit is debounced (~250ms) so it has NOT fired yet.
    expect(onFitWidth).not.toHaveBeenCalled();
    act(() => {
      vi.advanceTimersByTime(250);
    });
    expect(onFitWidth).toHaveBeenCalledWith(800, 595);
  });

  it("debounces rapid resize bursts into a single fit (Bug: fit-width 顿挫)", () => {
    const onFitWidth = vi.fn();
    renderDoc({ onFitWidth });
    onFitWidth.mockClear();
    // A sidebar drag fires many resize callbacks; only the last width should
    // produce a fit, and only once, after the drag settles.
    for (const w of [700, 720, 740, 760, 780, 800]) {
      act(() => {
        roCallback?.([{ contentRect: { width: w } }]);
        vi.advanceTimersByTime(50);
      });
    }
    expect(onFitWidth).not.toHaveBeenCalled();
    act(() => {
      vi.advanceTimersByTime(250);
    });
    expect(onFitWidth).toHaveBeenCalledTimes(1);
    expect(onFitWidth).toHaveBeenCalledWith(800, 595);
  });

  it("does not re-fit after the user has manually zoomed", () => {
    const userZoomedRef = { current: false };
    const onFitWidth = vi.fn();
    const onWheelZoom = vi.fn();
    renderDoc({ onFitWidth, onWheelZoom, userZoomedRef });
    onFitWidth.mockClear();
    // Simulate a manual wheel-zoom, which sets the ref.
    const reader = document.querySelector(".reader") as HTMLElement;
    fireEvent.wheel(reader, { ctrlKey: true, deltaY: -100 });
    expect(userZoomedRef.current).toBe(true);
    act(() => {
      roCallback?.([{ contentRect: { width: 900 } }]);
      vi.advanceTimersByTime(250);
    });
    expect(onFitWidth).not.toHaveBeenCalled();
  });
});

describe("ContinuousView empty state", () => {
  it("renders a placeholder when no document is open", () => {
    render(
      <ContinuousView
        hasDocument={false}
        docId={null}
        pageCount={0}
        currentPage={0}
        pageWidthPt={0}
        pageHeightPt={0}
        zoom={1}
        renders={{}}
        geometriesByPage={{}}
        linksByPage={{}}
        selection={null}
        selectionPage={null}
        scrollTarget={null}
        loading={false}
        error={null}
        theme="light"
        background="#ffffff"
      />,
    );
    expect(screen.getByText(/open a pdf/i)).toBeTruthy();
  });
});

describe("ContinuousView zoom propagation", () => {
  it("passes zoom to PageView so bitmaps display at the correct CSS size", () => {
    const preview: RenderResult = {
      cache_url: "data:image/png;base64,iVBORw0KGgo=",
      page: 1,
      scale: 1,
      width: 595,
      height: 842,
      content_revision: 1,
    };
    renderDoc({ zoom: 2, renders: { 1: preview } });
    const img = document.querySelector('[data-testid="page-bitmap"]') as HTMLImageElement;
    expect(img).not.toBeNull();
    expect(img.getAttribute("width")).toBe("1190");
    expect(img.getAttribute("height")).toBe("1684");
  });

  it("uses each page's own geometry for mixed portrait and landscape pages", () => {
    const landscape: PageGeometry = {
      page: 2,
      width_pt: 842,
      height_pt: 595,
      rotation: 0,
    };
    const render2: RenderResult = {
      ...render1,
      page: 2,
      width: 1684,
      height: 1190,
    };

    renderDoc({
      pageCount: 2,
      renders: { 1: render1, 2: render2 },
      geometriesByPage: { 2: landscape },
    });

    const page2 = document.querySelector('[data-page-number="2"]') as HTMLElement;
    const bitmap = page2.querySelector('[data-testid="page-bitmap"]') as HTMLImageElement;
    expect(page2.style.width).toBe("842px");
    expect(page2.style.minHeight).toBe("595px");
    expect(bitmap.getAttribute("width")).toBe("842");
    expect(bitmap.getAttribute("height")).toBe("595");
  });
});
