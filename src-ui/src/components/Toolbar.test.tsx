import { render, screen, fireEvent } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { Toolbar } from "./Toolbar";

describe("Toolbar", () => {
  it("renders the page indicator and zoom level", () => {
    render(
      <Toolbar
        page={3}
        pageCount={10}
        canGoBack={true}
        zoom={1.25}
        onZoomIn={vi.fn()}
        onZoomOut={vi.fn()}
        onBack={vi.fn()}
      />,
    );
    expect(screen.getByTestId("page-indicator").textContent).toBe("3 / 10");
    expect(screen.getByTestId("zoom-display").textContent).toBe("125%");
  });

  it("disables the back button when canGoBack is false", () => {
    render(
      <Toolbar
        page={1}
        pageCount={2}
        canGoBack={false}
        zoom={1}
        onZoomIn={vi.fn()}
        onZoomOut={vi.fn()}
        onBack={vi.fn()}
      />,
    );
    const back = screen.getByText("←").closest("button") as HTMLButtonElement;
    expect(back.disabled).toBe(true);
  });

  it("fires zoom handlers", () => {
    const onZoomIn = vi.fn();
    const onZoomOut = vi.fn();
    render(
      <Toolbar
        page={1}
        pageCount={2}
        canGoBack={false}
        zoom={1}
        onZoomIn={onZoomIn}
        onZoomOut={onZoomOut}
        onBack={vi.fn()}
      />,
    );
    fireEvent.click(screen.getByLabelText("zoom in"));
    fireEvent.click(screen.getByLabelText("zoom out"));
    expect(onZoomIn).toHaveBeenCalledTimes(1);
    expect(onZoomOut).toHaveBeenCalledTimes(1);
  });
});
