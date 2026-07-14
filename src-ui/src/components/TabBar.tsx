import type { ReactNode } from "react";
import type { TabState } from "../hooks/useTabs";

export interface TabBarProps {
  tabs: TabState[];
  activeId: string | null;
  onSwitch: (id: string) => void;
  onClose: (id: string) => void;
  /** Optional trailing content docked at the right of the tab bar (e.g. the
   *  Menu button on mobile, where it shares the tab row instead of wasting a
   *  whole row of its own). */
  dock?: ReactNode;
}

export function TabBar({ tabs, activeId, onSwitch, onClose, dock }: TabBarProps) {
  // With a dock (mobile) the bar always renders so the Menu is reachable even
  // before any document is open. Without one (desktop) it's hidden when empty.
  if (tabs.length === 0 && !dock) return null;
  return (
    <div className="tab-bar" role="tablist" aria-label="open documents">
      {tabs.map((tab) => (
        <button
          key={tab.id}
          type="button"
          role="tab"
          aria-selected={tab.id === activeId}
          className={`tab ${tab.id === activeId ? "active" : ""}`}
          onClick={() => onSwitch(tab.id)}
        >
          <span className="tab-title">{tab.snapshot.path.split("/").pop() ?? "PDF"}</span>
          <span
            className="tab-close"
            role="button"
            aria-label={`close ${tab.snapshot.path}`}
            onClick={(e) => {
              e.stopPropagation();
              onClose(tab.id);
            }}
          >
            ×
          </span>
        </button>
      ))}
      {dock && <div className="tab-bar-dock">{dock}</div>}
    </div>
  );
}
