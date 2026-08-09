import type { CSSProperties, PointerEvent } from "react";
import type { VocabularyEntry } from "../lib/types";
import type { VocabularyStatus } from "../hooks/useVocabulary";

interface SelectionVocabularyTooltipProps {
  term: string;
  entry: VocabularyEntry | null;
  status: VocabularyStatus;
  error: string | null;
  onAdd?: () => void;
  style?: CSSProperties;
}

export function SelectionVocabularyTooltip({
  term,
  entry,
  status,
  error,
  onAdd,
  style,
}: SelectionVocabularyTooltipProps) {
  const stopPointer = (event: PointerEvent<HTMLDivElement>) => {
    event.stopPropagation();
  };

  return (
    <div
      className="vocabulary-tooltip"
      data-testid="vocabulary-tooltip"
      style={style}
      onPointerDown={stopPointer}
      onPointerUp={stopPointer}
      onClick={(event) => event.stopPropagation()}
    >
      <div className="vocabulary-term">{term}</div>
      {entry ? (
        <div className="vocabulary-translation" lang="zh-Hans">
          {entry.translation}
        </div>
      ) : status === "adding" ? (
        <div className="vocabulary-progress" role="status">
          Translating with macOS…
        </div>
      ) : status === "looking_up" ? (
        <div className="vocabulary-progress" role="status">
          Checking vocabulary…
        </div>
      ) : error ? (
        <div className="vocabulary-error" role="alert">
          <span>{error}</span>
          {onAdd && (
            <button type="button" onClick={onAdd}>
              Retry
            </button>
          )}
        </div>
      ) : (
        <button type="button" className="vocabulary-add" onClick={onAdd}>
          Add to vocabulary <kbd>⌘⌥V</kbd>
        </button>
      )}
    </div>
  );
}
