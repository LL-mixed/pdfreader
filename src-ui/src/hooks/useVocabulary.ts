import { useCallback, useEffect, useRef, useState } from "react";
import * as api from "../lib/tauri";
import type { VocabularyEntry } from "../lib/types";

export type VocabularyStatus = "idle" | "looking_up" | "adding";

interface VocabularyState {
  term: string;
  entry: VocabularyEntry | null;
  status: VocabularyStatus;
  error: string | null;
}

const EMPTY_STATE: VocabularyState = {
  term: "",
  entry: null,
  status: "idle",
  error: null,
};

function messageFor(error: unknown): string {
  if (typeof error === "object" && error !== null) {
    const value = error as { message?: unknown; suggestion?: unknown };
    const message =
      typeof value.message === "string" ? value.message : "Translation failed.";
    return typeof value.suggestion === "string"
      ? `${message} ${value.suggestion}`
      : message;
  }
  return error instanceof Error ? error.message : String(error);
}

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return (
    target.isContentEditable ||
    target.tagName === "INPUT" ||
    target.tagName === "TEXTAREA" ||
    target.tagName === "SELECT"
  );
}

/**
 * Keeps the vocabulary tooltip in sync with the active PDF selection and
 * routes both the webview and native menu shortcuts through one add action.
 */
export function useVocabulary(selectedText: string | null | undefined) {
  const term = selectedText?.trim() ?? "";
  const termRef = useRef(term);
  termRef.current = term;
  const [state, setState] = useState<VocabularyState>(EMPTY_STATE);
  const stateRef = useRef(state);
  stateRef.current = state;
  const lookupVersionRef = useRef(0);
  const addingTermRef = useRef<string | null>(null);

  useEffect(() => {
    const lookupVersion = ++lookupVersionRef.current;
    if (!term) {
      setState(EMPTY_STATE);
      return;
    }
    let cancelled = false;
    setState({ term, entry: null, status: "looking_up", error: null });
    void api
      .vocabularyLookup(term)
      .then((entry) => {
        if (!cancelled && lookupVersionRef.current === lookupVersion) {
          setState({ term, entry, status: "idle", error: null });
        }
      })
      .catch((error: unknown) => {
        if (!cancelled && lookupVersionRef.current === lookupVersion) {
          setState({ term, entry: null, status: "idle", error: messageFor(error) });
        }
      });
    return () => {
      cancelled = true;
    };
  }, [term]);

  const addSelected = useCallback(async () => {
    const selected = termRef.current;
    if (!selected) return;
    if (addingTermRef.current === selected) return;
    const current = stateRef.current;
    if (current.term === selected && current.entry) return;
    lookupVersionRef.current += 1;
    addingTermRef.current = selected;
    setState({ term: selected, entry: null, status: "adding", error: null });
    try {
      const entry = await api.vocabularyAdd(selected);
      if (termRef.current === selected) {
        setState({ term: selected, entry, status: "idle", error: null });
      }
    } catch (error: unknown) {
      if (termRef.current === selected) {
        setState({
          term: selected,
          entry: null,
          status: "idle",
          error: messageFor(error),
        });
      }
    } finally {
      if (addingTermRef.current === selected) addingTermRef.current = null;
    }
  }, []);

  const addRef = useRef(addSelected);
  addRef.current = addSelected;

  useEffect(() => {
    const handleKey = (event: KeyboardEvent) => {
      if (
        !(event.metaKey || event.ctrlKey) ||
        !event.altKey ||
        event.shiftKey ||
        event.key.toLowerCase() !== "v" ||
        isEditableTarget(event.target) ||
        !termRef.current
      ) {
        return;
      }
      event.preventDefault();
      void addRef.current();
    };
    window.addEventListener("keydown", handleKey);
    return () => window.removeEventListener("keydown", handleKey);
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void import("@tauri-apps/api/event")
      .then(({ listen }) =>
        listen("vocabulary-add-shortcut", () => {
          void addRef.current();
        }),
      )
      .then((stop) => {
        if (cancelled) stop();
        else unlisten = stop;
      })
      .catch(() => {
        // Running in a browser/test without the Tauri event bridge.
      });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  const visibleState =
    state.term === term
      ? state
      : {
          term,
          entry: null,
          status: term ? ("looking_up" as const) : ("idle" as const),
          error: null,
        };

  return { ...visibleState, addSelected };
}
