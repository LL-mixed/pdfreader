import { useCallback, useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isAndroid } from "../lib/tauri";

export function useFullscreen() {
  const [fullscreen, setFullscreen] = useState(false);

  const toggle = useCallback(async () => {
    const next = !fullscreen;
    setFullscreen(next);
    if (isAndroid()) {
      // Android's Activity owns immersive mode. Skip the desktop window IPC;
      // the mobile layout always retains its floating menu.
      return;
    }
    try {
      await getCurrentWindow().setFullscreen(next);
    } catch {
      // Fullscreen may not be available in all environments (tests).
      setFullscreen(fullscreen);
    }
  }, [fullscreen]);

  const exit = useCallback(async () => {
    if (!fullscreen) return;
    setFullscreen(false);
    if (isAndroid()) return;
    try {
      await getCurrentWindow().setFullscreen(false);
    } catch {
      setFullscreen(fullscreen);
    }
  }, [fullscreen]);

  useEffect(() => {
    const handleKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && fullscreen) {
        void exit();
      }
    };
    window.addEventListener("keydown", handleKey);
    return () => window.removeEventListener("keydown", handleKey);
  }, [fullscreen, exit]);

  return { fullscreen, toggle, exit };
}
