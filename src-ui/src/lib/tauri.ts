// Typed Tauri invoke wrappers for the pdfreader command surface
// (src-tauri/src/commands.rs). Centralising the call sites keeps the keys and
// argument shapes consistent with the Rust side and lets tests mock a single
// module.

import { invoke } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import type {
  CloseDocumentResult,
  DocumentSessionSnapshot,
  DocumentSettings,
  LinkAnnotation,
  OutlineNode,
  PageGeometry,
  RecentDocument,
  RenderResult,
  SelectionResult,
  TextRun,
  ViewportPoint,
} from "./types";

// `Location` is serialised as { page, x, y } where page is the PageNumber value.
export interface Location {
  page: number;
  x: number;
  y: number;
}

export const openDocument = (path: string, page?: number) =>
  invoke<DocumentSessionSnapshot>("open_document", { path, page: page ?? null });

export const closeDocument = (documentId: string) =>
  invoke<CloseDocumentResult>("close_document", { documentId });

export const getOutline = (documentId: string) =>
  invoke<OutlineNode[]>("get_outline", { documentId });

export const getLinks = (documentId: string, page: number) =>
  invoke<LinkAnnotation[]>("get_links", { documentId, page });

export const getPageGeometry = (documentId: string, page: number) =>
  invoke<PageGeometry>("get_page_geometry", { documentId, page });

export const renderPage = (
  documentId: string,
  page: number,
  scale: number,
  background?: string,
  foreground?: string,
) =>
  invoke<RenderResult>("render_page", {
    documentId,
    page,
    scale,
    background: background ?? null,
    foreground: foreground ?? null,
  });

export const getTextLayer = (documentId: string, page: number) =>
  invoke<TextRun[]>("get_text_layer", { documentId, page });

export const navigateTo = (documentId: string, location: Location) =>
  invoke<DocumentSessionSnapshot>("navigate_to", { documentId, location });

export const navigationBack = (documentId: string) =>
  invoke<DocumentSessionSnapshot>("navigation_back", { documentId });

export const settingsGet = (documentId: string) =>
  invoke<DocumentSettings>("settings_get", { documentId });

export const settingsSet = (documentId: string, patch: Partial<DocumentSettings["reading"]>) =>
  invoke<DocumentSettings>("settings_set", { documentId, patch });

export const hitTestSelection = (
  documentId: string,
  anchor: ViewportPoint,
  focus: ViewportPoint,
) => invoke<SelectionResult>("hit_test_selection", { documentId, anchor, focus });

export const copyText = (documentId: string, text: string) =>
  invoke<void>("copy_text", { documentId, text });

export const openExternalUrl = (url: string) =>
  invoke<void>("open_external_url", { url });

export const listRecent = () =>
  invoke<RecentDocument[]>("list_recent");

export const listFonts = () =>
  invoke<string[]>("list_fonts");

/**
 * Whether the UI is running inside the Android Tauri shell. Used to hide
 * desktop-only chrome (the draggable title bar, drag-drop file opening) and
 * adapt affordances that have no mobile equivalent. Detected from the webview
 * user agent rather than a plugin so it adds no dependency; it is only
 * meaningful inside the Tauri shell (in browsers/tests it stays false).
 */
export const isAndroid = (): boolean => {
  if (typeof navigator === "undefined") return false;
  return /android/i.test(navigator.userAgent);
};

/**
 * Show the native file-open dialog filtered to PDFs (`design.md:183`).
 * Returns the chosen path or null if the user cancelled. Outside the Tauri
 * shell (tests) this throws; callers should catch and fall back to the path
 * text input.
 */
export const pickPdf = async (): Promise<string | null> => {
  const selected = await openDialog({
    multiple: false,
    directory: false,
    filters: [{ name: "PDF", extensions: ["pdf"] }],
  });
  if (typeof selected === "string") return selected;
  return null;
};
