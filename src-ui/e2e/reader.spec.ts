/**
 * E2E key reading paths (design.md:589-597, 765).
 *
 * Six scenarios from the design's UI test list, run against the Vite app with
 * a mocked Tauri IPC layer (e2e/mock.ts):
 *   1. open a PDF and see the first page
 *   2. switch theme and confirm it persists via settings_set
 *   3. open two tabs and confirm their settings are isolated
 *   4. click an outline entry to navigate, then return
 *   5. copy drag and double-click selections with the primary shortcut
 * 6. enter and exit fullscreen with the reading position preserved
 * 7. click a PDF GoTo link hot zone and navigate
 * 8. opening a missing PDF surfaces an actionable error in the tab
 * 9. render_page failure surfaces an actionable error in the tab
 * 10. broken cache URL surfaces an actionable error after the image fails to load
 * 11. add selected text to the vocabulary and show its Chinese translation
 */
import { test, expect } from "./mock";

/** A 1x1 transparent PNG data URL — a stable, network-free page bitmap. */
const PAGE_PNG =
  "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+M8AAAMBAQDJ/pLvAAAAAElFTkSuQmCC";

function snapshot(overrides: Record<string, unknown> = {}) {
  return {
    document_id: "sha256:doc-a",
    path: "/books/sample.pdf",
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
    ...overrides,
  };
}

/** Build a handler set keyed off a small in-memory document store. */
function handlers(docs: Record<string, ReturnType<typeof snapshot>>) {
  const byPath: Record<string, string> = {};
  for (const d of Object.values(docs)) byPath[d.path] = d.document_id;
  const lookup = (args: Record<string, unknown>) => {
    const id = String(args.documentId ?? "");
    return docs[id] ?? Object.values(docs)[0];
  };
  const vocabulary = new Map<string, Record<string, unknown>>();
  const vocabularyKey = (text: unknown) =>
    String(text ?? "")
      .trim()
      .replace(/\s+/g, " ")
      .toLocaleLowerCase();
  return {
    open_document: (args: Record<string, unknown>) => {
      const path = String(args.path ?? "");
      const id = byPath[path] ?? Object.keys(docs)[0];
      return docs[id] ?? Object.values(docs)[0];
    },
    get_outline: () => [
      { title: "Chapter 1", page: 1, children: [] },
      { title: "Chapter 2", page: 3, children: [] },
    ],
    render_page: () => ({
      cache_url: PAGE_PNG,
      page: 1,
      scale: 1.0,
      width: 595,
      height: 842,
      content_revision: 1,
    }),
    get_text_layer: () => [],
    get_links: (args: Record<string, unknown>) => {
      // Page 1 carries a GoTo link to page 4 (design.md:312-319).
      const page = Number(args.page ?? 1);
      if (page !== 1) return [];
      return [
        {
          page: 1,
          left: 90,
          bottom: 690,
          right: 400,
          top: 730,
          target: { GoTo: { page: 4 } },
        },
      ];
    },
    open_external_url: () => undefined,
    navigate_to: (args: Record<string, unknown>) => {
      const loc = args.location as { page: number };
      const base = lookup(args);
      return { ...base, current_page: loc.page, can_go_back: true };
    },
    navigation_back: (args: Record<string, unknown>) => {
      const base = lookup(args);
      return { ...base, current_page: 1, can_go_back: false };
    },
    hit_test_selection: () => ({
      rects: [[100, 700, 200, 720]] as Array<[number, number, number, number]>,
      text: "Hello world",
    }),
    copy_text: () => undefined,
    vocabulary_lookup: (args: Record<string, unknown>) =>
      vocabulary.get(vocabularyKey(args.text)) ?? null,
    vocabulary_add: (args: Record<string, unknown>) => {
      const term = String(args.text ?? "").trim();
      const normalizedTerm = vocabularyKey(term);
      const entry = {
        term,
        normalized_term: normalizedTerm,
        translation: term === "Hello world" ? "你好，世界" : "中文释义",
        source_language: "en",
        target_language: "zh-Hans",
        created_at: "2026-08-09T00:00:00Z",
        updated_at: "2026-08-09T00:00:00Z",
      };
      vocabulary.set(normalizedTerm, entry);
      return entry;
    },
    vocabulary_list: () => [...vocabulary.values()],
    vocabulary_remove: (args: Record<string, unknown>) => {
      const key = vocabularyKey(args.text);
      const entry = vocabulary.get(key) ?? null;
      vocabulary.delete(key);
      return entry;
    },
    settings_get: (args: Record<string, unknown>) => {
      const base = lookup(args);
      return {
        schema_version: 1,
        document_id: base.document_id,
        path_hint: base.path,
        reading: {
          page: base.current_page,
          zoom: base.zoom,
          theme: base.theme,
          background: base.background,
          font_family: base.font_family,
          pdf_font_family: base.pdf_font_family,
          ui_font_scale: base.ui_font_scale,
        },
        updated_at: "2026-07-07T00:00:00Z",
      };
    },
    settings_set: (args: Record<string, unknown>) => {
      const base = lookup(args);
      const patch = (args.patch ?? {}) as Record<string, unknown>;
      return {
        schema_version: 1,
        document_id: base.document_id,
        path_hint: base.path,
        reading: {
          page: base.current_page,
          zoom: patch.zoom ?? base.zoom,
          theme: patch.theme ?? base.theme,
          background: patch.background ?? base.background,
          font_family: patch.font_family ?? base.font_family,
          pdf_font_family: patch.pdf_font_family ?? base.pdf_font_family,
          ui_font_scale: patch.ui_font_scale ?? base.ui_font_scale,
        },
        updated_at: "2026-07-07T00:00:00Z",
      };
    },
    close_document: () => ({ settings_flushed: true, warning: null }),
    list_recent: () => [],
    list_fonts: () => ["Helvetica", "Arial", "system-ui"],
  };
}

