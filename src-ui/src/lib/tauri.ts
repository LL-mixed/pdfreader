// Typed Tauri invoke wrappers for the pdfreader command surface
// (src-tauri/src/commands.rs). Centralising the call sites keeps the keys and
// argument shapes consistent with the Rust side and lets tests mock a single
// module.

import { invoke } from "@tauri-apps/api/core";
import type {
  CloseDocumentResult,
  DocumentSessionSnapshot,
  DocumentSettings,
  LinkAnnotation,
  OutlineNode,
  PageGeometry,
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

export const renderPage = (documentId: string, page: number, scale: number) =>
  invoke<RenderResult>("render_page", { documentId, page, scale });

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
