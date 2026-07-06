import { render, screen, fireEvent } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { OutlineTree } from "./OutlineTree";
import type { OutlineNode } from "../lib/types";

describe("OutlineTree", () => {
  it("shows an empty state when there is no outline", () => {
    render(<OutlineTree nodes={[]} onNavigate={vi.fn()} />);
    expect(screen.getByText("No outline")).toBeTruthy();
  });

  it("renders titles and fires onNavigate with the target page", () => {
    const onNavigate = vi.fn();
    const nodes: OutlineNode[] = [
      {
        title: "Chapter 1",
        page: 1,
        children: [{ title: "1.1", page: 3, children: [] }],
      },
      { title: "Appendix", page: null, children: [] },
    ];
    render(<OutlineTree nodes={nodes} onNavigate={onNavigate} />);

    fireEvent.click(screen.getByText("1.1"));
    expect(onNavigate).toHaveBeenCalledWith(3);

    // Null page entries are disabled.
    const appendix = screen.getByText("Appendix");
    expect((appendix as HTMLButtonElement).disabled).toBe(true);
  });
});