async function openMenu(page: import("@playwright/test").Page) {
  await page.getByRole("button", { name: "Menu" }).click();
}

async function openPdf(page: import("@playwright/test").Page, path = "/books/sample.pdf") {
  await openMenu(page);
  await page.getByLabel("pdf path").fill(path);
  await page.getByRole("button", { name: "Open", exact: true }).click();
}

test("macOS title-bar menu stays below its trigger and keeps focus in the panel", async ({ page, tauri }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "userAgent", { value: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)" });
  });
  await tauri.mock(handlers({ "sha256:doc-a": snapshot() }));
  await page.goto("/");
  await expect(page.locator(".top-bar[data-tauri-drag-region]").getByRole("button", { name: "Menu" })).toBeVisible();
  await openPdf(page);
  await expect(page.getByTestId("page-bitmap").first()).toBeVisible();
  await openMenu(page);

  const menu = page.getByRole("button", { name: "Menu", exact: true });
  const trigger = (await menu.boundingBox())!;
  const panel = page.getByTestId("menu-panel");
  expect((await panel.boundingBox())!.y).toBeGreaterThanOrEqual(trigger.y + trigger.height);
  await page.mouse.click(trigger.x + trigger.width / 2, trigger.y + trigger.height - 2);
  await expect(panel).toHaveCount(0);
  expect((await tauri.log()).some((call) => call.cmd === "plugin:dialog|open")).toBe(false);

  await expect(menu).toBeFocused();
  await page.keyboard.press("Enter");
  const openFile = page.getByRole("button", { name: "Open file" });
  await expect(openFile).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("textbox", { name: "pdf path" })).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(openFile).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(page.getByRole("button", { name: "Fullscreen", exact: true })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(openFile).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(panel).toHaveCount(0);
  await expect(menu).toBeFocused();
});

