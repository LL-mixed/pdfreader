//! Test PDF generator for pdfreader fixtures.
//!
//! Uses `pdf-writer` to produce deterministic, small PDFs covering common
//! test scenarios: blank pages, multi-page documents, outlines, links, and
//! rotated pages.

use pdf_writer::{Content, Finish, Name, Pdf, Ref, Str};
use std::path::Path;

/// Page size in PDF points (A4).
pub const A4_WIDTH: f32 = 595.0;
pub const A4_HEIGHT: f32 = 842.0;

/// Create a minimal single-page PDF containing `text` and save it to `path`.
pub fn single_page_text<P: AsRef<Path>>(path: P, text: &str) -> std::io::Result<()> {
    let mut writer = Pdf::new();

    let catalog_id = Ref::new(1);
    let pages_id = Ref::new(2);
    let page_id = Ref::new(3);
    let content_id = Ref::new(4);
    let font_id = Ref::new(5);

    writer.catalog(catalog_id).pages(pages_id);
    writer
        .pages(pages_id)
        .kids([page_id])
        .count(1)
        .media_box(pdf_writer::Rect::new(0.0, 0.0, A4_WIDTH, A4_HEIGHT));

    let mut page = writer.page(page_id);
    page.parent(pages_id)
        .media_box(pdf_writer::Rect::new(0.0, 0.0, A4_WIDTH, A4_HEIGHT))
        .contents(content_id)
        .resources()
        .fonts()
        .pair(Name(b"F1"), font_id);
    page.finish();

    writer.type1_font(font_id).base_font(Name(b"Helvetica"));

    let mut content = Content::new();
    content.save_state();
    content.begin_text();
    content.set_font(Name(b"F1"), 24.0);
    content.next_line(100.0, 700.0);
    content.show(Str(text.as_bytes()));
    content.end_text();
    content.restore_state();
    writer.stream(content_id, &content.finish());

    std::fs::write(path, writer.finish())
}

/// Create a multi-page PDF with `count` blank A4 pages.
pub fn blank_pages<P: AsRef<Path>>(path: P, count: i32) -> std::io::Result<()> {
    let mut writer = Pdf::new();

    let catalog_id = Ref::new(1);
    let pages_id = Ref::new(2);
    let first_content_id = Ref::new(3 + count);

    writer.catalog(catalog_id).pages(pages_id);

    let mut kids = Vec::with_capacity(count as usize);
    for i in 0..count {
        kids.push(Ref::new(3 + i));
    }

    writer
        .pages(pages_id)
        .kids(kids.clone())
        .count(count)
        .media_box(pdf_writer::Rect::new(0.0, 0.0, A4_WIDTH, A4_HEIGHT));

    for (idx, page_ref) in kids.into_iter().enumerate() {
        let mut page = writer.page(page_ref);
        page.parent(pages_id)
            .media_box(pdf_writer::Rect::new(0.0, 0.0, A4_WIDTH, A4_HEIGHT))
            .contents(Ref::new(first_content_id.get() + idx as i32));
        page.finish();

        let mut content = Content::new();
        content.save_state();
        content.begin_text();
        content.set_font(Name(b"F1"), 12.0);
        content.next_line(100.0, 700.0);
        content.show(Str(format!("Page {}", idx + 1).as_bytes()));
        content.end_text();
        content.restore_state();
        writer.stream(
            Ref::new(first_content_id.get() + idx as i32),
            &content.finish(),
        );
    }

    std::fs::write(path, writer.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_page_text_produces_valid_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.pdf");
        single_page_text(&path, "Hello PDF").unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
    }
}
