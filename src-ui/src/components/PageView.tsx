import type { RenderResult } from "../lib/types";

interface PageViewProps {
  render: RenderResult | null;
  loading: boolean;
  error: string | null;
}

/** Displays the rendered page bitmap returned by `render_page`. */
export function PageView({ render, loading, error }: PageViewProps) {
  if (loading) {
    return <div className="page-placeholder">Rendering…</div>;
  }
  if (error) {
    return <div className="page-error" role="alert">{error}</div>;
  }
  if (!render) {
    return <div className="page-placeholder">Open a PDF to begin reading.</div>;
  }
  return (
    <img
      className="page-bitmap"
      src={render.cache_url}
      alt={`page ${render.page}`}
      width={render.width}
      height={render.height}
      data-testid="page-bitmap"
    />
  );
}
