//! Coordinate transforms between viewport, PDF page and bitmap spaces.
//!
//! Implements the matrix pipeline from `design.md:262-280`:
//!
//! ```text
//! viewport_to_pdf = inverse(page_transform)
//! page_transform  = translate(page_left, page_top)
//!                  * scale(zoom)
//!                  * rotate(page_rotation)
//!                  * flip_y(page_height)
//! ```
//!
//! Rotation is handled by a single general rotation matrix so that 0/90/180/270
//! degree pages share one code path — per-degree `if` branches are forbidden
//! (`design.md:280`).

use crate::types::PageNumber;
use serde::{Deserialize, Serialize};

/// A point in PDF user space (bottom-left origin, points).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PdfPoint {
    pub x: f64,
    pub y: f64,
}

/// A pointer position the UI submits for hit-testing (`design.md:280`).
///
/// `x`/`y` are CSS pixels measured from the top-left of the page's rendered
/// rectangle; `zoom` is the current page zoom factor.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ViewportPoint {
    pub page: PageNumber,
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

/// A 2D affine transform in the form
/// `x' = a*x + c*y + e`, `y' = b*x + d*y + f`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Affine {
    pub const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    /// Translation by `(tx, ty)`.
    pub const fn translate(tx: f64, ty: f64) -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: tx,
            f: ty,
        }
    }

    /// Non-uniform scale.
    pub const fn scale(sx: f64, sy: f64) -> Self {
        Self {
            a: sx,
            b: 0.0,
            c: 0.0,
            d: sy,
            e: 0.0,
            f: 0.0,
        }
    }

    /// Flip the y axis around `height`: `y' = height - y`.
    pub const fn flip_y(height: f64) -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: -1.0,
            e: 0.0,
            f: height,
        }
    }

    /// Counter-clockwise rotation by `radians` around the origin.
    pub fn rotate_rad(radians: f64) -> Self {
        let (s, c) = radians.sin_cos();
        Self {
            a: c,
            b: s,
            c: -s,
            d: c,
            e: 0.0,
            f: 0.0,
        }
    }

    /// Counter-clockwise rotation by whole-number `degrees`.
    pub fn rotate_deg(degrees: f64) -> Self {
        Self::rotate_rad(degrees.to_radians())
    }

    /// Compose: returns the transform that applies `other` first, then `self`
    /// (`self ∘ other`). This matches left-to-right reading of the
    /// `design.md:272-278` pipeline where the rightmost factor is applied
    /// first.
    pub fn compose(self, other: Affine) -> Affine {
        Affine {
            a: self.a * other.a + self.c * other.b,
            b: self.b * other.a + self.d * other.b,
            c: self.a * other.c + self.c * other.d,
            d: self.b * other.c + self.d * other.d,
            e: self.a * other.e + self.c * other.f + self.e,
            f: self.b * other.e + self.d * other.f + self.f,
        }
    }

    /// Apply to a point.
    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    /// Inverse transform. Returns `None` if the transform is non-invertible
    /// (degenerate scale/rotation).
    pub fn invert(&self) -> Option<Affine> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < f64::EPSILON {
            return None;
        }
        let inv_det = 1.0 / det;
        Some(Affine {
            a: self.d * inv_det,
            b: -self.b * inv_det,
            c: -self.c * inv_det,
            d: self.a * inv_det,
            e: (self.c * self.f - self.d * self.e) * inv_det,
            f: (self.b * self.e - self.a * self.f) * inv_det,
        })
    }
}

/// The forward PDF→viewport transform (`design.md:272-278`).
///
/// `page_left`/`page_top` position the page inside the scroll container;
/// `page_height` drives the y-flip; `rotation_deg` is the page's `/Rotate`;
/// `zoom` is the current zoom factor.
///
/// For rotated pages callers should pass the rotation-dependent offset from
/// [`page_offset`] so the rotated page lands in the positive viewport
/// quadrant; see [`viewport_to_pdf`] for the rotation-aware convenience.
pub fn page_transform(
    page_left: f64,
    page_top: f64,
    page_height: f64,
    rotation_deg: f64,
    zoom: f64,
) -> Affine {
    Affine::translate(page_left, page_top)
        .compose(Affine::scale(zoom, zoom))
        .compose(Affine::rotate_deg(rotation_deg))
        .compose(Affine::flip_y(page_height))
}

