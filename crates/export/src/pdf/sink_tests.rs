//! Sink-level tests (TDD): hand-built scenes replayed through the ported
//! [`PdfPageSink`] via [`pdf_from_page_scenes`]. A glyph run must land as
//! text with the font embedded, an image brush must embed its RGBA pixels,
//! a gradient must degrade to its first stop (byte-equal to the same scene
//! filled with that solid color), a rounded-rect clip must map onto a
//! krilla clip path (byte-equal to an equivalent kurbo-path clip, and
//! actually clipping), and mis-shaped inputs must error instead of
//! panicking.

use super::*;
use crate::pdf::engine::ExportError;
use imaging::Painter;
use kurbo::{Affine, RoundedRect, Shape};
use peniko::{
    Blob, BrushRef, Color, FontData, Gradient, ImageAlphaType, ImageData, ImageFormat, Style,
};

/// The committed golden font subsets (never system fonts).
fn golden_font(name: &str) -> Vec<u8> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../layout/tests/golden/fonts")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("golden font {}: {e}", path.display()))
}

/// Encode one hand-built scene as a single page of the given pixel size.
fn encode_one_page(scene: imaging::record::Scene, w: f32, h: f32) -> Result<Vec<u8>, ExportError> {
    pdf_from_page_scenes(
        &[PageScene {
            width_px: w,
            height_px: h,
            scene,
        }],
        None,
    )
}

/// The glyph id `ch` maps to in the given font bytes (the same cmap the
/// sink's reverse map explains).
fn glyph_id_for(bytes: &[u8], ch: char) -> u32 {
    let font = swash::FontRef::from_index(bytes, 0).expect("golden font parses");
    let charmap = swash::Charmap::from_font(&font);
    u32::from(charmap.map(u32::from(ch)))
}

/// One glyph run spelling `text` at a fixed position, shaped by hand from
/// the golden font's cmap.
fn glyph_run_scene(font_bytes: &[u8], text: &str, size: f32) -> imaging::record::Scene {
    let font = FontData::new(Blob::new(std::sync::Arc::new(font_bytes.to_vec())), 0);
    let glyphs: Vec<imaging::record::Glyph> = text
        .chars()
        .scan(10.0f32, |x, ch| {
            let g = imaging::record::Glyph {
                id: glyph_id_for(font_bytes, ch),
                x: *x,
                y: 60.0,
            };
            *x += size * 0.6;
            Some(g)
        })
        .collect();
    let mut scene = imaging::record::Scene::default();
    {
        let mut painter = Painter::new(&mut scene);
        painter
            .glyphs(
                &font,
                BrushRef::Solid(Color::from_rgba8(0x10, 0x10, 0x10, 0xFF)),
            )
            .font_size(size)
            .draw(&Style::Fill(peniko::Fill::NonZero), &glyphs);
    }
    scene
}

/// A glyph run encodes as PDF text: the font program embeds (a font file
/// object exists) and a ToUnicode cmap exists, so readers can extract the
/// characters.
#[test]
fn glyph_run_lands_as_text_with_embedded_font() {
    let bytes = golden_font("NotoSans-golden.ttf");
    let scene = glyph_run_scene(&bytes, "ag", 16.0);
    let pdf = encode_one_page(scene, 200.0, 100.0).expect("one-page encode");
    assert!(pdf.starts_with(b"%PDF-"), "PDF header");
    assert!(
        pdf.windows(9).any(|w| w == b"/FontFile"),
        "embedded font program missing"
    );
    assert!(
        pdf.windows(10).any(|w| w == b"/ToUnicode"),
        "ToUnicode cmap missing (no extractable text)"
    );
}

/// An image-brush fill embeds the brush's RGBA pixels as an image XObject.
#[test]
fn image_brush_embeds_rgba() {
    // 1x1 red RGBA pixel, labeled raw (the engine's decoded form).
    let img = ImageData {
        data: Blob::new(std::sync::Arc::new(vec![0xC0u8, 0x20, 0x20, 0xFF])),
        format: ImageFormat::Rgba8,
        alpha_type: ImageAlphaType::Alpha,
        width: 1,
        height: 1,
    };
    let mut scene = imaging::record::Scene::default();
    {
        let mut painter = Painter::new(&mut scene);
        painter.draw_image(&img, Affine::translate((10.0, 20.0)));
    }
    let pdf = encode_one_page(scene, 100.0, 100.0).expect("image page encode");
    assert!(
        pdf.windows(6).any(|w| w == b"/Image"),
        "image XObject missing"
    );
}

