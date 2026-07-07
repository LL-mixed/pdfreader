import { act, render, screen, fireEvent } from "@testing-library/react";
import { describe, expect, it, vi, beforeEach, afterEach } from "vitest";
import { FullscreenControls } from "./FullscreenControls";

describe("FullscreenControls", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("hides after a period of inactivity", () => {
    render(
      <FullscreenControls
        onExit={vi.fn()}
        onZoomIn={vi.fn()}
        onZoomOut={vi.fn()}
        onBack={vi.fn()}
        canGoBack={false}
      />,
    );
    const controls = screen.getByRole("toolbar");
    expect(controls).toHaveAttribute("data-visible", "true");
    act(() => {
      vi.advanceTimersByTime(2000);
    });
    expect(controls).toHaveAttribute("data-visible", "false");
  });

  it("reappears on mouse move", () => {
    render(
      <FullscreenControls
        onExit={vi.fn()}
        onZoomIn={vi.fn()}
        onZoomOut={vi.fn()}
        onBack={vi.fn()}
        canGoBack={false}
      />,
    );
    act(() => {
      vi.advanceTimersByTime(2000);
    });
    const controls = screen.getByRole("toolbar");
    expect(controls).toHaveAttribute("data-visible", "false");
    act(() => {
      fireEvent.mouseMove(window);
    });
    expect(controls).toHaveAttribute("data-visible", "true");
  });

  it("reappears on keydown", () => {
    render(
      <FullscreenControls
        onExit={vi.fn()}
        onZoomIn={vi.fn()}
        onZoomOut={vi.fn()}
        onBack={vi.fn()}
        canGoBack={false}
      />,
    );
    act(() => {
      vi.advanceTimersByTime(2000);
    });
    const controls = screen.getByRole("toolbar");
    expect(controls).toHaveAttribute("data-visible", "false");
    act(() => {
      fireEvent.keyDown(window);
    });
    expect(controls).toHaveAttribute("data-visible", "true");
  });

  it("calls action handlers", () => {
    const onExit = vi.fn();
    const onZoomIn = vi.fn();
    const onZoomOut = vi.fn();
    const onBack = vi.fn();
    render(
      <FullscreenControls
        onExit={onExit}
        onZoomIn={onZoomIn}
        onZoomOut={onZoomOut}
        onBack={onBack}
        canGoBack={true}
      />,
    );
    fireEvent.click(screen.getByTitle("Zoom in"));
    fireEvent.click(screen.getByTitle("Zoom out"));
    fireEvent.click(screen.getByTitle("Go back"));
    fireEvent.click(screen.getByTitle("Exit fullscreen"));
    expect(onZoomIn).toHaveBeenCalledTimes(1);
    expect(onZoomOut).toHaveBeenCalledTimes(1);
    expect(onBack).toHaveBeenCalledTimes(1);
    expect(onExit).toHaveBeenCalledTimes(1);
  });
});
