//! Plan G Task 1 spike probe: is krilla 0.8 output byte-deterministic?
//! Builds two full krilla Documents (each one page with a filled rectangle
//! and a text run, glyphs from the committed NotoSans golden subset) and
//! asserts byte equality. `#[ignore]` — run explicitly with
//! `cargo test -p rmark-export -- --ignored`.

use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Size};
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, Paint};
use krilla::text::{Font as KrillaFont, GlyphId, KrillaGlyph};
use krilla::{Document, SerializeSettings};

/// One 200x100 pt page: filled rectangle + a two-glyph run (glyph id 0,
/// always present in any font, is enough for a determinism probe), encoded
/// to final PDF bytes.
fn probe_document() -> Vec<u8> {
    let font_bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../layout/tests/golden/fonts/NotoSans-golden.ttf"
    ))
    .expect("golden NotoSans subset is committed next to rmark-layout");
    let font = KrillaFont::new(font_bytes.into(), 0).expect("krilla reads the golden subset");

    let mut doc = Document::new_with(SerializeSettings::default());
    let size = Size::from_wh(200.0, 100.0).expect("positive page size");
    let mut kp = doc.start_page_with(PageSettings::new(size));
    let mut surface = kp.surface();

    let paint: Paint = rgb::Color::new(0x40, 0x80, 0xC0).into();
    surface.set_fill(Some(Fill {
        paint,
        opacity: NormalizedF32::ONE,
        rule: FillRule::NonZero,
    }));
    let mut pb = PathBuilder::new();
    pb.move_to(20.0, 20.0);
    pb.line_to(180.0, 20.0);
    pb.line_to(180.0, 60.0);
    pb.line_to(20.0, 60.0);
    pb.close();
    let rect = pb.finish().expect("rect path has verbs");
    surface.draw_path(&rect);

    let text = "gg";
    let glyphs = [
        KrillaGlyph::new(GlyphId::new(0), 0.5, 0.0, 0.0, 0.0, 0..1, None),
        KrillaGlyph::new(GlyphId::new(0), 0.5, 0.0, 0.0, 0.0, 1..2, None),
    ];
    surface.set_fill(Some(Fill {
        paint: rgb::Color::new(0x10, 0x10, 0x10).into(),
        opacity: NormalizedF32::ONE,
        rule: FillRule::NonZero,
    }));
    surface.draw_glyphs(Point::from_xy(30.0, 80.0), &glyphs, font, text, 12.0, false);

    surface.finish();
    kp.finish();
    doc.finish().expect("krilla encodes the spike page")
}

#[test]
#[ignore = "Plan G Task 1 spike probe: two full krilla encodes, byte equality"]
fn krilla_output_is_byte_deterministic() {
    let a = probe_document();
    let b = probe_document();
    assert!(!a.is_empty(), "krilla produced an empty PDF");
    assert!(a.starts_with(b"%PDF"), "output is not a PDF header");
    assert_eq!(a, b, "krilla 0.8 output differs between identical encodes");
}
