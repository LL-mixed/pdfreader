//! PDF reader platform: clipboard, paths, fullscreen, file open abstractions.

pub mod clipboard;
pub mod fullscreen;
pub mod opener;
pub mod translation;

pub use clipboard::{Clipboard, OsClipboard, PlatformError, StubClipboard};
pub use fullscreen::{FullscreenDriver, FullscreenError, FullscreenResult, NoopFullscreenDriver};
pub use opener::{is_safe_url, open_url};
pub use translation::{SystemTranslator, TranslationError, TranslationResult};

/// A curated list of UI font families that ship with at least one target
/// platform (`design.md:243` — "字体选择优先列出系统字体和最近使用字体").
///
/// First version ships a hand-picked set instead of enumerating system fonts:
/// font enumeration needs Core Text on macOS, fontconfig on Linux and the GDI
/// collection API on Windows, none of which justify the dependency weight for
/// a first-version picker. The list is ordered roughly by "likely present on
/// the current platform" so the most useful options surface first.
pub const fn curated_fonts() -> &'static [&'static str] {
    &[
        // macOS defaults
        "Helvetica",
        "Helvetica Neue",
        "Arial",
        "Times New Roman",
        "Georgia",
        "Courier New",
        "Menlo",
        // Cross-platform / web
        "Inter",
        "Roboto",
        "Segoe UI",
        // CJK safety net
        "PingFang SC",
        "Hiragino Sans",
        "Noto Sans CJK SC",
        "Microsoft YaHei",
        // Monospace
        "Consolas",
        "monospace",
        "system-ui",
    ]
}

#[cfg(test)]
mod curated_font_tests {
    use super::curated_fonts;

    #[test]
    fn curated_fonts_are_unique() {
        let fonts = curated_fonts();
        let mut sorted = fonts.to_vec();
        sorted.sort();
        let mut deduped = sorted.clone();
        deduped.dedup();
        assert_eq!(sorted, deduped, "curated_fonts must not contain duplicates");
    }

    #[test]
    fn curated_fonts_include_common_defaults() {
        let fonts = curated_fonts();
        assert!(fonts.contains(&"Helvetica"));
        assert!(fonts.contains(&"Arial"));
        assert!(fonts.contains(&"system-ui"));
    }
}
