import { useCallback, useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";

export function useFullscreen() {
  const [fullscreen, setFullscreen] = useState(false);

  const toggle = useCallback(async () => {
    const next = !fullscreen;
    setFullscreen(next);
    try {
      await getCurrentWindow().setFullscreen(next);
    } catch {
      // Fullscreen may not be available in all environments (tests, mobile).
      setFullscreen(fullscreen);
    }
  }, [fullscreen]);

  const exit = useCallback(async () => {
    if (!fullscreen) return;
    setFullscreen(false);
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
