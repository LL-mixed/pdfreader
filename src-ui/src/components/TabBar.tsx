import type { TabState } from "../hooks/useTabs";
import { documentName } from "../lib/path";

export interface TabBarProps {
  tabs: TabState[];
  activeId: string | null;
  onSwitch: (id: string) => void;
  onClose: (id: string) => void;
}

export function TabBar({ tabs, activeId, onSwitch, onClose }: TabBarProps) {
  if (tabs.length === 0) return null;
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
          <span className="tab-title">{documentName(tab.snapshot.path)}</span>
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
    </div>
  );
}
