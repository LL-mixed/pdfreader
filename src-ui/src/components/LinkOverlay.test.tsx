import { render, screen, fireEvent } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { LinkOverlay } from "./LinkOverlay";
import type { LinkAnnotation } from "../lib/types";

// Page is A4 portrait at 100% zoom: 595x842pt -> 595x842px.
const W_PT = 595;
const H_PT = 842;
const W_PX = 595;
const H_PX = 842;

const gotoLink = (page: number): LinkAnnotation => ({
  page: 1,
  left: 90,
  bottom: 690,
  right: 400,
  top: 730,
  target: { GoTo: { page } },
});

const uriLink = (url: string): LinkAnnotation => ({
  page: 1,
  left: 90,
  bottom: 600,
  right: 400,
  top: 640,
  target: { Uri: url },
});

describe("LinkOverlay", () => {
  it("renders nothing when there are no links", () => {
    const { container } = render(
      <LinkOverlay
        links={[]}
        widthPt={W_PT}
        heightPt={H_PT}
        widthPx={W_PX}
        heightPx={H_PX}
        onNavigate={vi.fn()}
        onOpenExternal={vi.fn()}
      />,
    );
    expect(container.querySelectorAll(".link-zone").length).toBe(0);
  });

  it("renders a hot zone per link and positions it in CSS px", () => {
    const { container } = render(
      <LinkOverlay
        links={[gotoLink(2)]}
        widthPt={W_PT}
        heightPt={H_PT}
        widthPx={W_PX}
        heightPx={H_PX}
        onNavigate={vi.fn()}
        onOpenExternal={vi.fn()}
      />,
    );
    const zones = container.querySelectorAll(".link-zone");
    expect(zones.length).toBe(1);
    const zone = zones[0] as HTMLElement;
    // left = 90 * (595/595) = 90
    expect(zone.style.left).toBe("90px");
    // top = 842 - 730 = 112
    expect(zone.style.top).toBe("112px");
    // width = 400 - 90 = 310
    expect(zone.style.width).toBe("310px");
    // height = 730 - 690 = 40
    expect(zone.style.height).toBe("40px");
  });

  it("fires onNavigate with the target page for a GoTo link", () => {
    const onNavigate = vi.fn();
    const onOpenExternal = vi.fn();
    render(
      <LinkOverlay
        links={[gotoLink(7)]}
        widthPt={W_PT}
        heightPt={H_PT}
        widthPx={W_PX}
        heightPx={H_PX}
        onNavigate={onNavigate}
        onOpenExternal={onOpenExternal}
      />,
    );
    fireEvent.click(screen.getByLabelText(/go to page 7/i));
    expect(onNavigate).toHaveBeenCalledWith(7);
    expect(onOpenExternal).not.toHaveBeenCalled();
  });

  it("fires onOpenExternal with the URL for a Uri link", () => {
    const onNavigate = vi.fn();
    const onOpenExternal = vi.fn();
    render(
      <LinkOverlay
        links={[uriLink("https://example.com")]}
        widthPt={W_PT}
        heightPt={H_PT}
        widthPx={W_PX}
        heightPx={H_PX}
        onNavigate={onNavigate}
        onOpenExternal={onOpenExternal}
      />,
    );
    fireEvent.click(screen.getByLabelText(/open external link/i));
    expect(onOpenExternal).toHaveBeenCalledWith("https://example.com");
    expect(onNavigate).not.toHaveBeenCalled();
  });
});
