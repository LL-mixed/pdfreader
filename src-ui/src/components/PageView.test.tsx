import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { PageView } from "./PageView";
import type { RenderResult } from "../lib/types";

describe("PageView", () => {
  it("prompts to open a PDF when there is no render", () => {
    render(<PageView render={null} loading={false} error={null} />);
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
    const { container } = render(<PageView render={render0} loading={false} error={null} />);
    const img = container.querySelector("img");
    expect(img?.getAttribute("src")).toBe("file:///cache/page.png");
    expect(img?.getAttribute("alt")).toBe("page 1");
  });

  it("shows an error message", () => {
    render(<PageView render={null} loading={false} error="boom" />);
    expect(screen.getByText("boom")).toBeTruthy();
  });
});
