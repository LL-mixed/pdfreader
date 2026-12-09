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
  VocabularyEntry,
} from "./types";

// `Location` is serialised as { page, x, y } where page is the PageNumber value.
export interface Location {
  page: number;
  x: number;
  y: number;
}

export const openDocument = async (path: string, page?: number) => {
  // SAF addresses identify provider streams. Import them before passing a
  // path to PDFium, including URIs from older recent-document entries.
  const readablePath = path.startsWith("content://")
    ? await resolvePdfUri(path)
    : path;
  return invoke<DocumentSessionSnapshot>("open_document", {
    path: readablePath,
    page: page ?? null,
  });
};

/**
 * Drain file paths that arrived via macOS `RunEvent::Opened` before the webview
 * had registered its `open-files` listener (the cold-start race). The backend
 * clears its cache on this call, so the same path is returned at most once.
 * Returns an empty array outside macOS or when no file was double-clicked.
 */
export const getPendingOpenFiles = () =>
  invoke<string[]>("get_pending_open_files");

/**
 * Resolve a `content://` URI (Android SAF picker result from `pickPdf`) into a
 * real filesystem path the backend can open. On Android the mobile picker
 * plugin copies the URI's bytes into a persistent cache file and returns its
 * path; on desktop this is a passthrough (the dialog already returns a path).
 */
export const resolvePdfUri = (uri: string) =>
  invoke<string>("resolve_pdf_uri", { uri });

/**
 * Show the SAF PDF picker (Android) and return a cache file path for the chosen
 * document. Replaces the `plugin-dialog` picker on Android, which crashes with
 * an unregistered ActivityResultLauncher (tauri#15506). Desktop callers should
 * use `pickPdf` instead.
 */
export const pickPdfAndroid = () => invoke<string | null>("pick_pdf");

export const closeDocument = (documentId: string) =>
  invoke<CloseDocumentResult>("close_document", { documentId });

export const getOutline = (documentId: string) =>
  invoke<OutlineNode[]>("get_outline", { documentId });

export const getLinks = (documentId: string, page: number) =>
  invoke<LinkAnnotation[]>("get_links", { documentId, page });

export const getPageGeometry = (documentId: string, page: number) =>
  invoke<PageGeometry>("get_page_geometry", { documentId, page });

/**
 * The device pixel ratio the renderer should target. Rendered page bitmaps are
 * produced at `pagePt × zoom × dpr` pixels and then displayed at the CSS size
 * `pagePt × zoom`, so on a high-DPR phone each physical pixel maps to a real
 * bitmap pixel instead of being stretched (otherwise text looks blurry next to
 * the crisp DOM-rendered outline). Desktop keeps a 2× floor even when an
 * external display reports DPR 1: WebKit can place a centred page on
 * fractional CSS pixels, and resampling a 1× bitmap at that subpixel offset
 * visibly blurs text. Android follows the physical DPR because its progressive
 * preview path controls memory separately. Clamped to a sane ceiling so a
 * 5×-retina device doesn't request a 5×-oversized bitmap.
 */
export const renderDevicePixelRatio = (): number => {
  const physicalDpr = Math.max(
    1,
    Math.min(3, typeof window === "undefined" ? 1 : window.devicePixelRatio || 1),
  );
  return isAndroid() ? physicalDpr : Math.max(2, physicalDpr);
};

/**
 * Pixel-density multiplier for the fast preview pass of the two-phase render.
 * Unlike the full-DPR pass, the preview caps its effective scale so the bitmap
 * stays around half a megapixel regardless of zoom — on a wide tablet where
 * fit-width zoom can be ~2.15, a dpr=1 preview would still be 2.3 MP (~1.3s/
 * page); capping the preview at scale 1.0 keeps it ~0.5 MP (~0.3s) so the first
 * paint is fast on every device. The high-res upgrade later replaces it.
 */
export const previewDprMultiplier = (zoom: number): number => {
  // Desktop readers must never stretch a low-resolution preview across a
  // Retina-sized page. WebKit can keep that preview mounted even after a
  // full-resolution cache entry has been produced, which makes PDF text look
  // visibly softer than the DOM outline. Desktop rendering therefore targets
  // full DPR from the first paint. Android keeps the capped preview because
  // its slower devices need the progressive path for responsive scrolling.
  if (!isAndroid()) return renderDevicePixelRatio();
  // Effective scale for the preview = zoom × multiplier. Cap it at 1.0 so the
  // preview never renders more pixels than a scale-1 page (~0.5 MP for A4).
  return zoom > 0 ? Math.min(1, 1 / zoom) : 1;
};

export const renderPage = (
  documentId: string,
  page: number,
  scale: number,
  background?: string,
  foreground?: string,
  /**
   * Pixel-density multiplier applied to `scale` before the IPC call. Defaults to
   * the full device pixel ratio (crisp rendering). Pass `1` for a fast low-res
   * preview pass in the two-phase progressive render (see useTabs). The frontend
   * always displays the result at the CSS size regardless of this value.
   */
  dprMultiplier?: number,
) => {
  const dpr = dprMultiplier ?? renderDevicePixelRatio();
  return invoke<RenderResult>("render_page", {
    documentId,
    page,
    scale: scale * dpr,
    background: background ?? null,
    foreground: foreground ?? null,
  });
};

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

export const vocabularyList = () =>
  invoke<VocabularyEntry[]>("vocabulary_list");

export const vocabularyLookup = (text: string) =>
  invoke<VocabularyEntry | null>("vocabulary_lookup", { text });

export const vocabularyAdd = (text: string) =>
  invoke<VocabularyEntry>("vocabulary_add", { text });

export const vocabularyRemove = (text: string) =>
  invoke<VocabularyEntry | null>("vocabulary_remove", { text });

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

export const isWindows = (): boolean =>
  typeof navigator !== "undefined" && /\bWindows NT\b/i.test(navigator.userAgent);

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
