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

  it("calls onSelect when the page is clicked", () => {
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
    fireEvent.pointerDown(view, { pointerId: 1, clientX: 20, clientY: 30 });
    fireEvent.pointerUp(view, { pointerId: 1, clientX: 50, clientY: 60 });
    expect(onSelect).toHaveBeenCalled();
  });
});
