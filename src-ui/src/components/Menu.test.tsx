import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { Menu } from "./Menu";

function renderMenu(overrides: Partial<Parameters<typeof Menu>[0]> = {}) {
  const props = {
    path: "",
    onPathChange: vi.fn(),
    onOpenPath: vi.fn(),
    onOpenFile: vi.fn(),
    canOpen: false,
    hasDocument: false,
    showSidebar: true,
    onToggleSidebar: vi.fn(),
    onToggleFullscreen: vi.fn(),
    showSettings: false,
    onToggleSettings: vi.fn(),
    ...overrides,
  };
  return { ...render(<Menu {...props} />), props };
}

describe("Menu", () => {
  it("hides actions until the menu button is clicked (Bug 9)", () => {
    renderMenu();
    expect(screen.queryByRole("button", { name: "Settings" })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Menu" }));
    expect(screen.getByRole("button", { name: "Settings" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Fullscreen" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Sidebar" })).toBeInTheDocument();
  });

  it("disables document-only actions until a document is open", () => {
    renderMenu({ hasDocument: false });
    fireEvent.click(screen.getByRole("button", { name: "Menu" }));
    expect(screen.getByRole("button", { name: "Settings" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Open" })).toBeDisabled();
  });

  it("invokes the action and closes the panel on click", () => {
    const onToggleSettings = vi.fn();
    renderMenu({ hasDocument: true, onToggleSettings });
    fireEvent.click(screen.getByRole("button", { name: "Menu" }));
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    expect(onToggleSettings).toHaveBeenCalledTimes(1);
    // Panel auto-closes after an action.
    expect(screen.queryByRole("button", { name: "Settings" })).not.toBeInTheDocument();
  });

  it("opens a path via the Open button when a path is set", () => {
    const onOpenPath = vi.fn();
    renderMenu({ path: "/x.pdf", canOpen: true, onOpenPath });
    fireEvent.click(screen.getByRole("button", { name: "Menu" }));
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    expect(onOpenPath).toHaveBeenCalledTimes(1);
  });
});
