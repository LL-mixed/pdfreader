import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { openDocument, previewDprMultiplier, renderDevicePixelRatio } from "./tauri";

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: invokeMock }));

describe("opening Android documents", () => {
  beforeEach(() => invokeMock.mockReset());

  it("imports a content URI before opening the resulting readable file", async () => {
    const uri = "content://com.android.providers.media.documents/document/document%3A59896";
    const path = "/data/user/0/com.pdfreader/cache/pdfreader-imports/sample.pdf";
    const snapshot = { document_id: "sha256:sample", path };
    invokeMock.mockResolvedValueOnce(path).mockResolvedValueOnce(snapshot);

    expect(await openDocument(uri, 3)).toEqual(snapshot);
    expect(invokeMock.mock.calls).toEqual([
      ["resolve_pdf_uri", { uri }],
      ["open_document", { path, page: 3 }],
    ]);
  });

  it("opens regular file paths without importing them again", async () => {
    invokeMock.mockResolvedValueOnce({ document_id: "sha256:sample" });

    await openDocument("/books/sample.pdf");

    expect(invokeMock).toHaveBeenCalledExactlyOnceWith("open_document", {
      path: "/books/sample.pdf", page: null,
    });
  });

  it("propagates an import error without trying to open the URI as a file", async () => {
    invokeMock.mockRejectedValueOnce(new Error("Permission denied"));

    await expect(openDocument("content://provider/sample.pdf")).rejects.toThrow("Permission denied");
    expect(invokeMock).toHaveBeenCalledTimes(1);
  });
});

describe("desktop PDF render density", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("oversamples at 2x when a desktop display reports DPR 1", () => {
    vi.spyOn(window, "devicePixelRatio", "get").mockReturnValue(1);

    expect(renderDevicePixelRatio()).toBe(2);
    expect(previewDprMultiplier(2.5)).toBe(2);
  });

  it("preserves higher Retina density up to the renderer ceiling", () => {
    vi.spyOn(window, "devicePixelRatio", "get").mockReturnValue(4);

    expect(renderDevicePixelRatio()).toBe(3);
  });
});
