import { afterEach, describe, expect, it, vi } from "vitest";
import { previewDprMultiplier, renderDevicePixelRatio } from "./tauri";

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
