import { renderHook } from "@testing-library/react";
import { act } from "react";
import { describe, expect, it, vi } from "vitest";

const setFullscreen = vi.fn();
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ setFullscreen }),
}));

import { useFullscreen } from "./useFullscreen";

describe("useFullscreen", () => {
  it("toggles fullscreen state and calls tauri", async () => {
    setFullscreen.mockResolvedValue(undefined);
    const { result } = renderHook(() => useFullscreen());

    expect(result.current.fullscreen).toBe(false);
    await act(async () => {
      await result.current.toggle();
    });
    expect(result.current.fullscreen).toBe(true);
    expect(setFullscreen).toHaveBeenCalledWith(true);
  });
});
