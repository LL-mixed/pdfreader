import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { SelectionVocabularyTooltip } from "./SelectionVocabularyTooltip";
import type { VocabularyEntry } from "../lib/types";

const entry: VocabularyEntry = {
  term: "Geometric scaling",
  normalized_term: "geometric scaling",
  translation: "几何缩放",
  source_language: "en",
  target_language: "zh-Hans",
  created_at: "2026-08-09T00:00:00Z",
  updated_at: "2026-08-09T00:00:00Z",
};

describe("SelectionVocabularyTooltip", () => {
  it("shows the selected text and stored Chinese translation", () => {
    render(
      <SelectionVocabularyTooltip
        term="Geometric scaling"
        entry={entry}
        status="idle"
        error={null}
      />,
    );

    expect(screen.getByText("Geometric scaling")).toBeInTheDocument();
    expect(screen.getByText("几何缩放")).toBeInTheDocument();
  });

  it("adds an unknown term without clearing the surrounding selection", () => {
    const onAdd = vi.fn();
    const onOuterPointerDown = vi.fn();
    const onOuterClick = vi.fn();
    render(
      <div onPointerDown={onOuterPointerDown} onClick={onOuterClick}>
        <SelectionVocabularyTooltip
          term="term"
          entry={null}
          status="idle"
          error={null}
          onAdd={onAdd}
        />
      </div>,
    );
    const button = screen.getByRole("button", { name: /Add to vocabulary/ });

    fireEvent.pointerDown(button);
    fireEvent.click(button);

    expect(onAdd).toHaveBeenCalledTimes(1);
    expect(onOuterPointerDown).not.toHaveBeenCalled();
    expect(onOuterClick).not.toHaveBeenCalled();
  });

  it("reports translation progress", () => {
    render(
      <SelectionVocabularyTooltip
        term="term"
        entry={null}
        status="adding"
        error={null}
      />,
    );
    expect(screen.getByRole("status")).toHaveTextContent(
      "Translating with macOS…",
    );
  });
});
