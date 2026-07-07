import type { LinkAnnotation } from "../lib/types";

interface LinkOverlayProps {
  links: LinkAnnotation[];
  /** PDF page width in points (native, unrotated). */
  widthPt: number;
  /** PDF page height in points (native, unrotated). */
  heightPt: number;
  /** Displayed bitmap width in CSS px. */
  widthPx: number;
  /** Displayed bitmap height in CSS px. */
  heightPx: number;
  onNavigate: (page: number) => void;
  onOpenExternal: (url: string) => void;
}

/**
 * Transparent clickable hot zones for PDF link annotations
 * (`design.md:312-319`). Link rectangles arrive in PDF user-space coordinates
 * (origin bottom-left, units of points) and are converted to CSS pixels over
 * the displayed page bitmap. GoTo links navigate and enter the back stack;
 * Uri links hand off to the system browser via `onOpenExternal` (the caller
 * is responsible for the confirmation step, `design.md:317`).
 *
 * Note: the PDF→CSS math assumes a 0° page rotation. Rotated pages need the
 * same rotation-aware matrix as `hit_test_selection`; that lands alongside
 * continuous scroll in a later pass.
 */
export function LinkOverlay({
  links,
  widthPt,
  heightPt,
  widthPx,
  heightPx,
  onNavigate,
  onOpenExternal,
}: LinkOverlayProps) {
  if (links.length === 0) return null;
  const sx = widthPt > 0 ? widthPx / widthPt : 0;
  const sy = heightPt > 0 ? heightPx / heightPt : 0;

  return (
    <div className="link-overlay" data-testid="link-overlay">
      {links.map((link, i) => {
        const left = link.left * sx;
        const width = (link.right - link.left) * sx;
        // PDF origin is bottom-left; CSS origin is top-left.
        const top = heightPx - link.top * sy;
        const height = (link.top - link.bottom) * sy;
        const isGoto = "GoTo" in link.target;
        const label = isGoto
          ? `Go to page ${link.target.GoTo.page}`
          : `Open external link`;
        const title =
          isGoto ? label : `Open ${link.target.Uri} in browser`;
        return (
          <button
            key={i}
            type="button"
            className="link-zone"
            data-testid="link-zone"
            aria-label={label}
            title={title}
            style={{
              left: `${left}px`,
              top: `${top}px`,
              width: `${width}px`,
              height: `${height}px`,
            }}
            // Stop pointer events so a link click does not start a selection
            // drag on the underlying page (which would capture the pointer and
            // swallow the click).
            onPointerDown={(e) => e.stopPropagation()}
            onPointerUp={(e) => e.stopPropagation()}
            onClick={(e) => {
              e.stopPropagation();
              if (isGoto) {
                onNavigate(link.target.GoTo.page);
              } else {
                onOpenExternal(link.target.Uri);
              }
            }}
          />
        );
      })}
    </div>
  );
}
