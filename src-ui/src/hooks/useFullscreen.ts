import { useCallback, useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isAndroid } from "../lib/tauri";

export function useFullscreen() {
  const [fullscreen, setFullscreen] = useState(false);

  const toggle = useCallback(async () => {
    const next = !fullscreen;
    setFullscreen(next);
    if (isAndroid()) {
      // There is no native OS window on Android, so the Tauri window plugin's
      // setFullscreen is a no-op (and historically rejected the call, rolling
      // the state back to false and making the feature appear broken). On
      // mobile "fullscreen" is a purely front-end concern — the app hides its
      // top bar / tab bar / sidebar and shows the floating controls — so just
      // keep the state and skip the window IPC.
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
