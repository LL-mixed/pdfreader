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
  return (
    <div className="fullscreen-controls" role="toolbar" aria-label="fullscreen controls">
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