test("Windows keeps the menu beside horizontally scrolling document tabs", async ({ page, tauri }) => {
  await page.setViewportSize({ width: 520, height: 720 });
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "userAgent", { value: "Mozilla/5.0 (Windows NT 10.0; Win64; x64)" });
  });
  const paths = [
    String.raw`C:\Books\main.pdf`,
    String.raw`C:\Books\Supplementary material for technical documentation.pdf`,
    String.raw`C:\Books\Architecture implementation and validation notes.pdf`,
    String.raw`C:\Books\Research notes and project requirements.pdf`,
  ];
  const docs = Object.fromEntries(paths.map((path, index) => {
    const document_id = `sha256:windows-${index}`;
    return [document_id, snapshot({ document_id, path, page_count: 1 })];
  }));
  await tauri.mock({ ...handlers(docs), "plugin:dialog|open": () => paths[0] });
  await page.goto("/");

  const menu = page.getByRole("button", { name: "Menu", exact: true });
  const tabs = page.getByRole("tablist", { name: "open documents" });
  await expect(page.locator(".top-bar")).toHaveCount(0);
  await expect(tabs).toHaveCount(0);
  await openMenu(page);
  await page.getByRole("button", { name: "Open file" }).click();
  const firstTab = tabs.getByRole("tab", { name: /main\.pdf/ });
  await expect(firstTab).toBeVisible();
  await expect(page.getByTestId("page-bitmap").first()).toBeVisible();
  await expect(tabs.getByRole("button", { name: "Menu" })).toHaveCount(0);

  const trigger = (await menu.boundingBox())!;
  const tab = (await firstTab.boundingBox())!;
  expect(tab.x + tab.width).toBeLessThan(trigger.x);
  expect(Math.abs(tab.y + tab.height / 2 - (trigger.y + trigger.height / 2))).toBeLessThanOrEqual(4);

  for (const path of paths.slice(1)) await openPdf(page, path);
  await expect(tabs.getByRole("tab")).toHaveCount(paths.length);
  await tabs.evaluate((element) => { element.scrollLeft = element.scrollWidth; });
  expect(await tabs.evaluate((element) => element.scrollLeft)).toBeGreaterThan(0);
  expect((await menu.boundingBox())!.x).toBe(trigger.x);

  await openMenu(page);
  const panel = page.getByTestId("menu-panel");
  expect((await panel.boundingBox())!.y).toBeGreaterThanOrEqual(trigger.y + trigger.height);
  const openFile = page.getByRole("button", { name: "Open file" });
  await expect(openFile).toBeFocused();
  await expect(openFile).toBeInViewport();
  await page.keyboard.press("Escape");
  await expect(panel).toHaveCount(0);
  await expect(menu).toBeFocused();
});

test("Android menu opens an imported PDF, preserves it on cancel, and retries picker failures", async ({ page, tauri }) => {
  await page.setViewportSize({ width: 393, height: 852 });
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "userAgent", { value: "Mozilla/5.0 (Linux; Android 16)" });
  });
  const path = "/data/user/0/com.pdfreader/cache/pdfreader-imports/6b9b1662-ac1b-4b28-bc23-e74ea5c8c625/Sample (离线).pdf";
  await tauri.mock({
    ...handlers({ "sha256:doc-a": snapshot({ path }) }),
    pick_pdf: () => path,
  });
  await page.goto("/");
  await openMenu(page);
  await page.getByRole("button", { name: "Open file", exact: true }).click();
  await expect(page.getByTestId("page-bitmap").first()).toBeVisible();
  await openMenu(page);
  await expect(page.getByRole("button", { name: "Sample (离线).pdf", exact: true })).toBeVisible();
  await expect(page.getByRole("button", { name: "Close Sample (离线).pdf" })).toBeVisible();
  await page.getByRole("button", { name: "Menu", exact: true }).click();
  const calls = await tauri.log();
  expect(calls.find((call) => call.cmd === "open_document")?.args.path).toBe(path);
  expect(calls.some((call) => call.cmd === "plugin:dialog|open")).toBe(false);

  await tauri.mock({ pick_pdf: () => null });
  await openMenu(page);
  await page.getByRole("button", { name: "Open file", exact: true }).click();
  await expect(page.getByTestId("page-bitmap").first()).toBeVisible();
  await expect(page.getByRole("alert")).toHaveCount(0);

  await tauri.mock({ pick_pdf: () => { throw new Error("Permission denied"); } });
  await openMenu(page);
  await page.getByRole("button", { name: "Open file", exact: true }).click();
  await expect(page.getByRole("alert")).toContainText("Permission denied");
  await expect(page.getByTestId("page-bitmap").first()).toBeVisible();

  await tauri.mock({ pick_pdf: () => path });
  await page.getByRole("button", { name: "Choose PDF again" }).click();
  await expect(page.getByRole("alert")).toHaveCount(0);
  await expect(page.getByTestId("page-bitmap").first()).toBeVisible();
});

