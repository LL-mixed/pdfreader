import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { PageView } from "./PageView";
import type { RenderResult, SelectionResult } from "../lib/types";

describe("PageView", () => {
  it("prompts to open a PDF when there is no render", () => {
    render(
      <PageView
        render={null}
        selection={null}
        links={[]}
        geometry={null}
        loading={false}
        error={null}
      />,
    );
    expect(screen.getByText("Open a PDF to begin reading.")).toBeTruthy();
  });

  it("renders the bitmap image from the cache url", () => {
    const render0: RenderResult = {
      cache_url: "file:///cache/page.png",
      page: 1,
      scale: 1,
      width: 595,
      height: 842,
      content_revision: 1,
    };
    const { container } = render(
      <PageView
        render={render0}
        selection={null}
        links={[]}
        geometry={null}
        loading={false}
        error={null}
      />,
    );
    const img = container.querySelector("img");
    expect(img?.getAttribute("src")).toBe("file:///cache/page.png");
    expect(img?.getAttribute("alt")).toBe("page 1");
  });

  it("applies the reading background to the page surface (Bug 7)", () => {
    const render0: RenderResult = {
      cache_url: "file:///cache/page.png",
      page: 1,
      scale: 1,
      width: 595,
      height: 842,
      content_revision: 1,
    };
    const { container } = render(
      <PageView
        render={render0}
        selection={null}
        links={[]}
        geometry={null}
        loading={false}
        error={null}
        background="#f4ecd8"
      />,
    );
    const view = container.querySelector(".page-view") as HTMLElement;
    expect(view).not.toBeNull();
    expect(view.style.backgroundColor).toBe("rgb(244, 236, 216)");
  });

  it("shows an error message", () => {
    render(
      <PageView
        render={null}
        selection={null}
        links={[]}
        geometry={null}
        loading={false}
        error="boom"
      />,
    );
    expect(screen.getByText("boom")).toBeTruthy();
  });

  it("renders selection highlight rectangles", () => {
    const render0: RenderResult = {
      cache_url: "file:///cache/page.png",
      page: 1,
      scale: 1,
      width: 595,
      height: 842,
      content_revision: 1,
    };
    const selection: SelectionResult = {
      rects: [[10, 20, 110, 40]],
      text: "hello",
    };
    render(
      <PageView
        render={render0}
        selection={selection}
        links={[]}
        geometry={null}
        loading={false}
        error={null}
      />,
    );
    expect(screen.getAllByTestId("selection-rect").length).toBe(1);
  });

  it("anchors the vocabulary tooltip next to the selected text", () => {
    const render0: RenderResult = {
      cache_url: "file:///cache/page.png",
      page: 1,
      scale: 1,
      width: 595,
      height: 842,
      content_revision: 1,
    };
    const selection: SelectionResult = {
      rects: [[10, 700, 110, 720]],
      text: "hello",
    };
    render(
      <PageView
        render={render0}
        selection={selection}
        links={[]}
        geometry={{ width_pt: 595, height_pt: 842 }}
        loading={false}
        error={null}
        vocabularyStatus="idle"
        vocabularyEntry={null}
        vocabularyError={null}
        onAddVocabulary={vi.fn()}
      />,
    );

    const tooltip = screen.getByTestId("vocabulary-tooltip");
    expect(tooltip).toHaveStyle({ left: "118px", top: "150px" });
    expect(screen.getByRole("button", { name: /Add to vocabulary/ })).toBeInTheDocument();
  });

  it("scales selection rects by the render/geometry zoom (Bug: 选字位置错)", () => {
    // Selection rects arrive in PDF points; the page displays at pt × zoom.
    // At zoom 2 (render.width = 2 × width_pt) the highlight must be 2× the
    // PDF coords, otherwise it is misplaced relative to the text/cursor.
    const render2: RenderResult = {
      cache_url: "file:///cache/page.png",
      page: 1,
      scale: 2,
      width: 1190, // 595 pt × 2
      height: 1684,
      content_revision: 1,
    };
    const selection: SelectionResult = {
      rects: [[10, 20, 110, 40]],
      text: "hello",
    };
    const { container } = render(
      <PageView
        render={render2}
        selection={selection}
        links={[]}
        geometry={{ width_pt: 595, height_pt: 842 }}
        zoom={2}
        loading={false}
        error={null}
      />,
    );
    const rect = container.querySelector('[data-testid="selection-rect"]') as HTMLElement;
    expect(rect).not.toBeNull();
    expect(rect.style.left).toBe("20px"); // 10 pt × 2
    expect(rect.style.bottom).toBe("40px"); // 20 pt × 2
    expect(rect.style.width).toBe("200px"); // (110-10) pt × 2
    expect(rect.style.height).toBe("40px"); // (40-20) pt × 2
  });

  it("calls onSelect when the page is dragged beyond the threshold", () => {
    const render0: RenderResult = {
      cache_url: "file:///cache/page.png",
      page: 1,
      scale: 1,
      width: 595,
      height: 842,
      content_revision: 1,
    };
    const onSelect = vi.fn();
    const { container } = render(
      <PageView
        render={render0}
        selection={null}
        links={[]}
        geometry={null}
        loading={false}
        error={null}
        onSelect={onSelect}
      />,
    );

    const view = container.querySelector(".page-view");
    if (!view) throw new Error("page-view not found");
    vi.spyOn(view, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 595,
      height: 842,
      right: 595,
      bottom: 842,
      x: 0,
      y: 0,
      toJSON: () => "",
    });
    const downEvent = new MouseEvent("pointerdown", {
      clientX: 20,
      clientY: 30,
      bubbles: true,
      cancelable: true,
    });
    Object.defineProperty(downEvent, "pointerId", { value: 1 });
    fireEvent(view, downEvent);

    const upEvent = new MouseEvent("pointerup", {
      clientX: 50,
      clientY: 60,
      bubbles: true,
      cancelable: true,
    });
    Object.defineProperty(upEvent, "pointerId", { value: 1 });
    fireEvent(view, upEvent);
    expect(onSelect).toHaveBeenCalledWith(
      { x: 20, y: 30 },
      { x: 50, y: 60 },
      { width: 595, height: 842 },
    );
  });

  it("does not call onSelect for a click below the drag threshold", () => {
    const render0: RenderResult = {
      cache_url: "file:///cache/page.png",
      page: 1,
      scale: 1,
      width: 595,
      height: 842,
      content_revision: 1,
    };
    const onSelect = vi.fn();
    const { container } = render(
      <PageView
        render={render0}
        selection={null}
        links={[]}
        geometry={null}
        loading={false}
        error={null}
        onSelect={onSelect}
      />,
    );

    const view = container.querySelector(".page-view");
    if (!view) throw new Error("page-view not found");
    vi.spyOn(view, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 595,
      height: 842,
      right: 595,
      bottom: 842,
      x: 0,
      y: 0,
      toJSON: () => "",
    });
    const downEvent = new MouseEvent("pointerdown", {
      clientX: 20,
      clientY: 30,
      bubbles: true,
      cancelable: true,
    });
    Object.defineProperty(downEvent, "pointerId", { value: 1 });
    fireEvent(view, downEvent);

    const upEvent = new MouseEvent("pointerup", {
      clientX: 21,
      clientY: 31,
      bubbles: true,
      cancelable: true,
    });
    Object.defineProperty(upEvent, "pointerId", { value: 1 });
    fireEvent(view, upEvent);
    expect(onSelect).not.toHaveBeenCalled();
  });

  it("shows a live selection rect during drag and removes it on pointerup", () => {
    const render0: RenderResult = {
      cache_url: "file:///cache/page.png",
      page: 1,
      scale: 1,
      width: 595,
      height: 842,
      content_revision: 1,
    };
    const onSelect = vi.fn();
    const { container } = render(
      <PageView
        render={render0}
        selection={null}
        links={[]}
        geometry={null}
        loading={false}
        error={null}
        onSelect={onSelect}
      />,
    );

    const view = container.querySelector(".page-view");
    if (!view) throw new Error("page-view not found");
    vi.spyOn(view, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 595,
      height: 842,
      right: 595,
      bottom: 842,
      x: 0,
      y: 0,
      toJSON: () => "",
    });

    // No live rect before dragging.
    expect(container.querySelectorAll(".live-selection-rect").length).toBe(0);

    const downEvent = new MouseEvent("pointerdown", {
      clientX: 20,
      clientY: 30,
      bubbles: true,
      cancelable: true,
    });
    Object.defineProperty(downEvent, "pointerId", { value: 1 });
    fireEvent(view, downEvent);

    const moveEvent = new MouseEvent("pointermove", {
      clientX: 80,
      clientY: 70,
      bubbles: true,
      cancelable: true,
    });
    Object.defineProperty(moveEvent, "pointerId", { value: 1 });
    fireEvent(view, moveEvent);

    const live = container.querySelector(".live-selection-rect") as HTMLElement;
    expect(live).not.toBeNull();
    expect(live.style.left).toBe("20px");
    expect(live.style.top).toBe("30px");
    expect(live.style.width).toBe("60px");
    expect(live.style.height).toBe("40px");

    // On pointerup the provisional rect clears and onSelect fires.
    const upEvent = new MouseEvent("pointerup", {
      clientX: 80,
      clientY: 70,
      bubbles: true,
      cancelable: true,
    });
    Object.defineProperty(upEvent, "pointerId", { value: 1 });
    fireEvent(view, upEvent);
    expect(container.querySelectorAll(".live-selection-rect").length).toBe(0);
    expect(onSelect).toHaveBeenCalled();
  });

  it("stops the post-drag synthetic click from reaching the reader (Bug: 拖动选字被清掉)", () => {
    const render0: RenderResult = {
      cache_url: "file:///cache/page.png",
      page: 1,
      scale: 1,
      width: 595,
      height: 842,
      content_revision: 1,
    };
    const onSelect = vi.fn();
    const { container } = render(
      <PageView
        render={render0}
        selection={null}
        links={[]}
        geometry={null}
        loading={false}
        error={null}
        onSelect={onSelect}
      />,
    );
    const view = container.querySelector(".page-view");
    if (!view) throw new Error("page-view not found");
    vi.spyOn(view, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 595,
      height: 842,
      right: 595,
      bottom: 842,
      x: 0,
      y: 0,
      toJSON: () => "",
    });

    // Perform a drag-select (beyond the threshold).
    const down = new MouseEvent("pointerdown", { clientX: 20, clientY: 30, bubbles: true });
    Object.defineProperty(down, "pointerId", { value: 1 });
    fireEvent(view, down);
    const up = new MouseEvent("pointerup", { clientX: 90, clientY: 80, bubbles: true });
    Object.defineProperty(up, "pointerId", { value: 1 });
    fireEvent(view, up);
    expect(onSelect).toHaveBeenCalledTimes(1);

    // The synthetic click that the browser fires after pointerup must be
    // stopped so it does not bubble to the reader's clear-selection handler.
    const click = new MouseEvent("click", { clientX: 90, clientY: 80, bubbles: true });
    Object.defineProperty(click, "stopPropagation", { value: vi.fn() });
    fireEvent(view, click);
    expect((click.stopPropagation as unknown as { mock: { calls: unknown[] } }).mock.calls)
      .toHaveLength(1);
  });

  it("selects the word at the cursor on double-click (Bug: 双击选词)", () => {
    const render0: RenderResult = {
      cache_url: "file:///cache/page.png",
      page: 1,
      scale: 1,
      width: 595,
      height: 842,
      content_revision: 1,
    };
    const onSelect = vi.fn();
    const { container } = render(
      <PageView
        render={render0}
        selection={null}
        links={[]}
        geometry={null}
        loading={false}
        error={null}
        onSelect={onSelect}
      />,
    );
    const view = container.querySelector(".page-view");
    if (!view) throw new Error("page-view not found");
    vi.spyOn(view, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 595,
      height: 842,
      right: 595,
      bottom: 842,
      x: 0,
      y: 0,
      toJSON: () => "",
    });

    fireEvent.dblClick(view, { clientX: 100, clientY: 200 });
    // Double-click sends a zero-area selection at the cursor so the backend
    // resolves it to the word covering that point.
    expect(onSelect).toHaveBeenCalledWith(
      { x: 100, y: 200 },
      { x: 100, y: 200 },
      { width: 595, height: 842 },
    );
  });

  it("displays a preview bitmap at the geometry-based CSS size, not raw pixels (Bug: zoom preview size wrong)", () => {
    // Preview render for zoom=2 caps scale at 1.0, so the bitmap is only
    // pageWidthPt pixels wide. The displayed size must still be pt × zoom.
    const preview: RenderResult = {
      cache_url: "file:///cache/page.png",
      page: 1,
      scale: 1,
      width: 595,
      height: 842,
      content_revision: 1,
    };
    const { container } = render(
      <PageView
        render={preview}
        selection={null}
        links={[]}
        geometry={{ width_pt: 595, height_pt: 842 }}
        zoom={2}
        loading={false}
        error={null}
      />,
    );
    const img = container.querySelector("img");
    expect(img?.getAttribute("width")).toBe("1190");
    expect(img?.getAttribute("height")).toBe("1684");
  });

  it("scales selection rects by zoom when geometry is provided", () => {
    const render2: RenderResult = {
      cache_url: "file:///cache/page.png",
      page: 1,
      scale: 2,
      width: 1190,
      height: 1684,
      content_revision: 1,
    };
    const selection: SelectionResult = {
      rects: [[10, 20, 110, 40]],
      text: "hello",
    };
    const { container } = render(
      <PageView
        render={render2}
        selection={selection}
        links={[]}
        geometry={{ width_pt: 595, height_pt: 842 }}
        zoom={2}
        loading={false}
        error={null}
      />,
    );
    const rect = container.querySelector('[data-testid="selection-rect"]') as HTMLElement;
    expect(rect).not.toBeNull();
    expect(rect.style.left).toBe("20px");
    expect(rect.style.bottom).toBe("40px");
    expect(rect.style.width).toBe("200px");
    expect(rect.style.height).toBe("40px");
  });
});
