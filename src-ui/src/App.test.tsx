import { act, render, screen, waitFor, fireEvent } from "@testing-library/react";
import { describe, expect, it, vi, beforeEach } from "vitest";
import App from "./App";

const invokeMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(),
}));

// Capture the Tauri drag-drop handler so tests can simulate a file drop
// (Bug 10). `vi.hoisted` keeps the holder available inside the hoisted mock
// factory.
const { dropState } = vi.hoisted(() => ({
  dropState: {
    handler: null as
      | ((event: { payload: { type: string; paths?: unknown } }) => void)
      | null,
    registerCount: 0,
  },
}));

vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    onDragDropEvent: (
      cb: (event: { payload: { type: string; paths?: unknown } }) => void,
    ) => {
      dropState.handler = cb;
      dropState.registerCount += 1;
      return Promise.resolve(() => {
        dropState.handler = null;
      });
    },
  }),
}));

const { windowState } = vi.hoisted(() => ({
  // startDragging() returns a Promise (it is an async IPC invoke), so the
  // handler can chain .catch(); the mock must too.
  windowState: { startDragging: vi.fn(() => Promise.resolve()) },
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ startDragging: windowState.startDragging }),
}));

describe("App", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_recent") return Promise.resolve([]);
      if (cmd === "list_fonts") return Promise.resolve(["Helvetica", "Arial"]);
      return Promise.reject(new Error(`unhandled invoke ${cmd}`));
    });
    dropState.handler = null;
    dropState.registerCount = 0;
    windowState.startDragging.mockClear();
  });

  /** Open-file controls now live behind the application Menu (Bug 9). */
  const openMenu = () => {
    fireEvent.click(screen.getByRole("button", { name: "Menu" }));
  };

  it("renders the open prompt and a menu entry", () => {
    render(<App />);
    expect(screen.getByText("Open a PDF to begin reading.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Menu" })).toBeInTheDocument();
  });

  it("mounts the menu inside a draggable title bar (Bug 11)", () => {
    const { container } = render(<App />);
    const titleBar = container.querySelector(".top-bar");
    expect(titleBar).not.toBeNull();
    expect(titleBar?.hasAttribute("data-tauri-drag-region")).toBe(true);
    // The Menu button lives inside the title bar, not on its own row.
    expect(titleBar?.querySelector('button[aria-label="Menu"]')).not.toBeNull();
  });

  it("drags the window from the title bar via startDragging (Bug 5)", async () => {
    // dragDropEnabled:true (kept for drag-and-drop PDF opening) defeats the
    // native data-tauri-drag-region listener, so the header also calls
    // startDragging() explicitly on mousedown. That command needs the
    // core:window:allow-start-dragging permission (added to capabilities); the
    // previous "fix" relied on the native attribute alone and was defeated by
    // dragDropEnabled, which is why the bug came back.
    const { container } = render(<App />);
    const titleBar = container.querySelector(".top-bar") as HTMLElement;
    expect(titleBar.hasAttribute("data-tauri-drag-region")).toBe(true);
    // Mousedown on the bare title bar starts a window drag.
    fireEvent.mouseDown(titleBar, { button: 0 });
    await waitFor(() =>
      expect(windowState.startDragging).toHaveBeenCalledTimes(1),
    );
    // Right-click does not drag.
    windowState.startDragging.mockClear();
    fireEvent.mouseDown(titleBar, { button: 2 });
    await Promise.resolve();
    expect(windowState.startDragging).not.toHaveBeenCalled();
    // Mousedown on the Menu button does not drag (it toggles the menu).
    const menuButton = titleBar.querySelector(
      'button[aria-label="Menu"]',
    ) as HTMLElement;
    fireEvent.mouseDown(menuButton, { button: 0 });
    await Promise.resolve();
    expect(windowState.startDragging).not.toHaveBeenCalled();
  });

  it("toggles the outline sidebar open and closed (Bug 6)", async () => {
    const snapshot = {
      document_id: "sha256:sidebar",
      path: "/books/sb.pdf",
      page_count: 1,
      current_page: 1,
      geometry: { page: 1, width_pt: 595, height_pt: 842, rotation: 0 },
      can_go_back: false,
      zoom: 1.0,
      theme: "light",
      background: "#ffffff",
      font_family: null,
      pdf_font_family: null,
      ui_font_scale: 1.0,
    };
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_recent") return Promise.resolve([]);
      if (cmd === "list_fonts") return Promise.resolve(["Helvetica"]);
      if (cmd === "open_document") return Promise.resolve(snapshot);
      if (cmd === "get_outline")
        return Promise.resolve([{ title: "Intro", page: 1, children: [] }]);
      if (cmd === "render_page")
        return Promise.resolve({
          cache_url:
            "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+M8AAAMBAQDJ/pLvAAAAAElFTkSuQmCC",
          page: 1,
          scale: 1.0,
          width: 100,
          height: 100,
          content_revision: 1,
        });
      if (cmd === "get_links") return Promise.resolve([]);
      return Promise.reject(new Error(`unhandled invoke ${cmd}`));
    });

    const { container } = render(<App />);
    openMenu();
    const pathInput = screen.getByLabelText("pdf path");
    fireEvent.change(pathInput, { target: { value: "/books/sb.pdf" } });
    fireEvent.click(screen.getByRole("button", { name: "Open" }));

    await waitFor(() => {
      expect(screen.getAllByTestId("page-bitmap").length).toBeGreaterThan(0);
    });
    // Sidebar visible by default; outline entry present.
    expect(container.querySelector(".sidebar")).not.toBeNull();
    expect(screen.getByRole("button", { name: "Intro" })).toBeInTheDocument();

    // Toggle closes the sidebar (control lives in the menu, Bug 9).
    openMenu();
    fireEvent.click(screen.getByRole("button", { name: "Sidebar" }));
    await waitFor(() => {
      expect(container.querySelector(".sidebar")).toBeNull();
    });
    expect(screen.queryByRole("button", { name: "Intro" })).not.toBeInTheDocument();
  });

  it("resizes the sidebar by dragging the separator (Bug 3)", () => {
    const { container } = render(<App />);
    const sidebar = container.querySelector(".sidebar") as HTMLElement;
    const resizer = screen.getByRole("separator", { name: "resize sidebar" });
    expect(resizer).toBeInTheDocument();
    // The sidebar starts at the default width.
    expect(sidebar.style.width).toBe("280px");
    fireEvent.mouseDown(resizer);
    act(() => {
      window.dispatchEvent(new MouseEvent("mousemove", { clientX: 420 }));
    });
    expect(sidebar.style.width).toBe("420px");
    // Width is clamped to the maximum.
    act(() => {
      window.dispatchEvent(new MouseEvent("mousemove", { clientX: 9999 }));
    });
    expect(sidebar.style.width).toBe("600px");
    act(() => {
      window.dispatchEvent(new MouseEvent("mouseup"));
    });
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

  it("opens a PDF dropped onto the window (Bug 10)", async () => {
    const droppedSnapshot = {
      document_id: "sha256:dropped",
      path: "/books/dropped.pdf",
      page_count: 1,
      current_page: 1,
      geometry: { page: 1, width_pt: 595, height_pt: 842, rotation: 0 },
      can_go_back: false,
      zoom: 1.0,
      theme: "light",
      background: "#ffffff",
      font_family: null,
      pdf_font_family: null,
      ui_font_scale: 1.0,
    };
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_recent") return Promise.resolve([]);
      if (cmd === "list_fonts") return Promise.resolve(["Helvetica"]);
      if (cmd === "open_document") return Promise.resolve(droppedSnapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "render_page")
        return Promise.resolve({
          cache_url:
            "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+M8AAAMBAQDJ/pLvAAAAAElFTkSuQmCC",
          page: 1,
          scale: 1.0,
          width: 100,
          height: 100,
          content_revision: 1,
        });
      if (cmd === "get_links") return Promise.resolve([]);
      return Promise.reject(new Error(`unhandled invoke ${cmd}`));
    });

    render(<App />);
    await waitFor(() => expect(dropState.handler).not.toBeNull());

    // Non-drop events and non-PDF paths must be ignored.
    dropState.handler!({ payload: { type: "hover", paths: ["/x.pdf"] } });
    dropState.handler!({ payload: { type: "drop", paths: ["/notes.txt"] } });
    expect(
      invokeMock.mock.calls.filter((c) => c[0] === "open_document").length,
    ).toBe(0);

    // A dropped PDF opens the document.
    dropState.handler!({ payload: { type: "drop", paths: ["/books/dropped.pdf"] } });
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("open_document", {
        path: "/books/dropped.pdf",
        page: null,
      });
    });
  });

  it("registers the drop listener once and dedupes concurrent drops (Bug 4)", async () => {
    const droppedSnapshot = {
      document_id: "sha256:dup",
      path: "/books/dup.pdf",
      page_count: 1,
      current_page: 1,
      geometry: { page: 1, width_pt: 595, height_pt: 842, rotation: 0 },
      can_go_back: false,
      zoom: 1.0,
      theme: "light",
      background: "#ffffff",
      font_family: null,
      pdf_font_family: null,
      ui_font_scale: 1.0,
    };
    // Delay open_document so a second drop can arrive while the first is still
    // in flight, exercising the concurrent-open dedupe guard.
    let resolveOpen: (v: unknown) => void = () => {};
    const openPromise = new Promise((res) => {
      resolveOpen = res;
    });
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_recent") return Promise.resolve([]);
      if (cmd === "list_fonts") return Promise.resolve(["Helvetica"]);
      if (cmd === "open_document") return openPromise;
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "render_page")
        return Promise.resolve({
          cache_url: "data:image/png;base64,iVBORw0KGgo=",
          page: 1,
          scale: 1.0,
          width: 100,
          height: 100,
          content_revision: 1,
        });
      if (cmd === "get_links") return Promise.resolve([]);
      return Promise.reject(new Error(`unhandled invoke ${cmd}`));
    });

    render(<App />);
    await waitFor(() => expect(dropState.handler).not.toBeNull());
    const mountedRegistrations = dropState.registerCount;
    expect(mountedRegistrations).toBe(1);

    // Two synchronous drops of the SAME path before the first resolves: the
    // in-flight guard collapses them into a single open_document call.
    dropState.handler!({ payload: { type: "drop", paths: ["/books/dup.pdf"] } });
    dropState.handler!({ payload: { type: "drop", paths: ["/books/dup.pdf"] } });

    // Let the open finish, then flush UI updates.
    resolveOpen(droppedSnapshot);
    await waitFor(() => {
      expect(
        invokeMock.mock.calls.filter((c) => c[0] === "open_document").length,
      ).toBe(1);
    });

    // The listener must NOT have been re-registered despite the tab state
    // changing (the original root cause of the recursive cascade).
    expect(dropState.registerCount).toBe(1);
  });

  it("fits the page width to the reader on open (Bug 8)", async () => {
    const fitSnapshot = {
      document_id: "sha256:fit",
      path: "/books/fit.pdf",
      page_count: 2,
      current_page: 1,
      geometry: { page: 1, width_pt: 595, height_pt: 842, rotation: 0 },
      can_go_back: false,
      zoom: 1.0,
      theme: "light",
      background: "#ffffff",
      font_family: null,
      pdf_font_family: null,
      ui_font_scale: 1.0,
    };
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_recent") return Promise.resolve([]);
      if (cmd === "list_fonts") return Promise.resolve(["Helvetica"]);
      if (cmd === "open_document") return Promise.resolve(fitSnapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "render_page")
        return Promise.resolve({
          cache_url:
            "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+M8AAAMBAQDJ/pLvAAAAAElFTkSuQmCC",
          page: 1,
          scale: 1.0,
          width: 100,
          height: 100,
          content_revision: 1,
        });
      if (cmd === "get_links") return Promise.resolve([]);
      return Promise.reject(new Error(`unhandled invoke ${cmd}`));
    });

    // Pretend the reader has a real 1000px content width (jsdom reports 0).
    const proto = HTMLElement.prototype as unknown as {
      clientWidth: number;
    };
    const desc = Object.getOwnPropertyDescriptor(
      HTMLElement.prototype,
      "clientWidth",
    );
    Object.defineProperty(HTMLElement.prototype, "clientWidth", {
      configurable: true,
      get() {
        return 1000;
      },
    });

    try {
      render(<App />);
      openMenu();
      const pathInput = screen.getByLabelText("pdf path");
      fireEvent.change(pathInput, { target: { value: "/books/fit.pdf" } });
      fireEvent.click(screen.getByRole("button", { name: "Open" }));

      // Fit-width zoom = (1000 - 48) / 595 ≈ 1.6.
      const expected = (1000 - 48) / 595;
      await waitFor(() => {
        const scales = invokeMock.mock.calls
          .filter((c) => c[0] === "render_page")
          .map((c) => (c[1] as { scale?: number }).scale ?? 0);
        expect(
          scales.some((s) => Math.abs(s - expected) < 0.05),
        ).toBe(true);
      });
    } finally {
      if (desc) {
        Object.defineProperty(HTMLElement.prototype, "clientWidth", desc);
      } else {
        delete (proto as Record<string, unknown>).clientWidth;
      }
    }
  });

  it("drops stale-scale renders so fit-width applies to every page (Bug 12)", async () => {
    const raceSnapshot = {
      document_id: "sha256:race",
      path: "/books/race.pdf",
      page_count: 3,
      current_page: 1,
      geometry: { page: 1, width_pt: 595, height_pt: 842, rotation: 0 },
      can_go_back: false,
      zoom: 1.0,
      theme: "light",
      background: "#ffffff",
      font_family: null,
      pdf_font_family: null,
      ui_font_scale: 1.0,
    };

    // The page-2 background render fired at the initial zoom (1.0) is the
    // stale one. Hold it in a deferred and resolve it LAST; without the
    // stale-scale guard it would clobber the fit-scale render for page 2.
    let resolveStale: (v: unknown) => void = () => {};
    const stalePromise = new Promise<unknown>((r) => {
      resolveStale = r;
    });
    const png =
      "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+M8AAAMBAQDJ/pLvAAAAAElFTkSuQmCC";

    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      const a = (args ?? {}) as { page?: number; scale?: number };
      if (cmd === "list_recent") return Promise.resolve([]);
      if (cmd === "list_fonts") return Promise.resolve(["Helvetica"]);
      if (cmd === "open_document") return Promise.resolve(raceSnapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "get_links") return Promise.resolve([]);
      if (cmd === "render_page") {
        const page = a.page ?? 0;
        const scale = a.scale ?? 0;
        if (page === 2 && Math.abs(scale - 1.0) < 1e-9) return stalePromise;
        return Promise.resolve({
          cache_url: png,
          page,
          scale,
          width: Math.round(595 * scale),
          height: Math.round(842 * scale),
          content_revision: 1,
        });
      }
      return Promise.reject(new Error(`unhandled invoke ${cmd}`));
    });

    // Pretend the reader has a real 1000px content width so fit-width fires.
    const desc = Object.getOwnPropertyDescriptor(
      HTMLElement.prototype,
      "clientWidth",
    );
    Object.defineProperty(HTMLElement.prototype, "clientWidth", {
      configurable: true,
      get() {
        return 1000;
      },
    });

    try {
      const { container } = render(<App />);
      openMenu();
      fireEvent.change(screen.getByLabelText("pdf path"), {
        target: { value: "/books/race.pdf" },
      });
      fireEvent.click(screen.getByRole("button", { name: "Open" }));

      const fit = (1000 - 48) / 595;

      // Pages 2 and 3 must both commit at the fit scale.
      await waitFor(() => {
        expect(container.querySelector('[data-page-number="2"] .page-bitmap')).toHaveAttribute(
          "width",
          String(Math.round(595 * fit)),
        );
        expect(container.querySelector('[data-page-number="3"] .page-bitmap')).toHaveAttribute(
          "width",
          String(Math.round(595 * fit)),
        );
      });

      // Now let the stale 1.0-scale render for page 2 land. Flush microtasks so
      // its setState commits before the assertion (waitFor would otherwise
      // return on the first — still-correct — poll and miss the clobber).
      resolveStale({
        cache_url: png,
        page: 2,
        scale: 1.0,
        width: 595,
        height: 842,
        content_revision: 1,
      });
      await new Promise((r) => setTimeout(r, 0));

      // Page 2 stays at fit width: the stale render was dropped, not committed.
      expect(container.querySelector('[data-page-number="2"] .page-bitmap')).toHaveAttribute(
        "width",
        String(Math.round(595 * fit)),
      );
    } finally {
      if (desc) {
        Object.defineProperty(HTMLElement.prototype, "clientWidth", desc);
      } else {
        delete (HTMLElement.prototype as unknown as Record<string, unknown>)
          .clientWidth;
      }
    }
  });

  it("applies ui_font_scale to the app font size (design.md:480)", async () => {
    const scaledSnapshot = {
      document_id: "sha256:scaled",
      path: "/books/scaled.pdf",
      page_count: 1,
      current_page: 1,
      geometry: { page: 1, width_pt: 595, height_pt: 842, rotation: 0 },
      can_go_back: false,
      zoom: 1.0,
      theme: "light",
      background: "#ffffff",
      font_family: null,
      pdf_font_family: null,
      ui_font_scale: 1.2,
    };
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_recent") return Promise.resolve([]);
      if (cmd === "list_fonts") return Promise.resolve(["Helvetica"]);
      if (cmd === "open_document") return Promise.resolve(scaledSnapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "render_page") {
        return Promise.resolve({
          cache_url:
            "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+M8AAAMBAQDJ/pLvAAAAAElFTkSuQmCC",
          page: 1,
          scale: 1.0,
          width: 100,
          height: 100,
          content_revision: 1,
        });
      }
      if (cmd === "get_links") return Promise.resolve([]);
      return Promise.reject(new Error(`unhandled invoke ${cmd}`));
    });

    const { container } = render(<App />);
    openMenu();
    const pathInput = screen.getByLabelText("pdf path");
    fireEvent.change(pathInput, { target: { value: "/books/scaled.pdf" } });
    fireEvent.click(
      screen.getByRole("button", { name: "Open" }),
    );

    await waitFor(() => {
      expect(screen.getByTestId("page-bitmap")).toBeInTheDocument();
    });
    const app = container.querySelector(".app");
    expect(app).toHaveStyle({ fontSize: "120%" });
  });

  it("navigates pages with keyboard (design.md:719)", async () => {
    const pagedSnapshot = {
      document_id: "sha256:paged",
      path: "/books/paged.pdf",
      page_count: 5,
      current_page: 1,
      geometry: { page: 1, width_pt: 595, height_pt: 842, rotation: 0 },
      can_go_back: false,
      zoom: 1.0,
      theme: "light",
      background: "#ffffff",
      font_family: null,
      pdf_font_family: null,
      ui_font_scale: 1.0,
    };
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_recent") return Promise.resolve([]);
      if (cmd === "list_fonts") return Promise.resolve(["Helvetica"]);
      if (cmd === "open_document") return Promise.resolve(pagedSnapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "render_page") {
        return Promise.resolve({
          cache_url:
            "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+M8AAAMBAQDJ/pLvAAAAAElFTkSuQmCC",
          page: 1,
          scale: 1.0,
          width: 100,
          height: 100,
          content_revision: 1,
        });
      }
      if (cmd === "get_links") return Promise.resolve([]);
      if (cmd === "navigate_to") {
        return Promise.resolve({ ...pagedSnapshot, current_page: 2 });
      }
      return Promise.reject(new Error(`unhandled invoke ${cmd}`));
    });

    render(<App />);
    openMenu();
    const pathInput = screen.getByLabelText("pdf path");
    fireEvent.change(pathInput, { target: { value: "/books/paged.pdf" } });
    fireEvent.click(screen.getByRole("button", { name: "Open" }));

    await waitFor(() => {
      expect(screen.getAllByTestId("page-bitmap").length).toBeGreaterThan(0);
    });
    // Continuous scroll: PageDown advances the current page locally without
    // entering the navigation back-stack (design.md:558).
    const callsBefore = invokeMock.mock.calls.filter(
      (c) => c[0] === "navigate_to",
    ).length;
    fireEvent.keyDown(window, { key: "PageDown" });
    await waitFor(() => {
      expect(screen.getByTestId("page-indicator")).toHaveTextContent("2 / 5");
    });
    const callsAfter = invokeMock.mock.calls.filter(
      (c) => c[0] === "navigate_to",
    ).length;
    expect(callsAfter).toBe(callsBefore);
  });

  it("cancels text selection with Escape (design.md:385)", async () => {
    const selectSnapshot = {
      document_id: "sha256:select",
      path: "/books/select.pdf",
      page_count: 1,
      current_page: 1,
      geometry: { page: 1, width_pt: 595, height_pt: 842, rotation: 0 },
      can_go_back: false,
      zoom: 1.0,
      theme: "light",
      background: "#ffffff",
      font_family: null,
      pdf_font_family: null,
      ui_font_scale: 1.0,
    };
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_recent") return Promise.resolve([]);
      if (cmd === "list_fonts") return Promise.resolve(["Helvetica"]);
      if (cmd === "open_document") return Promise.resolve(selectSnapshot);
      if (cmd === "get_outline") return Promise.resolve([]);
      if (cmd === "render_page") {
        return Promise.resolve({
          cache_url:
            "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+M8AAAMBAQDJ/pLvAAAAAElFTkSuQmCC",
          page: 1,
          scale: 1.0,
          width: 100,
          height: 100,
          content_revision: 1,
        });
      }
      if (cmd === "get_links") return Promise.resolve([]);
      if (cmd === "hit_test_selection") {
        return Promise.resolve({
          rects: [[10, 20, 110, 40]],
          text: "hello",
        });
      }
      return Promise.reject(new Error(`unhandled invoke ${cmd}`));
    });

    const { container } = render(<App />);
    openMenu();
    const pathInput = screen.getByLabelText("pdf path");
    fireEvent.change(pathInput, { target: { value: "/books/select.pdf" } });
    fireEvent.click(screen.getByRole("button", { name: "Open" }));

    await waitFor(() => {
      expect(screen.getByTestId("page-bitmap")).toBeInTheDocument();
    });

    const view = container.querySelector(".page-view");
    if (!view) throw new Error("page-view not found");
    vi.spyOn(view, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 100,
      height: 100,
      right: 100,
      bottom: 100,
      x: 0,
      y: 0,
      toJSON: () => "",
    });

    const downEvent = new MouseEvent("pointerdown", {
      clientX: 20,
      clientY: 30,
      bubbles: true,
      cancelable: true,
    });
    Object.defineProperty(downEvent, "pointerId", { value: 1 });
    fireEvent(view, downEvent);

    const upEvent = new MouseEvent("pointerup", {
      clientX: 80,
      clientY: 70,
      bubbles: true,
      cancelable: true,
    });
    Object.defineProperty(upEvent, "pointerId", { value: 1 });
    fireEvent(view, upEvent);

    await waitFor(() => {
      expect(screen.getByTestId("selection-rect")).toBeInTheDocument();
    });

    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => {
      expect(screen.queryByTestId("selection-rect")).not.toBeInTheDocument();
    });
  });
});
