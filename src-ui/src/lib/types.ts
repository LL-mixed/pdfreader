// TypeScript mirrors of the Rust serde types exchanged over the Tauri IPC
// (crates: pdfreader-core, pdfreader-pdf, src-tauri/src/session.rs).

export interface OutlineNode {
  title: string;
  page: number | null;
  children: OutlineNode[];
}

export type LinkTarget =
  | { GoTo: { page: number } }
  | { Uri: string };

export interface LinkAnnotation {
  page: number;
  left: number;
  bottom: number;
  right: number;
  top: number;
  target: LinkTarget;
}

export interface PageGeometry {
  page: number;
  width_pt: number;
  height_pt: number;
  rotation: number;
}

export interface TextRun {
  text: string;
  page: number; // PageNumber serialises transparently as a number
  left: number;
  bottom: number;
  right: number;
  top: number;
  char_start: number;
  char_end: number;
}

export interface RenderResult {
  cache_url: string;
  page: number;
  scale: number;
  width: number;
  height: number;
  content_revision: number;
}

/** Reader offsets expressed at zoom 1, relative to the current page vertically. */
export interface ReadingPosition {
  page: number;
  offset: number;
  scrollLeft: number;
}

export interface DocumentSessionSnapshot {
  document_id: string;
  path: string;
  page_count: number;
  current_page: number;
  geometry: PageGeometry;
  can_go_back: boolean;
  zoom: number;
  theme: Theme;
  background: string;
  font_family: string | null;
  pdf_font_family: string | null;
  foreground: string | null;
  ui_font_scale: number;
}

export interface CloseDocumentResult {
  settings_flushed: boolean;
  warning: string | null;
}

export interface RecentDocument {
  path: string;
  opened_at: string;
}

export interface SelectionResult {
  rects: Array<[number, number, number, number]>;
  text: string;
}

export interface VocabularyEntry {
  term: string;
  normalized_term: string;
  translation: string;
  source_language: string;
  target_language: string;
  created_at: string;
  updated_at: string;
}

export interface ViewportPoint {
  page: number;
  x: number;
  y: number;
  zoom: number;
  viewport_width: number;
  viewport_height: number;
}

export type Theme = "light" | "dark" | "system";

export interface ReadingSettings {
  page: number;
  zoom: number;
  theme: Theme;
  background: string;
  font_family: string | null;
  pdf_font_family: string | null;
  foreground: string | null;
  ui_font_scale: number;
}

export interface DocumentSettings {
  schema_version: number;
  document_id: string;
  path_hint: string | null;
  reading: ReadingSettings;
  updated_at: string;
}
