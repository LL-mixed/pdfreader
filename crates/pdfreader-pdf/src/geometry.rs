use pdfreader_core::types::PageNumber;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PageGeometry {
    pub page: PageNumber,
    pub width_pt: f64,
    pub height_pt: f64,
    pub rotation: u16,
}

// The full `ViewportPoint { page, x, y, zoom }` and the viewport→PDF matrix
// live in `pdfreader-core::geometry`. Re-exported here so the geometry module
// stays the one-stop entry point for callers working through the PDF crate.
pub use pdfreader_core::geometry::{
    page_offset, page_transform, page_viewport_size, viewport_to_pdf, PdfPoint, ViewportPoint,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_geometry_serializes() {
        let geom = PageGeometry {
            page: PageNumber::new(0),
            width_pt: 612.0,
            height_pt: 792.0,
            rotation: 0,
        };
        let json = serde_json::to_string(&geom).unwrap();
        assert!(json.contains("612.0"));
    }
}