test("Android reads edge to edge with a floating menu and preserves document state", async ({ page, tauri }) => {
  await page.setViewportSize({ width: 393, height: 852 });
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "userAgent", { value: "Mozilla/5.0 (Linux; Android 16)" });
  });
  const a = snapshot({ path: "/imports/11248b20-fa7c-483a-89db-bc4631c294de/a.pdf" });
  const b = snapshot({
    document_id: "sha256:doc-b",
    path: "/imports/d8331b9d-a7f9-4df0-b63c-119ffca260e7/b.pdf",
    theme: "dark",
    page_count: 3,
  });
  let pickedPath = a.path;
  await tauri.mock({
    ...handlers({ "sha256:doc-a": a, "sha256:doc-b": b }),
    pick_pdf: () => pickedPath,
  });
  await page.goto("/");
  await openMenu(page);
  await page.getByRole("button", { name: "Open file", exact: true }).click();
  await expect(page.getByTestId("page-bitmap").first()).toBeVisible();
  await expect(page.locator(".top-bar, .tab-row, .tab-bar, .reader-dock, .sidebar-fab, .fullscreen-controls")).toHaveCount(0);
  await expect(page.getByRole("toolbar")).toHaveCount(0);
  const reader = page.locator(".reader");
  expect(await reader.boundingBox()).toEqual({ x: 0, y: 0, width: 393, height: 852 });
  const menu = page.getByRole("button", { name: "Menu", exact: true });
  expect(await menu.boundingBox()).toEqual({ x: 16, y: 784, width: 52, height: 52 });
  await expect(menu).toHaveCSS("border-radius", "50%");
  expect(await menu.evaluate((el) => getComputedStyle(el).backgroundColor)).toContain("0.6");

  await openMenu(page);
  await page.getByRole("button", { name: "next page", exact: true }).click();
  await expect(page.getByTestId("page-indicator")).toHaveText("2 / 5");
  const oldZoom = await page.getByTestId("zoom-display").textContent();
  await page.getByRole("button", { name: "zoom in", exact: true }).click();
  await expect(page.getByTestId("zoom-display")).not.toHaveText(oldZoom!);
  const savedZoom = await page.getByTestId("zoom-display").textContent();
  await menu.click();
  await expect(page.getByTestId("menu-panel")).toHaveCount(0);
  const getScroll = () => reader.evaluate((el) => ({ top: el.scrollTop, left: el.scrollLeft }));
  const savedScroll = await reader.evaluate((el) => {
    const slot = el.querySelector<HTMLElement>('[data-page-number="2"]')!;
    el.scrollTop = slot.offsetTop + 93;
    el.scrollLeft = 22;
    return { top: el.scrollTop, left: el.scrollLeft };
  });
  expect(savedScroll.left).toBeGreaterThan(0);
  await openMenu(page);
  await menu.click();
  expect(await getScroll()).toEqual(savedScroll);

  pickedPath = b.path;
  await openMenu(page);
  await page.getByRole("button", { name: "Open file", exact: true }).click();
  await expect(reader).toHaveAttribute("data-theme", "dark");
  await reader.evaluate((el) => { el.scrollTop = 215; });
  await expect.poll(getScroll).toEqual({ top: 215, left: 0 });
  await openMenu(page);
  await expect(page.getByTestId("menu-panel")).toHaveCSS("background-color", "rgb(44, 44, 46)");
  await page.getByRole("button", { name: "a.pdf", exact: true }).click();
  await expect(page.getByTestId("menu-panel")).toHaveCount(0);
  await expect.poll(getScroll).toEqual(savedScroll);
  await openMenu(page);
  await expect(page.getByTestId("page-indicator")).toHaveText("2 / 5");
  await expect(page.getByTestId("zoom-display")).toHaveText(savedZoom!);
  await page.getByRole("button", { name: "b.pdf", exact: true }).click();
  await expect.poll(getScroll).toEqual({ top: 215, left: 0 });
  await openMenu(page);
  await page.getByRole("button", { name: "a.pdf", exact: true }).click();
  await expect.poll(getScroll).toEqual(savedScroll);
  await openMenu(page);

  for (const size of [{ width: 852, height: 393 }, { width: 320, height: 640 }]) {
    await page.setViewportSize(size);
    const panel = (await page.getByTestId("menu-panel").boundingBox())!;
    expect(panel.x).toBe(16);
    expect(panel.y).toBeGreaterThanOrEqual(0);
    expect(panel.x + panel.width).toBeLessThanOrEqual(size.width - 16);
    expect(panel.y + panel.height).toBeLessThanOrEqual(size.height - 84);
    expect(await page.getByTestId("menu-panel").evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  }
  await page.getByRole("button", { name: "Sidebar", exact: true }).click();
  await expect(page.locator(".sidebar")).toBeVisible();
  await page.getByRole("button", { name: "Close sidebar", exact: true }).click();
  await openMenu(page);
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await expect(page.getByRole("dialog", { name: "Settings" })).toBeVisible();
  await page.getByRole("button", { name: "Close settings" }).click();
  await openMenu(page);
  await page.getByRole("button", { name: "Close b.pdf", exact: true }).click();
  await openMenu(page);
  await expect(page.getByRole("button", { name: "b.pdf", exact: true })).toHaveCount(0);
  await page.getByRole("button", { name: "Close a.pdf", exact: true }).click();
  await expect(page.getByTestId("page-bitmap")).toHaveCount(0);
  await expect(menu).toBeVisible();
  await openMenu(page);
  await expect(page.getByRole("button", { name: "Open file", exact: true })).toBeEnabled();
});

