use pdfreader_core::types::PageNumber;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PageGeometry {
    pub page: PageNumber,
    pub width_pt: f64,
    pub height_pt: f64,
    pub rotation: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ViewportPoint {
    pub page: PageNumber,
    pub x: f64,
    pub y: f64,
}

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
