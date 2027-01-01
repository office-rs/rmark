//! Determinism integration tests (TDD): identical input — identical font
//! registrations in the same order, identical options — must encode to
//! byte-identical PDFs, CJK included; and the registration order must not
//! change the pagination. Whole-file feature gate: without `pdf-export`
//! the surface under test does not exist (the file compiles empty).

#![cfg(feature = "pdf-export")]

use rmark_export::{to_pdf, ExportEngine, ImagePolicy, PdfOptions};
use rmark_layout::{Margins, PageSize, PageSpec};
use rmark_parser::ParseOptions;
use rmark_theme::Theme;

#[path = "support/mod.rs"]
#[allow(dead_code)]
mod support;

/// Both golden subsets registered in the fixed order.
fn engine_with_fonts() -> ExportEngine {
    let mut engine = ExportEngine::new();
    let (sans, cjk) = support::golden::golden_fonts();
    assert!(engine.register_font(sans), "NotoSans registers");
    assert!(engine.register_font(cjk), "NotoSans CJK registers");
    engine
}

/// CJK-first: the same two subsets, reversed order.
fn engine_with_fonts_reversed() -> ExportEngine {
    let mut engine = ExportEngine::new();
    let (sans, cjk) = support::golden::golden_fonts();
    assert!(engine.register_font(cjk), "CJK registers");
    assert!(engine.register_font(sans), "NotoSans registers");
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
        page_numbers: true,
        title: None,
        images: ImagePolicy::Embedded,
    }
}

/// A mixed latin + CJK document (the CJK fixture's core content).
fn cjk_document() -> String {
    std::fs::read_to_string(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../layout/tests/golden/fixtures/09-cjk.md"),
    )
    .expect("CJK fixture is committed next to rmark-layout")
}

/// The integer after the first `/Count` (the page tree's page count).
fn pdf_page_count(pdf: &[u8]) -> Option<usize> {
    let at = pdf.windows(7).position(|w| w == b"/Count ")?;
    let rest = &pdf[at + 7..];
    let end = rest.iter().position(|b| !b.is_ascii_digit())?;
    std::str::from_utf8(&rest[..end]).ok()?.parse().ok()
}

/// The same engine, the same input, exported twice: byte-identical —
/// CJK text included. A fresh engine with the same registrations produces
/// the same bytes too (no hidden engine state).
#[test]
fn same_input_twice_is_byte_identical() {
    let mut engine = engine_with_fonts();
    let text = cjk_document();
    let first = to_pdf(&text, &a4_opts(), &mut engine).expect("first export");
    let second = to_pdf(&text, &a4_opts(), &mut engine).expect("second export");
    assert_eq!(first, second, "same engine, same input: identical bytes");

    let mut fresh = engine_with_fonts();
    let third = to_pdf(&text, &a4_opts(), &mut fresh).expect("fresh-engine export");
    assert_eq!(first, third, "a fresh engine must not change the bytes");
    assert!(first.starts_with(b"%PDF-"));
}

/// The registration order must not change the pagination: both orders
/// export with the same page count, and each order is internally
/// deterministic. (rmark's FontStack resolves faces by script coverage,
/// so the order does not even change the bytes here; the fixed-order
/// contract keeps the guarantee stable if resolution ever changes.)
#[test]
fn registration_order_does_not_change_the_page_count() {
    let text = "Latin head. 中文正文段落，混排文本。\n";
    let mut sans_first = engine_with_fonts();
    let mut cjk_first = engine_with_fonts_reversed();
    let a = to_pdf(text, &a4_opts(), &mut sans_first).expect("sans-first export");
    let b = to_pdf(text, &a4_opts(), &mut cjk_first).expect("cjk-first export");
    assert!(a.starts_with(b"%PDF-") && b.starts_with(b"%PDF-"));
    assert_eq!(
        pdf_page_count(&a),
        pdf_page_count(&b),
        "the page count must not depend on the registration order"
    );
    let a2 = to_pdf(text, &a4_opts(), &mut sans_first).expect("sans-first repeat");
    let b2 = to_pdf(text, &a4_opts(), &mut cjk_first).expect("cjk-first repeat");
    assert_eq!(a, a2, "same order, same bytes");
    assert_eq!(b, b2, "same order, same bytes");
}
