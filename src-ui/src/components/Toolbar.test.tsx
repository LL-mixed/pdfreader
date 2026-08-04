import { render, screen, fireEvent } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { Toolbar } from "./Toolbar";

const baseProps = {
  pageCount: 10,
  canGoBack: true,
  zoom: 1.25,
  onZoomIn: vi.fn(),
  onZoomOut: vi.fn(),
  onFitWidth: vi.fn(),
  onFitPage: vi.fn(),
  onBack: vi.fn(),
  onPrevPage: vi.fn(),
  onNextPage: vi.fn(),
};

describe("Toolbar", () => {
  it("renders the page indicator and zoom level", () => {
    render(<Toolbar {...baseProps} page={3} />);
    expect(screen.getByTestId("page-indicator").textContent).toBe("3 / 10");
    expect(screen.getByTestId("zoom-display").textContent).toBe("125%");
  });

  it("disables the back button when canGoBack is false", () => {
    render(<Toolbar {...baseProps} canGoBack={false} page={1} pageCount={2} />);
    const back = screen.getByText("←").closest("button") as HTMLButtonElement;
    expect(back.disabled).toBe(true);
  });

  it("fires zoom handlers", () => {
    const onZoomIn = vi.fn();
    const onZoomOut = vi.fn();
    render(
      <Toolbar
        {...baseProps}
        page={1}
        pageCount={2}
        onZoomIn={onZoomIn}
        onZoomOut={onZoomOut}
      />,
    );
    fireEvent.click(screen.getByLabelText("zoom in"));
    fireEvent.click(screen.getByLabelText("zoom out"));
    expect(onZoomIn).toHaveBeenCalledTimes(1);
    expect(onZoomOut).toHaveBeenCalledTimes(1);
  });

  it("fires prev/next page handlers", () => {
    const onPrevPage = vi.fn();
    const onNextPage = vi.fn();
    render(
      <Toolbar
        {...baseProps}
        page={3}
        pageCount={10}
        onPrevPage={onPrevPage}
        onNextPage={onNextPage}
      />,
    );
    fireEvent.click(screen.getByLabelText("previous page"));
    fireEvent.click(screen.getByLabelText("next page"));
    expect(onPrevPage).toHaveBeenCalledTimes(1);
    expect(onNextPage).toHaveBeenCalledTimes(1);
  });

  it("disables prev on the first page and next on the last page", () => {
    render(<Toolbar {...baseProps} page={1} pageCount={5} />);
    expect(screen.getByLabelText("previous page")).toBeDisabled();
    expect(screen.getByLabelText("next page")).not.toBeDisabled();
  });

  it("fires fit-width and fit-page handlers", () => {
    const onFitWidth = vi.fn();
    const onFitPage = vi.fn();
    render(
      <Toolbar
        {...baseProps}
        page={1}
        pageCount={2}
        onFitWidth={onFitWidth}
        onFitPage={onFitPage}
      />,
    );
    fireEvent.click(screen.getByLabelText("fit width"));
    fireEvent.click(screen.getByLabelText("fit page"));
    expect(onFitWidth).toHaveBeenCalledTimes(1);
    expect(onFitPage).toHaveBeenCalledTimes(1);
  });
});
