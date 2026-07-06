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

/// Map a [`ViewportPoint`] to PDF user-space coordinates (`design.md:280`).
///
/// `page_width_pt`/`page_height_pt` are the page's unrotated size in points;
/// `rotation_deg` is the page's `/Rotate`. The same matrix pipeline handles
/// every rotation, so no per-degree branching leaks into callers.
pub fn viewport_to_pdf(
    vp: ViewportPoint,
    _page_width_pt: f64,
    page_height_pt: f64,
    rotation_deg: f64,
) -> PdfPoint {
    let fwd = page_transform(0.0, 0.0, page_height_pt, rotation_deg, vp.zoom);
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
}
