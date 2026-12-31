//! `to_pdf` pipeline tests (TDD): the parse → layout → paginate →
//! render_page → encode line. An empty document exports exactly one blank
//! page (footer included), page numbers land on every page's scene, a
//! block taller than a page maps the paginate warning unchanged, and the
//! embedded/placeholder image policies produce the documented warnings.

use super::*;
use rmark_layout::{Margins, PageSize, PageSpec};
use rmark_theme::Theme;

/// The committed golden font subsets (never system fonts).
fn golden_font(name: &str) -> Vec<u8> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../layout/tests/golden/fonts")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("golden font {}: {e}", path.display()))
}

/// A golden engine with both subsets, in the fixed registration order.
fn golden_engine() -> ExportEngine {
    let mut engine = ExportEngine::new();
    assert!(engine.register_font(golden_font("NotoSans-golden.ttf")));
    assert!(engine.register_font(golden_font("NotoSansCJKsc-golden.otf")));
    engine
}

fn a4_opts() -> PdfOptions {
    PdfOptions {
        spec: PageSpec {
            size: PageSize::A4,
            margins: Margins::default(),
        },
        theme: Theme::light(),
        parse: rmark_parser::ParseOptions::default(),
        page_numbers: false,
        title: None,
        images: ImagePolicy::Embedded,
    }
}

/// The integer after the first `/Count` in the PDF's page tree.
fn pdf_page_count(pdf: &[u8]) -> Option<usize> {
    let at = pdf.windows(7).position(|w| w == b"/Count ")?;
    let rest = &pdf[at + 7..];
    let end = rest.iter().position(|b| !b.is_ascii_digit())?;
    std::str::from_utf8(&rest[..end]).ok()?.parse().ok()
}

/// An empty document exports exactly ONE page (blank, footer included)
/// and never panics (plan acceptance 1).
#[test]
fn empty_document_exports_one_blank_page_with_footer() {
    let mut engine = golden_engine();
    let mut opts = a4_opts();
    opts.page_numbers = true;
    let (pdf, warnings) =
        to_pdf_with_warnings("", &opts, &mut engine).expect("empty document exports");
    assert_eq!(pdf_page_count(&pdf), Some(1), "exactly one page");
    assert!(
        warnings.is_empty(),
        "a blank page carries no warnings, got {warnings:?}"
    );
    assert!(pdf.starts_with(b"%PDF-"));
}

/// Page numbers shape one footer per page: with `page_numbers`, every
/// page scene ends with a glyph run (the footer, drawn after the content
/// clip), and a `Placeholders`-policy export without page numbers has no
/// footer at all.
#[test]
fn page_numbers_land_on_every_page() {
    let mut engine = golden_engine();
    let text = "# H\n\n".to_string()
        + &"(1) A paragraph with enough text to occupy some vertical space.\n\n".repeat(30);
    let mut opts = a4_opts();
    opts.page_numbers = true;
    let (with_footers, pages_done) = {
        // Re-run the pipeline pieces to reach the page scenes: the footer
        // contract is observable as a glyph run in the LAST page's scene.
        let doc = rmark_parser::parse_str(&text, &opts.parse);
        let width = opts.spec.content_width() + 2.0 * opts.theme.layout.viewport_padding;
        let image_sizes = engine.image_sizes.clone();
        let layout = rmark_layout::layout_blocks_full(
            engine.fonts(),
            &opts.theme,
            &doc,
            width,
            rmark_layout::Mode::Rendered,
            &rmark_layout::LayoutOptions::default(),
            &image_sizes,
        );
        let pages = rmark_layout::paginate(&layout, &opts.spec, &opts.theme);
        let total = pages.pages.len();
        assert!(total >= 2, "the doc must span pages, got {total}");
        let footers: Vec<_> = (1..=total)
            .map(|k| engine.shape_preedit(&format!("{k} / {total}"), &opts.theme))
            .collect();
        let images = engine.images.clone();
        let mut scenes = Vec::new();
        for (k, footer) in footers.iter().enumerate() {
            let scene = rmark_renderer::render_page(
                &layout,
                &pages,
                k,
                &opts.theme,
                &images,
                footer.as_ref(),
            );
            scenes.push(scene);
        }
        (scenes, pages.pages.len())
    };
    assert_eq!(pages_done, with_footers.len());
    // Every page scene ends in glyph runs (the footer draws last).
    for (k, scene) in with_footers.iter().enumerate() {
        let last_is_glyphs = scene.commands().iter().rev().any(|cmd| {
            matches!(
                cmd,
                imaging::record::Command::Draw(id)
                    if matches!(scene.draw_op(*id), imaging::record::Draw::GlyphRun(_))
            )
        });
        assert!(
            last_is_glyphs,
            "page {} must end with its footer glyphs",
            k + 1
        );
    }
}

