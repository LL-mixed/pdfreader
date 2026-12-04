import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { TabBar } from "./TabBar";
import type { TabState } from "../hooks/useTabs";

const tab = (id: string, path: string): TabState => ({
  id,
  snapshot: {
    document_id: id,
    path,
    page_count: 1,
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
  },
  outline: [],
  render: null,
  renders: {},
  geometriesByPage: {},
  linksByPage: {},
  selection: null,
  selectionPage: null,
  currentPage: 1,
  scrollTarget: null,
  readingPosition: { current: null },
  links: [],
  zoom: 1,
  theme: "light",
  background: "#FFFFFF",
  fontFamily: null,
  pdfFontFamily: null,
  foreground: null,
  visibleRange: { first: 1, last: 1 },
  uiFontScale: 1,
  loading: false,
  error: null,
  copyFeedback: null,
});

describe("TabBar", () => {
  it("renders tabs and switches active tab", () => {
    const onSwitch = vi.fn();
    const onClose = vi.fn();
    render(
      <TabBar
        tabs={[tab("a", "/tmp/a.pdf"), tab("b", "/tmp/b.pdf")]}
        activeId="a"
        onSwitch={onSwitch}
        onClose={onClose}
      />,
    );

    expect(screen.getByText("a.pdf")).toBeInTheDocument();
    expect(screen.getByText("b.pdf")).toBeInTheDocument();

    fireEvent.click(screen.getByText("b.pdf"));
    expect(onSwitch).toHaveBeenCalledWith("b");
  });

  it("closes a tab when the close button is clicked", () => {
    const onSwitch = vi.fn();
    const onClose = vi.fn();
    render(
      <TabBar
        tabs={[tab("a", "/tmp/a.pdf"), tab("b", "/tmp/b.pdf")]}
        activeId="a"
        onSwitch={onSwitch}
        onClose={onClose}
      />,
    );

    const close = screen.getByLabelText("close /tmp/a.pdf");
    fireEvent.click(close);
    expect(onClose).toHaveBeenCalledWith("a");
    expect(onSwitch).not.toHaveBeenCalled();
  });

  it("displays the filename for Windows paths and preserves POSIX filename characters", () => {
    render(
      <TabBar
        tabs={[
          tab("windows", String.raw`C:\Users\Reader\阅读 sample.pdf`),
          tab("posix", String.raw`/tmp/draft\v2.pdf`),
        ]}
        activeId="windows"
        onSwitch={vi.fn()}
        onClose={vi.fn()}
      />,
    );

    expect(screen.getByText("阅读 sample.pdf", { exact: true })).toBeInTheDocument();
    expect(screen.getByText(String.raw`draft\v2.pdf`, { exact: true })).toBeInTheDocument();
  });
});
