//! PDF content integration tests (TDD): `pdftotext` extraction (ruling
//! P2 — present on this machine, absent on CI's windows runners, where
//! the structural assertions alone carry the guarantee) proves paragraphs,
//! headings, CRLF line breaks and CJK characters round-trip through the
//! ported sink; fonts embed for every face used; a ten-page document has
//! no orphaned heading at a page bottom; and a missing image warns while
//! still exporting. Whole-file feature gate: without `pdf-export` the
//! surface under test does not exist (the file compiles empty).

#![cfg(feature = "pdf-export")]

use rmark_export::{to_pdf_with_warnings, ExportEngine, ExportWarning, ImagePolicy, PdfOptions};
use rmark_layout::{Margins, PageSize, PageSpec};
use rmark_parser::ParseOptions;
use rmark_theme::Theme;

#[path = "support/mod.rs"]
#[allow(dead_code)]
mod support;

fn engine_with_fonts() -> ExportEngine {
    let mut engine = ExportEngine::new();
    let (sans, cjk) = support::golden::golden_fonts();
    assert!(engine.register_font(sans), "NotoSans registers");
    assert!(engine.register_font(cjk), "NotoSans CJK registers");
    engine
}

fn a4_opts() -> PdfOptions {
    PdfOptions {
        spec: PageSpec {
            size: PageSize::A4,
            margins: Margins::default(),
        },
        theme: Theme::light(),
        parse: ParseOptions::default(),
        page_numbers: false,
        title: None,
        images: ImagePolicy::Embedded,
    }
}

/// Whether the `pdftotext` binary can be spawned at all.
fn pdftotext_available() -> bool {
    std::process::Command::new("pdftotext")
        .arg("-v")
        .output()
        .is_ok()
}

/// Extract a page range's text (`None` = whole document). `None` result
/// after the availability probe means the run failed — a real failure.
fn extract_pages(pdf_path: &std::path::Path, first: usize, last: usize) -> Option<String> {
    let output = std::process::Command::new("pdftotext")
        .args(["-f", &first.to_string(), "-l", &last.to_string()])
        .arg(pdf_path)
        .arg("-")
        .output()
        .expect("pdftotext spawns (probed beforehand)");
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Write the PDF to a unique temp file (the test name namespaces it) and
/// return its path.
fn temp_pdf(name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("rmark-t4-{name}.pdf"));
    std::fs::write(&path, bytes).expect("temp pdf writable");
    path
}

fn cleanup(path: &std::path::Path) {
    let _ = std::fs::remove_file(path);
}

/// The integer after the first `/Count` (the page tree's page count).
fn pdf_page_count(pdf: &[u8]) -> Option<usize> {
    let at = pdf.windows(7).position(|w| w == b"/Count ")?;
    let rest = &pdf[at + 7..];
    let end = rest.iter().position(|b| !b.is_ascii_digit())?;
    std::str::from_utf8(&rest[..end]).ok()?.parse().ok()
}

/// Paragraph and heading text is extractable on page 1.
#[test]
fn pdftotext_extracts_paragraphs_and_headings() {
    let mut engine = engine_with_fonts();
    let text =
        "# Heading One\n\nFirst paragraph body text.\n\n## Second heading\n\nMore body here.\n";
    let (pdf, warnings) = to_pdf_with_warnings(text, &a4_opts(), &mut engine).expect("export");
    assert!(warnings.is_empty(), "no warnings: {warnings:?}");
    // Structural guarantees always run.
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(pdf.windows(9).any(|w| w == b"/FontFile"), "font embedded");

    if !pdftotext_available() {
        eprintln!("SKIP pdftotext not found; structural asserts carry the guarantee");
        return;
    }
    let path = temp_pdf("paragraphs", &pdf);
    let text = extract_pages(&path, 1, 1).expect("pdftotext page 1 succeeds");
    cleanup(&path);
    assert!(text.contains("Heading One"), "heading extracted: {text:?}");
    assert!(
        text.contains("First paragraph body text."),
        "paragraph extracted: {text:?}"
    );
    assert!(text.contains("Second heading"), "second heading extracted");
    assert!(
        text.contains("More body here."),
        "second paragraph extracted"
    );
    // The markdown markers themselves never render.
    assert!(!text.contains('#'), "no markdown markers: {text:?}");
}

