import { render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi, beforeEach } from "vitest";
import App from "./App";

const invokeMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(),
}));

describe("App", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_recent") return Promise.resolve([]);
      if (cmd === "list_fonts") return Promise.resolve(["Helvetica", "Arial"]);
      return Promise.reject(new Error(`unhandled invoke ${cmd}`));
    });
  });

  it("renders the open prompt and toolbar", () => {
    render(<App />);
    expect(screen.getByText("Open a PDF to begin reading.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Open" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Open file" })).toBeInTheDocument();
  });

  it("shows the recent-documents panel when recent docs exist (design.md:183)", async () => {
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_recent")
        return Promise.resolve([
          { path: "/books/recent.pdf", opened_at: "2026-07-07T00:00:00Z" },
        ]);
      return Promise.reject(new Error(`unhandled invoke ${cmd}`));
    });

    render(<App />);
    await waitFor(() => {
      expect(screen.getByTestId("recent-docs")).toBeInTheDocument();
    });
    expect(screen.getByText("/books/recent.pdf")).toBeInTheDocument();
  });
});