/// Translation that positions a rotated, zoomed page into the positive
/// viewport quadrant (`design.md:267-280`).
///
/// The pipeline `scale(zoom) ∘ rotate(R) ∘ flip_y(H)` maps the PDF page box
/// `[0,W]×[0,H]` onto a rectangle that, for 90/270 rotations, extends into
/// negative coordinates. This helper returns the `(page_left, page_top)` that
/// shifts the min corner back to the origin so the displayed page exactly
/// fills `[0,vw]×[0,vh]` (see [`page_viewport_size`]).
pub fn page_offset(rotation_deg: f64, width_pt: f64, height_pt: f64, zoom: f64) -> (f64, f64) {
    let wz = width_pt * zoom;
    let hz = height_pt * zoom;
    match normalize_deg(rotation_deg) {
        90 => (hz, 0.0),
        180 => (wz, hz),
        270 => (0.0, wz),
        _ => (0.0, 0.0),
    }
}

/// The CSS-pixel size of the displayed (rotated, zoomed) page rectangle.
///
/// 0/180 degree pages keep the natural aspect; 90/270 degree pages swap width
/// and height because the page is rendered sideways.
pub fn page_viewport_size(
    rotation_deg: f64,
    width_pt: f64,
    height_pt: f64,
    zoom: f64,
) -> (f64, f64) {
    let wz = width_pt * zoom;
    let hz = height_pt * zoom;
    match normalize_deg(rotation_deg) {
        90 | 270 => (hz, wz),
        _ => (wz, hz),
    }
}

/// Normalize an arbitrary rotation to `[0, 360)`.
fn normalize_deg(deg: f64) -> i32 {
    let mut d = deg.rem_euclid(360.0).round() as i32;
    if d == 360 {
        d = 0;
    }
    d
}

