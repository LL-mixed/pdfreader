//! Test PDF generator for pdfreader fixtures.
//!
//! Uses `pdf-writer` to produce deterministic, small PDFs covering common
//! test scenarios: blank pages, multi-page documents, outlines, links, and
//! rotated pages.

pub mod golden;

use pdf_writer::{
    types::ActionType, types::AnnotationType, Content, Finish, Name, Pdf, Rect, Ref, Str, TextStr,
};
use std::path::Path;

/// Page size in PDF points (A4).
pub const A4_WIDTH: f32 = 595.0;
pub const A4_HEIGHT: f32 = 842.0;

/// Sequential `Ref` allocator so generator code does not hand-manage object
/// numbers (which is error-prone once outlines, annotations and multiple
/// pages coexist).
struct RefAllocator {
    next: i32,
}

impl RefAllocator {
    fn new() -> Self {
        Self { next: 1 }
    }
    fn alloc(&mut self) -> Ref {
        let r = Ref::new(self.next);
        self.next += 1;
        r
    }
}

fn a4_box() -> Rect {
    Rect::new(0.0, 0.0, A4_WIDTH, A4_HEIGHT)
}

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

/// Create a single-page PDF that first fills the whole page with an opaque
/// white rectangle and then draws `text` on top. This mimics how real-world
/// PDF generators (Word, browsers, LaTeX with backgrounds) ship an explicit
/// white substrate, which defeats PDFium's clear-colour step — the case the
/// paper-recolour post-processing must handle.
pub fn single_page_text_on_white<P: AsRef<Path>>(path: P, text: &str) -> std::io::Result<()> {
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
    // Opaque white rectangle covering the whole page — the explicit substrate
    // most real PDFs draw on top of the media box. DeviceGray (the default fill
    // colour space) takes a single component, so `[1.0]` is white.
    content.save_state();
    content.set_fill_color([1.0]);
    content.rect(0.0, 0.0, A4_WIDTH, A4_HEIGHT);
    content.fill_nonzero();
    content.restore_state();
    // Text on top of the white fill.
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

/// Create a single-page PDF with a dark opaque substrate, light text, and a
/// light non-text shape. This covers documents authored for dark presentation
/// rather than the usual white-paper/black-ink convention.
pub fn single_page_text_on_dark<P: AsRef<Path>>(path: P, text: &str) -> std::io::Result<()> {
    single_page_text_on_dark_with_margin(path, text, 0.0)
}

/// Create a dark canvas with a 45-point unpainted margin on all sides.
pub fn single_page_text_on_inset_dark<P: AsRef<Path>>(path: P, text: &str) -> std::io::Result<()> {
    single_page_text_on_dark_with_margin(path, text, 45.0)
}

fn single_page_text_on_dark_with_margin(
    path: impl AsRef<Path>,
    text: &str,
    margin: f32,
) -> std::io::Result<()> {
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
    content.set_fill_color([13.0 / 255.0, 17.0 / 255.0, 23.0 / 255.0]);
    content.rect(
        margin,
        margin,
        A4_WIDTH - 2.0 * margin,
        A4_HEIGHT - 2.0 * margin,
    );
    content.fill_nonzero();
    content.restore_state();

    content.save_state();
    content.set_fill_color([1.0]);
    content.rect(400.0, 650.0, 100.0, 100.0);
    content.fill_nonzero();
    content.restore_state();

    content.save_state();
    content.set_fill_color([1.0]);
    content.begin_text();
    content.set_font(Name(b"F1"), 24.0);
    content.next_line(100.0, 700.0);
    content.show(Str(text.as_bytes()));
    content.end_text();
    content.restore_state();
    writer.stream(content_id, &content.finish());

    std::fs::write(path, writer.finish())
}

/// Create a dark page containing a large white vector canvas with black text,
/// plus a separate small white shape. This mimics SVG diagrams exported by a
/// browser or Quartz: the SVG root becomes a wide filled path whose background
/// should follow the reader paper colour, while smaller white artwork remains
/// semantically white.
pub fn single_page_with_embedded_white_canvas<P: AsRef<Path>>(
    path: P,
    text: &str,
) -> std::io::Result<()> {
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
    content.set_fill_color([13.0 / 255.0, 17.0 / 255.0, 23.0 / 255.0]);
    content.rect(0.0, 0.0, A4_WIDTH, A4_HEIGHT);
    content.fill_nonzero();
    content.restore_state();

    content.save_state();
    content.set_fill_color([1.0]);
    content.rect(30.0, 300.0, 535.0, 200.0);
    content.fill_nonzero();
    content.restore_state();

    content.save_state();
    content.set_fill_color([0.0]);
    content.begin_text();
    content.set_font(Name(b"F1"), 24.0);
    content.next_line(100.0, 400.0);
    content.show(Str(text.as_bytes()));
    content.end_text();
    content.restore_state();

    content.save_state();
    content.set_fill_color([1.0]);
    content.rect(400.0, 650.0, 100.0, 100.0);
    content.fill_nonzero();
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

/// A bookmark specification for [`outline_pdf`]: a title and the 1-based target
/// page number it should jump to.
pub struct OutlineSpec<'a> {
    pub title: &'a str,
    pub page: usize,
}

/// Create a multi-page PDF (each page labelled "Page N") with an outline tree
/// containing one bookmark per spec, each pointing at its target page via a
/// `/Fit` destination.
///
/// `page_count` must be large enough to cover every spec's target page.
pub fn outline_pdf<P: AsRef<Path>>(
    path: P,
    page_count: usize,
    items: &[OutlineSpec<'_>],
) -> std::io::Result<()> {
    assert!(page_count > 0, "outline_pdf needs at least one page");
    for spec in items {
        assert!(
            spec.page >= 1 && spec.page <= page_count,
            "outline bookmark target page out of range: {}",
            spec.page,
        );
    }

    let mut refs = RefAllocator::new();
    let mut writer = Pdf::new();

    let catalog_id = refs.alloc();
    let pages_id = refs.alloc();
    let page_refs: Vec<Ref> = (0..page_count).map(|_| refs.alloc()).collect();
    let content_refs: Vec<Ref> = (0..page_count).map(|_| refs.alloc()).collect();
    let font_id = refs.alloc();
    let outlines_id = refs.alloc();
    let item_refs: Vec<Ref> = (0..items.len()).map(|_| refs.alloc()).collect();

    writer
        .catalog(catalog_id)
        .pages(pages_id)
        .outlines(outlines_id);
    writer
        .pages(pages_id)
        .kids(page_refs.iter().copied())
        .count(page_count as i32)
        .media_box(a4_box());

    for (idx, page_ref) in page_refs.iter().enumerate() {
        let mut page = writer.page(*page_ref);
        page.parent(pages_id)
            .media_box(a4_box())
            .contents(content_refs[idx])
            .resources()
            .fonts()
            .pair(Name(b"F1"), font_id);
        page.finish();

        let mut content = Content::new();
        content.begin_text();
        content.set_font(Name(b"F1"), 24.0);
        content.next_line(100.0, 700.0);
        content.show(Str(format!("Page {}", idx + 1).as_bytes()));
        content.end_text();
        writer.stream(content_refs[idx], &content.finish());
    }

    writer.type1_font(font_id).base_font(Name(b"Helvetica"));

    if let (Some(first), Some(last)) = (item_refs.first(), item_refs.last()) {
        writer
            .outline(outlines_id)
            .first(*first)
            .last(*last)
            .count(item_refs.len() as i32);
    }

    for (i, spec) in items.iter().enumerate() {
        let mut item = writer.outline_item(item_refs[i]);
        item.title(TextStr(spec.title)).parent(outlines_id);
        if i > 0 {
            item.prev(item_refs[i - 1]);
        }
        if i + 1 < item_refs.len() {
            item.next(item_refs[i + 1]);
        }
        item.dest().page(page_refs[spec.page - 1]).fit();
        item.finish();
    }

    std::fs::write(path, writer.finish())
}

/// Create a 2-page PDF whose first page carries two link annotations:
/// a `/GoTo` link jumping to page 2 and a `/URI` link to
/// `https://example.com`. Used to validate link extraction.
pub fn internal_link_pdf<P: AsRef<Path>>(path: P) -> std::io::Result<()> {
    let mut refs = RefAllocator::new();
    let mut writer = Pdf::new();

    let catalog_id = refs.alloc();
    let pages_id = refs.alloc();
    let page1_id = refs.alloc();
    let page2_id = refs.alloc();
    let content1_id = refs.alloc();
    let content2_id = refs.alloc();
    let font_id = refs.alloc();
    let goto_annot_id = refs.alloc();
    let uri_annot_id = refs.alloc();

    writer.catalog(catalog_id).pages(pages_id);
    writer
        .pages(pages_id)
        .kids([page1_id, page2_id])
        .count(2)
        .media_box(a4_box());

    let mut page1 = writer.page(page1_id);
    page1
        .parent(pages_id)
        .media_box(a4_box())
        .contents(content1_id)
        .annotations([goto_annot_id, uri_annot_id])
        .resources()
        .fonts()
        .pair(Name(b"F1"), font_id);
    page1.finish();

    let mut page2 = writer.page(page2_id);
    page2
        .parent(pages_id)
        .media_box(a4_box())
        .contents(content2_id)
        .resources()
        .fonts()
        .pair(Name(b"F1"), font_id);
    page2.finish();

    writer.type1_font(font_id).base_font(Name(b"Helvetica"));

    let mut c1 = Content::new();
    c1.begin_text();
    c1.set_font(Name(b"F1"), 24.0);
    c1.next_line(100.0, 700.0);
    c1.show(Str(b"First page with links"));
    c1.end_text();
    writer.stream(content1_id, &c1.finish());

    let mut c2 = Content::new();
    c2.begin_text();
    c2.set_font(Name(b"F1"), 24.0);
    c2.next_line(100.0, 700.0);
    c2.show(Str(b"Second page target"));
    c2.end_text();
    writer.stream(content2_id, &c2.finish());

    // GoTo link → page 2.
    let mut goto_annot = writer.annotation(goto_annot_id);
    goto_annot
        .subtype(AnnotationType::Link)
        .rect(Rect::new(90.0, 690.0, 400.0, 730.0));
    goto_annot
        .action()
        .action_type(ActionType::GoTo)
        .destination()
        .page(page2_id)
        .fit();
    goto_annot.finish();

    // URI link → external site.
    let mut uri_annot = writer.annotation(uri_annot_id);
    uri_annot
        .subtype(AnnotationType::Link)
        .rect(Rect::new(90.0, 600.0, 400.0, 640.0));
    uri_annot
        .action()
        .action_type(ActionType::Uri)
        .uri(Str(b"https://example.com"));
    uri_annot.finish();

    std::fs::write(path, writer.finish())
}

/// Create a single-page PDF whose `/Rotate` attribute is set to `degrees`
/// (must be 0/90/180/270). Page body contains labelled text so it renders.
pub fn rotated_page_pdf<P: AsRef<Path>>(path: P, degrees: i32) -> std::io::Result<()> {
    assert!(
        matches!(degrees, 0 | 90 | 180 | 270),
        "degrees must be 0/90/180/270",
    );

    let mut refs = RefAllocator::new();
    let mut writer = Pdf::new();

    let catalog_id = refs.alloc();
    let pages_id = refs.alloc();
    let page_id = refs.alloc();
    let content_id = refs.alloc();
    let font_id = refs.alloc();

    writer.catalog(catalog_id).pages(pages_id);
    writer
        .pages(pages_id)
        .kids([page_id])
        .count(1)
        .media_box(a4_box());

    let mut page = writer.page(page_id);
    page.parent(pages_id)
        .media_box(a4_box())
        .contents(content_id)
        .rotate(degrees)
        .resources()
        .fonts()
        .pair(Name(b"F1"), font_id);
    page.finish();

    writer.type1_font(font_id).base_font(Name(b"Helvetica"));

    let mut content = Content::new();
    content.begin_text();
    content.set_font(Name(b"F1"), 24.0);
    content.next_line(100.0, 700.0);
    content.show(Str(format!("Rotated {degrees}").as_bytes()));
    content.end_text();
    writer.stream(content_id, &content.finish());

    std::fs::write(path, writer.finish())
}

/// Create a multi-page PDF where each page contains several distinct text
/// lines, so text-layer extraction tests have multiple runs per page to match.
pub fn multi_page_text<P: AsRef<Path>>(path: P, page_count: usize) -> std::io::Result<()> {
    assert!(page_count > 0, "multi_page_text needs at least one page");

    let mut refs = RefAllocator::new();
    let mut writer = Pdf::new();

    let catalog_id = refs.alloc();
    let pages_id = refs.alloc();
    let page_refs: Vec<Ref> = (0..page_count).map(|_| refs.alloc()).collect();
    let content_refs: Vec<Ref> = (0..page_count).map(|_| refs.alloc()).collect();
    let font_id = refs.alloc();

    writer.catalog(catalog_id).pages(pages_id);
    writer
        .pages(pages_id)
        .kids(page_refs.iter().copied())
        .count(page_count as i32)
        .media_box(a4_box());

    for (idx, page_ref) in page_refs.iter().enumerate() {
        let mut page = writer.page(*page_ref);
        page.parent(pages_id)
            .media_box(a4_box())
            .contents(content_refs[idx])
            .resources()
            .fonts()
            .pair(Name(b"F1"), font_id);
        page.finish();
    }

    writer.type1_font(font_id).base_font(Name(b"Helvetica"));

    for (idx, content_ref) in content_refs.iter().enumerate() {
        let mut content = Content::new();
        content.begin_text();
        content.set_font(Name(b"F1"), 18.0);
        for line in 0..3 {
            content.next_line(72.0, 700.0 - 30.0 * line as f32);
            content.show(Str(format!("Page {} line {}", idx + 1, line + 1).as_bytes()));
        }
        content.end_text();
        writer.stream(*content_ref, &content.finish());
    }

    std::fs::write(path, writer.finish())
}

/// Create a single-page A4 PDF with a header line near the top edge, a body
/// line in the middle, and a footer line near the bottom edge. Used to
/// validate that the selection layer excludes header/footer runs from copied
/// text (`design.md:297,321-329`).
///
/// Coordinates: PDF user space, origin bottom-left, A4 = 595×842.
/// Header sits at y≈810 (≈32pt from the top edge), body at y≈420, footer at
/// y≈30. With the default 6% header/footer threshold (~50pt), only the body
/// line should survive the selection filter.
pub fn header_footer_pdf<P: AsRef<Path>>(
    path: P,
    header: &str,
    body: &str,
    footer: &str,
) -> std::io::Result<()> {
    let mut refs = RefAllocator::new();
    let mut writer = Pdf::new();

    let catalog_id = refs.alloc();
    let pages_id = refs.alloc();
    let page_id = refs.alloc();
    let content_id = refs.alloc();
    let font_id = refs.alloc();

    writer.catalog(catalog_id).pages(pages_id);
    writer
        .pages(pages_id)
        .kids([page_id])
        .count(1)
        .media_box(a4_box());

    let mut page = writer.page(page_id);
    page.parent(pages_id)
        .media_box(a4_box())
        .contents(content_id)
        .resources()
        .fonts()
        .pair(Name(b"F1"), font_id);
    page.finish();

    writer.type1_font(font_id).base_font(Name(b"Helvetica"));

    let mut content = Content::new();
    content.begin_text();
    content.set_font(Name(b"F1"), 14.0);
    content.next_line(72.0, 810.0);
    content.show(Str(header.as_bytes()));
    content.next_line(0.0, -390.0);
    content.show(Str(body.as_bytes()));
    content.next_line(0.0, -390.0);
    content.show(Str(footer.as_bytes()));
    content.end_text();
    writer.stream(content_id, &content.finish());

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

    #[test]
    fn outline_pdf_produces_valid_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("outline.pdf");
        outline_pdf(
            &path,
            3,
            &[
                OutlineSpec {
                    title: "First",
                    page: 1,
                },
                OutlineSpec {
                    title: "Third",
                    page: 3,
                },
            ],
        )
        .unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.windows(9).any(|w| w == b"/Outlines"));
        assert!(bytes.windows(6).any(|w| w == b"/First"));
    }

    #[test]
    fn internal_link_pdf_produces_valid_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("links.pdf");
        internal_link_pdf(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.windows(4).any(|w| w == b"/URI"));
        assert!(bytes.windows(5).any(|w| w == b"/Link"));
    }

    #[test]
    fn rotated_page_pdf_produces_valid_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rotated.pdf");
        rotated_page_pdf(&path, 90).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.windows(7).any(|w| w == b"/Rotate"));
    }

    #[test]
    fn multi_page_text_produces_valid_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("multi.pdf");
        multi_page_text(&path, 2).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
    }

    #[test]
    fn header_footer_pdf_produces_valid_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("hf.pdf");
        header_footer_pdf(&path, "Header", "Body", "Footer").unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
    }

    #[test]
    #[should_panic(expected = "degrees must be 0/90/180/270")]
    fn rotated_page_rejects_bad_degrees() {
        let dir = tempfile::tempdir().unwrap();
        let _ = rotated_page_pdf(dir.path().join("bad.pdf"), 45);
    }

    #[test]
    #[should_panic(expected = "target page out of range")]
    fn outline_pdf_rejects_bad_target_page() {
        let dir = tempfile::tempdir().unwrap();
        let _ = outline_pdf(
            dir.path().join("bad.pdf"),
            1,
            &[OutlineSpec {
                title: "X",
                page: 5,
            }],
        );
    }
}
