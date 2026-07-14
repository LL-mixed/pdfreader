import { useCallback, useEffect, useRef, useState } from "react";

const HIDE_DELAY_MS = 2000;

export interface FullscreenControlsProps {
  onExit: () => void;
  onZoomIn: () => void;
  onZoomOut: () => void;
  onBack: () => void;
  canGoBack: boolean;
}

export function FullscreenControls({
  onExit,
  onZoomIn,
  onZoomOut,
  onBack,
  canGoBack,
}: FullscreenControlsProps) {
  const [visible, setVisible] = useState(true);
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const reveal = useCallback(() => {
    setVisible(true);
    if (timerRef.current) {
      clearTimeout(timerRef.current);
    }
    timerRef.current = setTimeout(() => setVisible(false), HIDE_DELAY_MS);
  }, []);

  useEffect(() => {
    window.addEventListener("mousemove", reveal);
    window.addEventListener("keydown", reveal);
    // Touch devices never fire mousemove, so the auto-hiding toolbar would
    // vanish after 2s with no way back. Reveal on touch/pointer down too.
    window.addEventListener("touchstart", reveal, { passive: true });
    window.addEventListener("pointerdown", reveal);
    reveal();
    return () => {
      window.removeEventListener("mousemove", reveal);
      window.removeEventListener("keydown", reveal);
      window.removeEventListener("touchstart", reveal);
      window.removeEventListener("pointerdown", reveal);
      if (timerRef.current) {
        clearTimeout(timerRef.current);
      }
    };
  }, [reveal]);

  return (
    <div
      className={`fullscreen-controls ${visible ? "" : "hidden"}`}
      data-visible={visible}
      role="toolbar"
      aria-label="fullscreen controls"
    >
      <button type="button" onClick={onBack} disabled={!canGoBack} title="Go back">
        ←
      </button>
      <button type="button" onClick={onZoomOut} title="Zoom out" aria-label="zoom out">
        −
      </button>
      <button type="button" onClick={onZoomIn} title="Zoom in" aria-label="zoom in">
        +
      </button>
      <button type="button" onClick={onExit} title="Exit fullscreen">
        Exit fullscreen
      </button>
    </div>
  );
}