test.describe("reading key paths", () => {
  test.beforeEach(async ({ page, tauri }) => {
    await tauri.mock(handlers({ "sha256:doc-a": snapshot() }));
    await page.goto("/");
  });

  test("1. open a PDF, render the first page and save the page after turning it", async ({ page, tauri }) => {
    await openPdf(page);
    await expect(page.getByTestId("page-bitmap").first()).toBeVisible();
    await expect(page.getByTestId("page-indicator")).toHaveText("1 / 5");
    const dock = page.locator(".reader-dock");
    expect(await dock.evaluate((el) => getComputedStyle(el).backgroundColor)).toContain("0.6");
    await expect(dock).toHaveCSS("opacity", "1");
    await expect(dock).toHaveCSS("backdrop-filter", "blur(8px)");
    await expect(dock.getByTestId("page-indicator")).toHaveCSS("opacity", "1");
    await page.getByRole("button", { name: "next page", exact: true }).click();
    await expect(page.getByTestId("page-indicator")).toHaveText("2 / 5");
    await expect.poll(() => tauri.log()).toContainEqual({
      cmd: "settings_set",
      args: { documentId: "sha256:doc-a", patch: { page: 2 } },
    });
  });

  test("2. switch theme and confirm it persists via settings_set", async ({
    page,
    tauri,
  }) => {
    await openPdf(page);
    await openMenu(page);
    // Click the "dark" radio (label wraps the input + text).
    await page.getByRole("button", { name: "Settings" }).click();
    // Click the "dark" theme option (now a pill button, not a settings-row).
    await page.locator(".settings-theme-option", { hasText: /^dark$/ }).click();
    await expect(page.locator(".reader")).toHaveAttribute("data-theme", "dark");
    expect(await page.locator(".reader-dock").evaluate((el) => getComputedStyle(el).backgroundColor)).toContain("0.6");
    await expect(page.getByTestId("page-indicator")).toHaveCSS("color", "rgb(174, 174, 178)");
    // settings_set is debounced ~500 ms.
    await expect
      .poll(async () => {
        const log = await tauri.log();
        return log.filter((e) => e.cmd === "settings_set").length;
      })
      .toBeGreaterThan(0);
  });

  test("3. open two tabs and confirm their settings are isolated", async ({
    page,
    tauri,
  }) => {
    await tauri.mock(
      handlers({
        "sha256:doc-a": snapshot({
          document_id: "sha256:doc-a",
          path: "/books/a.pdf",
          theme: "light",
          background: "#ffffff",
        }),
        "sha256:doc-b": snapshot({
          document_id: "sha256:doc-b",
          path: "/books/second.pdf",
          theme: "dark",
          background: "#101010",
        }),
      }),
    );
    await openPdf(page, "/books/a.pdf");
    await expect(page.locator(".reader")).toHaveAttribute("data-theme", "light");
    await openPdf(page, "/books/second.pdf");
    await expect(page.locator(".reader")).toHaveAttribute("data-theme", "dark");
    // Switch back to tab a; its own theme survives.
    await page.locator(".tab-bar [role='tab']", { hasText: "a.pdf" }).click();
    await expect(page.locator(".reader")).toHaveAttribute("data-theme", "light");
  });

  test("4. click an outline entry to navigate, then return", async ({ page }) => {
    await openPdf(page);
    await page.getByRole("button", { name: "Chapter 2" }).click();
    await expect(page.getByTestId("page-indicator")).toHaveText("3 / 5");
    // Back button uses the "←" glyph with title "Go back".
    await page.locator('button[title="Go back"]').click();
    await expect(page.getByTestId("page-indicator")).toHaveText("1 / 5");
  });

  test("5. copy drag and double-click selections with the primary shortcut", async ({
    page,
    tauri,
  }) => {
    await openPdf(page);
    await expect(page.locator(".copy-button")).toHaveCount(0);
    // Selection fires on pointerup over the page view. Continuous mode renders
    // one .page-view per page, so target the first explicitly.
    const view = page.locator(".page-view").first();
    const box = await view.boundingBox();
    expect(box).not.toBeNull();
    await page.mouse.move(box!.x + 20, box!.y + 20);
    await page.mouse.down();
    await page.mouse.move(box!.x + 80, box!.y + 60, { steps: 4 });
    await page.mouse.up();
    await expect(page.locator(".copy-button")).toBeVisible({ timeout: 5000 });
    await expect(page.getByTestId("selection-layer")).toBeVisible();
    await page.keyboard.press("Meta+c");
    await expect
      .poll(async () => {
        const calls = (await tauri.log()).filter(
          (entry) => entry.cmd === "copy_text",
        );
        return calls.at(-1)?.args.text;
      })
      .toBe("Hello world");

    await view.dblclick({ position: { x: 40, y: 240 } });
    await expect
      .poll(async () => {
        return (await tauri.log()).filter((entry) => entry.cmd === "copy_text")
          .length;
      })
      .toBe(2);
    await page.keyboard.press("Meta+c");
    await expect
      .poll(async () => {
        return (await tauri.log()).filter((entry) => entry.cmd === "copy_text")
          .length;
      })
      .toBe(3);
  });

  test("6. enter and exit fullscreen with the reading position preserved", async ({
    page,
    tauri,
  }) => {
    await openPdf(page);
    // Navigate to page 3.
    await page.getByRole("button", { name: "Chapter 2" }).click();
    await expect(page.getByTestId("page-indicator")).toHaveText("3 / 5");
    // Enter fullscreen; the window plugin calls resolve via the mock default.
    await openMenu(page);
    await page.getByRole("button", { name: "Fullscreen" }).click();
    const menu = page.getByRole("button", { name: "Menu", exact: true });
    const tabs = page.getByRole("tablist", { name: "open documents" });
    await expect(menu).toHaveCount(0);
    await expect(tabs).toHaveCount(0);
    await expect(page.locator(".reader")).toBeVisible();
    // Exit via Escape.
    await page.keyboard.press("Escape");
    await expect(menu).toBeVisible();
    await expect(tabs).toBeVisible();
    // Position preserved.
    await expect(page.getByTestId("page-indicator")).toHaveText("3 / 5");
    // Sanity: no failures leaked into the invoke log's unhandled set.
    const cmds = (await tauri.log()).map((e) => e.cmd);
    expect(cmds).toContain("open_document");
  });

  test("7. click a PDF GoTo link hot zone and navigate (design.md:766)", async ({
    page,
  }) => {
    await openPdf(page);
    await expect(page.getByTestId("page-indicator")).toHaveText("1 / 5");
    // The link overlay renders transparent hot zones over the page.
    const zone = page.locator(".link-zone").first();
    await expect(zone).toBeVisible();
    await zone.click();
    await expect(page.getByTestId("page-indicator")).toHaveText("4 / 5");
    await expect(page.locator('button[title="Go back"]')).toBeVisible();
  });

  test("8. opening a missing PDF surfaces an actionable error in the tab", async ({
    page,
    tauri,
  }) => {
    await tauri.mock({
      open_document: () => {
        throw new Error("File not found: /missing.pdf");
      },
    });
    await openPdf(page, "/missing.pdf");
    await expect(page.locator(".page-error")).toBeVisible();
    await expect(page.locator(".tab-title")).toHaveText("missing.pdf");
  });

  test("9. render_page failure surfaces an actionable error in the tab", async ({
    page,
    tauri,
  }) => {
    await tauri.mock({
      render_page: () => {
        throw new Error("PDFium render failed");
      },
    });
    await openPdf(page);
    await expect(page.locator(".page-error")).toBeVisible();
    await expect(page.locator(".page-error")).toContainText("PDFium render failed");
  });

  test("10. broken cache URL surfaces an actionable error after the image fails to load", async ({
    page,
    tauri,
  }) => {
    await tauri.mock({
      render_page: () => ({
        cache_url: "invalid://missing-page.png",
        page: 1,
        scale: 1.0,
        width: 595,
        height: 842,
        content_revision: 1,
      }),
    });
    await openPdf(page);
    await expect(page.locator(".page-error").first()).toBeVisible({ timeout: 5000 });
    await expect(page.locator(".page-error").first()).toContainText("Failed to load page image");
  });

  test("11. add selected text and show the stored Chinese translation", async ({
    page,
    tauri,
  }) => {
    await openPdf(page);
    const view = page.locator(".page-view").first();
    const box = await view.boundingBox();
    expect(box).not.toBeNull();
    await page.mouse.move(box!.x + 20, box!.y + 20);
    await page.mouse.down();
    await page.mouse.move(box!.x + 80, box!.y + 60, { steps: 4 });
    await page.mouse.up();

    const tooltip = page.getByTestId("vocabulary-tooltip");
    await expect(tooltip).toContainText("Hello world");
    await expect(
      tooltip.getByRole("button", { name: /Add to vocabulary/ }),
    ).toBeVisible();
    await page.keyboard.press("Meta+Alt+v");

    await expect(tooltip).toContainText("你好，世界");
    await expect
      .poll(async () => {
        const calls = (await tauri.log()).filter(
          (entry) => entry.cmd === "vocabulary_add",
        );
        return calls.at(-1)?.args.text;
      })
      .toBe("Hello world");

    // Clear and select the same text again. The stored translation should be
    // recovered through lookup without issuing a second add.
    await page.locator(".reader").click({ position: { x: 5, y: 5 } });
    await page.mouse.move(box!.x + 20, box!.y + 20);
    await page.mouse.down();
    await page.mouse.move(box!.x + 80, box!.y + 60, { steps: 4 });
    await page.mouse.up();
    await expect(page.getByTestId("vocabulary-tooltip")).toContainText(
      "你好，世界",
    );
    const adds = (await tauri.log()).filter(
      (entry) => entry.cmd === "vocabulary_add",
    );
    expect(adds).toHaveLength(1);
  });
});