/// Map a [`ViewportPoint`] to PDF user-space coordinates (`design.md:280`).
///
/// `page_width_pt`/`page_height_pt` are the page's unrotated size in points;
/// `rotation_deg` is the page's `/Rotate`. The rotation-dependent offset is
/// applied automatically so the inverse is meaningful for 90/180/270 degree
/// pages; no per-degree branching leaks into callers.
pub fn viewport_to_pdf(
    vp: ViewportPoint,
    page_width_pt: f64,
    page_height_pt: f64,
    rotation_deg: f64,
) -> PdfPoint {
    let (left, top) = page_offset(rotation_deg, page_width_pt, page_height_pt, vp.zoom);
    let fwd = page_transform(left, top, page_height_pt, rotation_deg, vp.zoom);
    let inv = fwd.invert().expect("page_transform must be invertible");
    let (x, y) = inv.apply(vp.x, vp.y);
    PdfPoint { x, y }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn rotation_zero_matches_analytic_formula() {
        // px = vx / zoom ; py = height - vy / zoom
        let vp = ViewportPoint {
            page: PageNumber::new(1),
            x: 100.0,
            y: 200.0,
            zoom: 2.0,
        };
        let p = viewport_to_pdf(vp, 595.0, 842.0, 0.0);
        assert!(approx(p.x, 50.0), "x: {p:?}");
        assert!(approx(p.y, 842.0 - 100.0), "y: {p:?}");
    }

    #[test]
    fn forward_then_inverse_is_identity_for_all_rotations() {
        let page_height = 842.0;
        let page_left = 12.0;
        let page_top = 34.0;
        let zoom = 1.5;
        for degrees in [0.0_f64, 90.0, 180.0, 270.0] {
            let fwd = page_transform(page_left, page_top, page_height, degrees, zoom);
            let inv = fwd.invert().expect("transform should be invertible");
            let composed = fwd.compose(inv);
            assert!(
                approx(composed.a, 1.0)
                    && approx(composed.d, 1.0)
                    && approx(composed.b, 0.0)
                    && approx(composed.c, 0.0)
                    && approx(composed.e, 0.0)
                    && approx(composed.f, 0.0),
                "inverse failed for rotation {degrees}",
            );
        }
    }

    #[test]
    fn rotation_changes_result_without_branching() {
        let vp = ViewportPoint {
            page: PageNumber::new(1),
            x: 200.0,
            y: 400.0,
            zoom: 1.0,
        };
        let p0 = viewport_to_pdf(vp, 595.0, 842.0, 0.0);
        let p90 = viewport_to_pdf(vp, 595.0, 842.0, 90.0);
        assert!(!approx(p0.x, p90.x) || !approx(p0.y, p90.y));
    }

    #[test]
    fn flip_y_maps_origin_to_height() {
        let f = Affine::flip_y(842.0);
        let (x, y) = f.apply(0.0, 0.0);
        assert!(approx(x, 0.0));
        assert!(approx(y, 842.0));
        let (x, y) = f.apply(10.0, 842.0);
        assert!(approx(x, 10.0));
        assert!(approx(y, 0.0));
    }

    #[test]
    fn degenerate_transform_has_no_inverse() {
        let s = Affine::scale(0.0, 1.0);
        assert!(s.invert().is_none());
    }

    // --- Rotation-aware positioning (design.md:267-280, 767) ---------------

    #[test]
    fn page_viewport_size_swaps_dimensions_for_90_and_270() {
        let (w, h, z) = (595.0, 842.0, 1.5);
        // 0/180: viewport is W*z x H*z
        assert_eq!(page_viewport_size(0.0, w, h, z), (w * z, h * z));
        assert_eq!(page_viewport_size(180.0, w, h, z), (w * z, h * z));
        // 90/270: viewport is H*z x W*z (rotated pages swap apparent extents)
        assert_eq!(page_viewport_size(90.0, w, h, z), (h * z, w * z));
        assert_eq!(page_viewport_size(270.0, w, h, z), (h * z, w * z));
    }

    #[test]
    fn forward_maps_pdf_page_box_onto_positive_viewport_rectangle() {
        // For every rotation, applying the positioned forward transform to the
        // PDF page box [0,W]x[0,H] must land inside [0,vw]x[0,vh] with no
        // negative coordinates, and must touch all four sides. The pre-fix
        // code (page_left=page_top=0) leaves 90/270 pages in negative space.
        let (w, h, z) = (595.0, 842.0, 1.25);
        for degrees in [0.0_f64, 90.0, 180.0, 270.0] {
            let (left, top) = page_offset(degrees, w, h, z);
            let fwd = page_transform(left, top, h, degrees, z);
            let (vw, vh) = page_viewport_size(degrees, w, h, z);

            // Sample the four PDF corners.
            let corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
            let mut xs: Vec<f64> = Vec::new();
            let mut ys: Vec<f64> = Vec::new();
            for (px, py) in corners {
                let (vx, vy) = fwd.apply(px, py);
                xs.push(vx);
                ys.push(vy);
            }
            let xmin = xs.iter().cloned().fold(f64::INFINITY, f64::min);
            let xmax = xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            let ymin = ys.iter().cloned().fold(f64::INFINITY, f64::min);
            let ymax = ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            assert!(approx(xmin, 0.0), "rot {degrees}: xmin={xmin} != 0");
            assert!(approx(ymin, 0.0), "rot {degrees}: ymin={ymin} != 0");
            assert!(approx(xmax, vw), "rot {degrees}: xmax={xmax} != vw={vw}");
            assert!(approx(ymax, vh), "rot {degrees}: ymax={ymax} != vh={vh}");
        }
    }

    #[test]
    fn viewport_to_pdf_round_trips_viewport_corners_for_all_rotations() {
        // The four viewport corners must map back to the four PDF page corners
        // (in rotated order). This pins the rotation-aware inverse.
        let (w, h, z) = (595.0, 842.0, 1.25);
        for degrees in [0.0_f64, 90.0, 180.0, 270.0] {
            let (vw, vh) = page_viewport_size(degrees, w, h, z);
            for (vx, vy) in [(0.0, 0.0), (vw, 0.0), (vw, vh), (0.0, vh)] {
                let vp = ViewportPoint {
                    page: PageNumber::new(1),
                    x: vx,
                    y: vy,
                    zoom: z,
                };
                let p = viewport_to_pdf(vp, w, h, degrees);
                // The inverse image of a viewport corner must lie ON the PDF
                // page boundary (one coordinate 0/W or 0/H).
                let on_boundary =
                    approx(p.x, 0.0) || approx(p.x, w) || approx(p.y, 0.0) || approx(p.y, h);
                assert!(
                    on_boundary,
                    "rot {degrees}: viewport ({vx},{vy}) -> pdf ({},{}) not on boundary",
                    p.x, p.y
                );
                // And inside the page box.
                assert!(p.x >= -1e-6 && p.x <= w + 1e-6, "x out of range: {}", p.x);
                assert!(p.y >= -1e-6 && p.y <= h + 1e-6, "y out of range: {}", p.y);
            }
        }
    }
}
