use pdfreader_core::types::PageNumber;
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextRun {
    pub text: String,
    pub page: PageNumber,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl fmt::Display for TextRun {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.text.fmt(f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TextPosition {
    pub page: PageNumber,
    pub char_index: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SelectionRange {
    pub anchor: TextPosition,
    pub focus: TextPosition,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_run_display_outputs_text() {
        let run = TextRun {
            text: "Hello".to_string(),
            page: PageNumber::new(0),
            x: 10.0,
            y: 20.0,
            width: 30.0,
            height: 12.0,
        };
        assert_eq!(run.to_string(), "Hello");
    }
}