/// A gradient-brush fill degrades to its first stop: the bytes are
/// identical to the same scene filled with the first stop's solid color.
#[test]
fn gradient_takes_first_stop() {
    let first = Color::from_rgba8(0xC0, 0x20, 0x20, 0xFF);
    let gradient = Gradient::new_linear((0.0, 0.0), (100.0, 0.0))
        .with_stops([first, Color::from_rgba8(0x20, 0x20, 0xC0, 0xFF)]);
    let mut gradient_scene = imaging::record::Scene::default();
    let mut solid_scene = imaging::record::Scene::default();
    {
        let mut g = Painter::new(&mut gradient_scene);
        g.fill_rect(kurbo::Rect::new(10.0, 10.0, 90.0, 60.0), &gradient);
        let mut s = Painter::new(&mut solid_scene);
        s.fill_rect(kurbo::Rect::new(10.0, 10.0, 90.0, 60.0), first);
    }
    let from_gradient = encode_one_page(gradient_scene, 100.0, 100.0).expect("gradient encode");
    let from_solid = encode_one_page(solid_scene, 100.0, 100.0).expect("solid encode");
    assert_eq!(
        from_gradient, from_solid,
        "a gradient must encode exactly like its first stop's solid color"
    );
}

/// A rounded-rect fill clip maps onto a krilla clip path: it clips for
/// real (the bytes differ from an unclipped fill) and it encodes exactly
/// like the equivalent flattened kurbo-path clip (same krilla path, no
/// special casing).
/// A scene clipping `rect` to `clip` and filling it red.
fn clipped_scene(clip: imaging::ClipRef<'_>, rect: kurbo::Rect) -> imaging::record::Scene {
    let mut scene = imaging::record::Scene::default();
    {
        let mut painter = Painter::new(&mut scene);
        painter.push_clip(clip);
        painter.fill_rect(rect, Color::from_rgba8(0xC0, 0x20, 0x20, 0xFF));
        painter.pop_clip();
    }
    scene
}

/// The same fill with no clip.
fn unclipped_scene(rect: kurbo::Rect) -> imaging::record::Scene {
    let mut scene = imaging::record::Scene::default();
    {
        let mut painter = Painter::new(&mut scene);
        painter.fill_rect(rect, Color::from_rgba8(0xC0, 0x20, 0x20, 0xFF));
    }
    scene
}

#[test]
fn clip_rounded_rect_maps_to_krilla_path() {
    let rect = kurbo::Rect::new(5.0, 5.0, 95.0, 95.0);
    let rounded = RoundedRect::from_rect(rect, 8.0);

    let from_rounded = encode_one_page(
        clipped_scene(imaging::ClipRef::fill(rounded), rect),
        100.0,
        100.0,
    )
    .expect("rounded clip encode");
    let from_kurbo_path = encode_one_page(
        clipped_scene(
            imaging::ClipRef::fill(rounded.to_path(super::TOLERANCE)),
            rect,
        ),
        100.0,
        100.0,
    )
    .expect("kurbo-path clip encode");
    let from_unclipped =
        encode_one_page(unclipped_scene(rect), 100.0, 100.0).expect("unclipped encode");

    assert_eq!(
        from_rounded, from_kurbo_path,
        "the rounded rect must flatten to exactly the kurbo path's clip"
    );
    assert_ne!(
        from_rounded, from_unclipped,
        "the clip must actually reach the surface and clip the fill"
    );

    // The mapping helper answers for the rounded shape directly.
    assert!(
        clip_geometry(imaging::ClipRef::fill(rounded)).is_some(),
        "clip_geometry maps a rounded rect"
    );
}

/// No pages is an error, not an empty file.
#[test]
fn empty_pages_are_an_error() {
    let err = pdf_from_page_scenes(&[], None).expect_err("empty page list must error");
    assert!(
        matches!(err, ExportError::Pdf(ref msg) if msg.contains("no pages")),
        "got {err:?}"
    );
}

/// A non-positive page size errors instead of panicking inside krilla.
#[test]
fn non_positive_page_size_is_an_error() {
    let err = pdf_from_page_scenes(
        &[PageScene {
            width_px: 0.0,
            height_px: 100.0,
            scene: imaging::record::Scene::default(),
        }],
        None,
    )
    .expect_err("zero-width page must error");
    assert!(matches!(err, ExportError::Pdf(_)), "got {err:?}");
}

/// An undecodable image (bytes that match neither the labeled raw layout
/// nor any encoded format) yields a memoized `None` — repeated draws must
/// not panic or re-decode.
#[test]
fn undecodable_image_is_skipped_without_panic() {
    let img = ImageData {
        data: Blob::new(std::sync::Arc::new(b"garbage".to_vec())),
        format: ImageFormat::Rgba8,
        alpha_type: ImageAlphaType::Alpha,
        width: 1,
        height: 1, // length mismatch + sniff failure
    };
    let mut ctx = SinkContext::default();
    assert!(ctx.image(&img).is_none(), "undecodable input is None");
    assert!(
        ctx.image(&img).is_none(),
        "failure is memoized (still None)"
    );
}
