import { useEffect } from "react";
import type { ComponentProps } from "react";
import { SettingsPanel } from "./SettingsPanel";

export interface SettingsDialogProps extends ComponentProps<typeof SettingsPanel> {
  onClose: () => void;
}

/**
 * Modal overlay that hosts the [`SettingsPanel`] as a standalone dialog rather
 * than cramming it into the sidebar. Closes on overlay click, the Close button,
 * or Escape — standard modal affordances. The panel itself is reused verbatim.
 */
export function SettingsDialog({ onClose, ...panelProps }: SettingsDialogProps) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <div
      className="modal-overlay"
      onClick={(e) => {
        // Close only when the backdrop itself (not the dialog) is clicked.
        if (e.target === e.currentTarget) onClose();
      }}
      role="presentation"
    >
      <div className="modal-dialog" role="dialog" aria-label="Settings">
        <div className="modal-header">
          <h2>Settings</h2>
          <button
            type="button"
            className="modal-close"
            aria-label="Close settings"
            onClick={onClose}
          >
            ✕
          </button>
        </div>
        <SettingsPanel {...panelProps} />
      </div>
    </div>
  );
}