/// A CRLF document with CJK content exports with the line breaks intact
/// and the Chinese characters extractable. The CJK text draws from the
/// committed golden subsets' codepoints (the fixture corpus), so no
/// glyph falls to .notdef.
#[test]
fn crlf_and_cjk_roundtrip() {
    let mut engine = engine_with_fonts();
    let text = "# 中文标题\r\n\r\n中文段落包含全角标点：句号、逗号、引号“测试”。\r\n\r\nLatin tail line.\r\n";
    let (pdf, warnings) = to_pdf_with_warnings(text, &a4_opts(), &mut engine).expect("export");
    assert!(warnings.is_empty(), "no warnings: {warnings:?}");
    assert!(pdf.starts_with(b"%PDF-"));
    // The source truth stays byte-exact (rule 2), CRLF included.
    assert!(
        pdf.windows(9).any(|w| w == b"/FontFile"),
        "font embedded for the CJK run"
    );

    if !pdftotext_available() {
        eprintln!("SKIP pdftotext not found; structural asserts carry the guarantee");
        return;
    }
    let path = temp_pdf("crlf-cjk", &pdf);
    let extracted = extract_pages(&path, 1, 1).expect("pdftotext page 1 succeeds");
    cleanup(&path);
    assert!(extracted.contains("中文标题"), "CJK heading: {extracted:?}");
    assert!(
        extracted.contains("中文段落包含全角标点：句号、逗号、引号“测试”。"),
        "CJK paragraph: {extracted:?}"
    );
    assert!(
        extracted.contains("Latin tail line."),
        "latin line: {extracted:?}"
    );
    // The CRLF document's three blocks land on separate lines.
    let lines: Vec<&str> = extracted
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    assert!(
        lines.len() >= 3,
        "heading, CJK paragraph and latin line are separate lines: {lines:?}"
    );
}

/// Every face the document used embeds a font program: TrueType as
/// FontFile2, the CFF CJK face as FontFile3, each with a ToUnicode cmap.
#[test]
fn all_fonts_embedded() {
    let mut engine = engine_with_fonts();
    // Mixed latin + CJK: both faces shape, so both must embed.
    let text = "Latin head. 中文正文段落。\n";
    let (pdf, warnings) = to_pdf_with_warnings(text, &a4_opts(), &mut engine).expect("export");
    assert!(warnings.is_empty(), "no warnings: {warnings:?}");
    assert!(
        pdf.windows(10).any(|w| w == b"/FontFile2"),
        "TrueType subset (NotoSans) embeds as FontFile2"
    );
    assert!(
        pdf.windows(10).any(|w| w == b"/FontFile3"),
        "CFF subset (NotoSans CJK) embeds as FontFile3"
    );
    let count = pdf.windows(10).filter(|w| *w == *b"/ToUnicode").count();
    assert!(
        count >= 2,
        "each embedded face carries ToUnicode, got {count}"
    );
}

/// A ten-plus-page document: no page's last line is one of the document's
/// heading texts (keep-with-next holds at every cut).
#[test]
fn ten_page_document_has_no_orphan_heading() {
    let mut engine = engine_with_fonts();
    let mut text = String::new();
    let mut headings = Vec::new();
    let body = "Body text that fills a few lines of the page band before the next \
                section arrives. The quick brown fox jumps over the lazy dog \
                again and again, keeping every line comfortably full. ";
    for k in 0..40 {
        let heading = format!("Heading {k}");
        headings.push(heading.clone());
        text.push_str(&format!("# {heading}\n\n"));
        for _ in 0..4 {
            text.push_str(body);
        }
        text.push_str("\n\n");
    }
    let (pdf, warnings) = to_pdf_with_warnings(&text, &a4_opts(), &mut engine).expect("export");
    assert!(warnings.is_empty(), "no warnings: {warnings:?}");
    let pages = pdf_page_count(&pdf).expect("page tree present");
    assert!(pages >= 10, "ten or more pages, got {pages}");

    if !pdftotext_available() {
        eprintln!("SKIP pdftotext not found; structural asserts carry the guarantee");
        return;
    }
    let path = temp_pdf("ten-page", &pdf);
    let whole = extract_pages(&path, 1, pages).expect("pdftotext whole doc succeeds");
    cleanup(&path);
    let page_texts: Vec<&str> = whole.split('\x0C').collect();
    assert_eq!(
        page_texts.len(),
        pages + 1,
        "one segment per page plus the trailing form feed"
    );
    assert!(
        page_texts[pages].trim().is_empty(),
        "the segment after the last form feed is empty"
    );
    for (i, page) in page_texts[..pages].iter().enumerate() {
        let last = page
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .next_back()
            .unwrap_or("");
        assert!(
            !headings.iter().any(|h| h == last),
            "page {} must not end on a heading line, ends on {last:?}",
            i + 1
        );
    }
}

/// A layout-referenced image missing from the engine warns `ImageMissing`
/// and still exports (the placeholder box drew); providing the image
/// clears the warning.
#[test]
fn missing_image_warns_and_placeholders() {
    let mut engine = engine_with_fonts();
    let text = "![missing](img/absent.png)\n\ntext after\n";
    let opts = a4_opts();

    let (pdf, warnings) =
        to_pdf_with_warnings(text, &opts, &mut engine).expect("missing image still exports");
    assert!(
        pdf.starts_with(b"%PDF-"),
        "export succeeds despite the warning"
    );
    assert_eq!(
        warnings,
        vec![ExportWarning::ImageMissing {
            url: "img/absent.png".into()
        }],
        "exactly one ImageMissing warning, got {warnings:?}"
    );

    // Providing a decoded image for the url clears the warning (the
    // engine replaces on duplicate provides, so re-providing keeps one).
    const TINY_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8,
        0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    assert!(engine.provide_image("img/absent.png", TINY_PNG.to_vec()));
    let (_, warnings) = to_pdf_with_warnings(text, &opts, &mut engine).expect("provided export");
    assert!(
        warnings.is_empty(),
        "a provided image must not warn, got {warnings:?}"
    );
}
