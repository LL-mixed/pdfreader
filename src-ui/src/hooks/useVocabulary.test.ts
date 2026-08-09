import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { VocabularyEntry } from "../lib/types";

const invoke = vi.fn();
const eventListeners = new Map<string, () => void>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invoke(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn((event: string, callback: () => void) => {
    eventListeners.set(event, callback);
    return Promise.resolve(() => eventListeners.delete(event));
  }),
}));

import { useVocabulary } from "./useVocabulary";

const entry: VocabularyEntry = {
  term: "Geometric scaling",
  normalized_term: "geometric scaling",
  translation: "几何缩放",
  source_language: "en",
  target_language: "zh-Hans",
  created_at: "2026-08-09T00:00:00Z",
  updated_at: "2026-08-09T00:00:00Z",
};

beforeEach(() => {
  invoke.mockReset();
  eventListeners.clear();
});

describe("useVocabulary", () => {
  it("looks up the active selection with the backend normalization path", async () => {
    invoke.mockResolvedValue(entry);
    const { result } = renderHook(() => useVocabulary("  Geometric scaling  "));

    await waitFor(() => expect(result.current.entry).toEqual(entry));
    expect(invoke).toHaveBeenCalledWith("vocabulary_lookup", {
      text: "Geometric scaling",
    });
  });

  it("adds the selection with Command-Option-V", async () => {
    invoke.mockImplementation((command: string) => {
      if (command === "vocabulary_lookup") return Promise.resolve(null);
      if (command === "vocabulary_add") return Promise.resolve(entry);
      return Promise.reject(new Error(`unhandled ${command}`));
    });
    const { result } = renderHook(() => useVocabulary("Geometric scaling"));
    await waitFor(() => expect(result.current.status).toBe("idle"));

    const event = new KeyboardEvent("keydown", {
      key: "v",
      metaKey: true,
      altKey: true,
      bubbles: true,
      cancelable: true,
    });
    act(() => window.dispatchEvent(event));

    expect(event.defaultPrevented).toBe(true);
    await waitFor(() => expect(result.current.entry).toEqual(entry));
    expect(invoke).toHaveBeenCalledWith("vocabulary_add", {
      text: "Geometric scaling",
    });
  });

  it("uses the same add action for the native macOS menu event", async () => {
    invoke.mockImplementation((command: string) => {
      if (command === "vocabulary_lookup") return Promise.resolve(null);
      if (command === "vocabulary_add") return Promise.resolve(entry);
      return Promise.reject(new Error(`unhandled ${command}`));
    });
    const { result } = renderHook(() => useVocabulary("Geometric scaling"));
    await waitFor(() =>
      expect(eventListeners.has("vocabulary-add-shortcut")).toBe(true),
    );

    act(() => eventListeners.get("vocabulary-add-shortcut")?.());

    await waitFor(() => expect(result.current.entry).toEqual(entry));
    expect(invoke).toHaveBeenCalledWith("vocabulary_add", {
      text: "Geometric scaling",
    });
  });

  it("deduplicates webview and native shortcut events and ignores a stale lookup", async () => {
    let resolveLookup: (value: null) => void;
    let resolveAdd: (value: VocabularyEntry) => void;
    const lookup = new Promise<null>((resolve) => {
      resolveLookup = resolve;
    });
    const add = new Promise<VocabularyEntry>((resolve) => {
      resolveAdd = resolve;
    });
    invoke.mockImplementation((command: string) => {
      if (command === "vocabulary_lookup") return lookup;
      if (command === "vocabulary_add") return add;
      return Promise.reject(new Error(`unhandled ${command}`));
    });
    const { result } = renderHook(() => useVocabulary("Geometric scaling"));
    await waitFor(() =>
      expect(eventListeners.has("vocabulary-add-shortcut")).toBe(true),
    );

    act(() => {
      window.dispatchEvent(
        new KeyboardEvent("keydown", {
          key: "v",
          metaKey: true,
          altKey: true,
          bubbles: true,
          cancelable: true,
        }),
      );
      eventListeners.get("vocabulary-add-shortcut")?.();
    });

    await waitFor(() => {
      expect(
        invoke.mock.calls.filter((call) => call[0] === "vocabulary_add"),
      ).toHaveLength(1);
    });
    await act(async () => {
      resolveAdd!(entry);
      await add;
      resolveLookup!(null);
      await lookup;
    });
    expect(result.current.entry).toEqual(entry);
  });

  it("does not steal the shortcut from editable controls", async () => {
    invoke.mockResolvedValue(null);
    renderHook(() => useVocabulary("Geometric scaling"));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("vocabulary_lookup", {
        text: "Geometric scaling",
      }),
    );
    invoke.mockClear();
    const input = document.createElement("input");
    document.body.appendChild(input);

    const event = new KeyboardEvent("keydown", {
      key: "v",
      metaKey: true,
      altKey: true,
      bubbles: true,
      cancelable: true,
    });
    input.dispatchEvent(event);

    expect(event.defaultPrevented).toBe(false);
    expect(invoke).not.toHaveBeenCalled();
    input.remove();
  });

  it("surfaces the backend recovery suggestion", async () => {
    invoke.mockImplementation((command: string) => {
      if (command === "vocabulary_lookup") return Promise.resolve(null);
      return Promise.reject({
        message: "Language pack missing.",
        suggestion: "Install English and Chinese in System Settings.",
      });
    });
    const { result } = renderHook(() => useVocabulary("term"));
    await waitFor(() => expect(result.current.status).toBe("idle"));

    await act(async () => result.current.addSelected());

    expect(result.current.error).toContain("Language pack missing.");
    expect(result.current.error).toContain("System Settings");
  });
});