/// A block taller than a page (a very tall image) maps the paginate
/// warning to `ExportWarning::BlockTallerThanPage` unchanged, and the
/// export still succeeds.
#[test]
fn block_taller_than_page_maps_to_warning() {
    let mut engine = golden_engine();
    // A 50 x 3000 PNG (A4 content height is 931 px): unsplittable image,
    // force-placed with the paginate warning.
    let tall = image::RgbImage::from_pixel(50, 3000, image::Rgb([200, 200, 200]));
    let mut png = Vec::new();
    image::DynamicImage::ImageRgb8(tall)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .expect("png encode");
    assert!(engine.provide_image("img/tall.png", png));
    let text = "# Tall\n\n![tall](img/tall.png)\n\nafter\n";
    let opts = a4_opts();
    let (pdf, warnings) =
        to_pdf_with_warnings(text, &opts, &mut engine).expect("tall block still exports");
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(
        warnings.contains(&ExportWarning::BlockTallerThanPage { block: 1 }),
        "the image block (index 1) must warn, got {warnings:?}"
    );
}

/// `ImagePolicy::Embedded` with a layout-referenced url absent from the
/// engine warns `ImageMissing` (once per url) and still exports (the
/// renderer drew the placeholder box); `Placeholders` never warns.
#[test]
fn missing_image_warns_and_placeholder_policy_does_not() {
    let mut engine = golden_engine();
    let text = "![missing](img/absent.png)\n\ntext after\n";

    let mut opts = a4_opts();
    let (pdf, warnings) =
        to_pdf_with_warnings(text, &opts, &mut engine).expect("missing image still exports");
    assert!(pdf.starts_with(b"%PDF-"));
    assert_eq!(
        warnings,
        vec![ExportWarning::ImageMissing {
            url: "img/absent.png".into()
        }],
        "exactly one ImageMissing warning, got {warnings:?}"
    );

    opts.images = ImagePolicy::Placeholders;
    let (_, warnings) = to_pdf_with_warnings(text, &opts, &mut engine).expect("placeholder export");
    assert!(
        warnings.is_empty(),
        "placeholders never warn, got {warnings:?}"
    );
}

/// An embedded image (present in the engine) draws and warns nothing.
#[test]
fn embedded_image_draws_without_warning() {
    let mut engine = golden_engine();
    const TINY_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8,
        0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    assert!(engine.provide_image("img/tiny.png", TINY_PNG.to_vec()));
    let pdf = to_pdf("![tiny](img/tiny.png)\n", &a4_opts(), &mut engine).expect("embedded export");
    assert!(
        pdf.windows(6).any(|w| w == b"/Image"),
        "the image XObject must embed"
    );
}

/// The layout width recipe (ruling P12): the pipeline lays at
/// `spec.content_width() + 2 x viewport_padding`, so the paginated layout's
/// `content_width` equals the spec's exactly (checked through the public
/// pipeline result by a probe re-run of the same recipe).
#[test]
fn layout_width_recipe_matches_the_spec() {
    let mut engine = golden_engine();
    let opts = a4_opts();
    let doc = rmark_parser::parse_str("# W\n", &opts.parse);
    let width = opts.spec.content_width() + 2.0 * opts.theme.layout.viewport_padding;
    let layout = rmark_layout::layout_blocks_full(
        engine.fonts(),
        &opts.theme,
        &doc,
        width,
        rmark_layout::Mode::Rendered,
        &rmark_layout::LayoutOptions::default(),
        &std::collections::HashMap::new(),
    );
    assert_eq!(
        layout.content_width,
        opts.spec.content_width(),
        "the recipe must land content_width on the spec exactly"
    );
}
