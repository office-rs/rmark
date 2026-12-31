//! ExportEngine unit tests (TDD): an engine with no fonts refuses to
//! export (`NoFonts`), duplicate registrations dedupe by FNV-1a 64
//! fingerprint, and `provide_image` decodes PNG bytes into RGBA8 pixel
//! data (rejecting garbage and empty urls).

use super::*;
use crate::pdf::sink::PageScene;
use rmark_layout::{Margins, PageSize, PageSpec};

/// The committed golden font subsets (never system fonts).
fn golden_font(name: &str) -> Vec<u8> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../layout/tests/golden/fonts")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("golden font {}: {e}", path.display()))
}

fn a4() -> PdfOptions {
    PdfOptions {
        spec: PageSpec {
            size: PageSize::A4,
            margins: Margins::default(),
        },
        theme: rmark_theme::Theme::light(),
        parse: rmark_parser::ParseOptions::default(),
        page_numbers: false,
        title: None,
        images: ImagePolicy::Embedded,
    }
}

/// An engine that never saw a font cannot export: `NoFonts` before any
/// layout work.
#[test]
fn no_fonts_is_an_error() {
    let mut engine = ExportEngine::new();
    let err = to_pdf("hello", &a4(), &mut engine).expect_err("no fonts must error");
    assert_eq!(err, ExportError::NoFonts, "got {err:?}");
}

/// Registering byte-identical font data twice dedupes by fingerprint: the
/// family list does not grow, and the second call is an idempotent
/// success (no duplicate face reshapes anything).
#[test]
fn register_font_dedupes_by_fingerprint() {
    let mut engine = ExportEngine::new();
    let bytes = golden_font("NotoSans-golden.ttf");
    assert!(engine.register_font(bytes.clone()), "first registration");
    let families_after_one = engine.registered_families();
    assert!(
        !families_after_one.is_empty(),
        "the golden subset registers a family"
    );
    assert!(
        engine.register_font(bytes),
        "a duplicate registration is an idempotent success"
    );
    assert_eq!(
        engine.registered_families(),
        families_after_one,
        "the duplicate must not add a family"
    );
    // A distinct font grows the registry again.
    let cjk = golden_font("NotoSansCJKsc-golden.otf");
    assert!(engine.register_font(cjk), "the CJK subset registers");
    assert!(
        engine.registered_families().len() > families_after_one.len(),
        "a distinct font adds a family"
    );
}

/// `provide_image` decodes PNG bytes to RGBA8 pixels and registers the
/// intrinsic size; garbage bytes and empty urls are rejected with
/// `false`; a duplicate url replaces the stored image.
#[test]
fn provide_image_decodes_png() {
    // Minimal valid 1x1 red RGBA PNG (rword's TINY_PNG fixture bytes).
    const TINY_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8,
        0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let mut engine = ExportEngine::new();
    assert!(engine.provide_image("img/tiny.png", TINY_PNG.to_vec()));
    let img = engine
        .images
        .get("img/tiny.png")
        .expect("decoded image stored");
    assert_eq!(
        (img.width, img.height),
        (1, 1),
        "intrinsic size from the PNG"
    );
    assert_eq!(
        engine.image_sizes.get("img/tiny.png"),
        Some(&(1, 1)),
        "layout size registered"
    );
    assert_eq!(img.data.as_ref().len(), 4, "one RGBA sample");
    assert_eq!(img.format, peniko::ImageFormat::Rgba8);

    // Garbage is rejected.
    assert!(!engine.provide_image("img/bad.png", b"garbage".to_vec()));
    assert!(!engine.images.contains_key("img/bad.png"));
    // An empty url is rejected.
    assert!(!engine.provide_image("", TINY_PNG.to_vec()));
    // A duplicate url replaces.
    assert!(engine.provide_image("img/tiny.png", TINY_PNG.to_vec()));
    assert_eq!(engine.images.len(), 1, "replace, not accumulate");
}

/// Metadata carries the title when given (and never any date): the
/// exported bytes contain the /Title entry.
#[test]
fn title_metadata_lands_in_bytes() {
    let mut engine = ExportEngine::new();
    assert!(engine.register_font(golden_font("NotoSans-golden.ttf")));
    let mut opts = a4();
    opts.title = Some("My Document".into());
    let pdf = to_pdf("hello", &opts, &mut engine).expect("title export");
    assert!(
        pdf.windows(6).any(|w| w == b"/Title"),
        "the /Title metadata entry must be present"
    );
}

/// `pdf_from_page_scenes` is reachable from the engine side too: an
/// engine-shaped one-page encode produces a valid PDF (the driver the
/// pipeline hands its page scenes to).
#[test]
fn page_scene_driver_encodes_a_valid_pdf() {
    let pages = [PageScene {
        width_px: 794.0,
        height_px: 1123.0,
        scene: imaging::record::Scene::default(),
    }];
    let pdf =
        crate::pdf::sink::pdf_from_page_scenes(&pages, Some("t")).expect("blank page encodes");
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(pdf.windows(6).any(|w| w == b"/Count"), "page tree present");
}
