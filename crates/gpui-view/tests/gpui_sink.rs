//! Task 6 TDD: GpuiSink recording half — imaging `PaintSink` -> `PaintCmd`.
//!
//! The sink splits in two halves so the mapping is fully headless-testable:
//! the RECORDING half (this file's subject) translates borrowed imaging
//! draws into owned `PaintCmd`s — clip stack resolved per command, affine
//! transforms baked into geometry, rmark's decoded-pixel image brushes
//! converted without re-decoding, and `font_embolden` turned into the
//! offset double-draw gpui cannot express (appendix D-3). The replay half
//! paints into a Window (Task 7 exercises it).

use std::sync::Arc;

use imaging::kurbo::{Affine, Rect, RoundedRect, Stroke, Vec2};
use imaging::peniko::{self, Brush, Color, ImageData};
use imaging::{Painter, record};
use rmark_gpui_view::gpui_sink::{GpuiSink, PaintCmd};

fn fixture_font() -> peniko::FontData {
    let bytes =
        std::fs::read("../layout/tests/golden/fonts/NotoSans-golden.ttf").expect("golden font");
    peniko::FontData::new(peniko::Blob::new(Arc::new(bytes)), 0)
}

fn bounds(x0: f64, y0: f64, x1: f64, y1: f64) -> gpui::Bounds<gpui::Pixels> {
    gpui::Bounds {
        origin: gpui::point(gpui::px(x0 as f32), gpui::px(y0 as f32)),
        size: gpui::size(gpui::px((x1 - x0) as f32), gpui::px((y1 - y0) as f32)),
    }
}

#[test]
fn rect_fill_becomes_quad_and_rounded_cornors_scale() {
    // Plain rect fill -> one quad, untransformed bounds.
    let mut sink = GpuiSink::new();
    {
        let mut p = Painter::new(&mut sink);
        p.fill_rect(Rect::new(0.0, 0.0, 10.0, 10.0), Color::BLACK);
    }
    let cmds = sink.finish();
    assert_eq!(cmds.len(), 1);
    match &cmds[0] {
        PaintCmd::Quad { bounds: b, radii, .. } => {
            assert_eq!(*b, bounds(0.0, 0.0, 10.0, 10.0));
            assert_eq!(*radii, gpui::Corners::default());
        }
        other => panic!("expected quad, got {other:?}"),
    }

    // Rounded rect under a scale-2 transform: radii scale with the
    // uniform factor (3 -> 6).
    let mut sink = GpuiSink::new();
    {
        let mut p = Painter::new(&mut sink);
        p.fill(
            RoundedRect::new(0.0, 0.0, 10.0, 10.0, 3.0),
            Color::BLACK,
        )
        .transform(Affine::scale(2.0))
        .draw();
    }
    let cmds = sink.finish();
    assert_eq!(cmds.len(), 1);
    match &cmds[0] {
        PaintCmd::Quad { radii, .. } => {
            assert_eq!(f32::from(radii.top_left), 6.0);
            assert_eq!(f32::from(radii.top_right), 6.0);
            assert_eq!(f32::from(radii.bottom_left), 6.0);
            assert_eq!(f32::from(radii.bottom_right), 6.0);
        }
        other => panic!("expected quad, got {other:?}"),
    }
}

#[test]
fn stroke_width_scales_and_clip_stack_intersects() {
    let mut sink = GpuiSink::new();
    {
        let mut p = Painter::new(&mut sink);
        p.stroke(
            Rect::new(0.0, 0.0, 50.0, 50.0),
            &Stroke {
                width: 1.0,
                ..Default::default()
            },
            Color::BLACK,
        )
        .transform(Affine::scale(1.5))
        .draw();
        p.push_fill_clip_transformed(Rect::new(0.0, 0.0, 100.0, 100.0), Affine::IDENTITY);
        p.push_fill_clip_transformed(Rect::new(50.0, 0.0, 150.0, 100.0), Affine::IDENTITY);
        p.fill_rect(Rect::new(0.0, 0.0, 5.0, 5.0), Color::BLACK);
        p.pop_clip();
        p.fill_rect(Rect::new(0.0, 0.0, 5.0, 5.0), Color::BLACK);
        p.pop_clip();
    }
    let cmds = sink.finish();
    assert_eq!(cmds.len(), 3);
    match &cmds[0] {
        PaintCmd::Path { width, .. } => {
            let width = width.expect("stroke cmd carries a width");
            assert!((f32::from(width) - 1.5).abs() < 1e-4, "{}", f32::from(width));
        }
        other => panic!("expected path, got {other:?}"),
    }
    let masks: Vec<_> = cmds[1..]
        .iter()
        .map(|c| match c {
            PaintCmd::Quad { mask, .. } => *mask,
            other => panic!("expected quads, got {other:?}"),
        })
        .collect();
    assert_eq!(masks[0], Some(bounds(50.0, 0.0, 100.0, 100.0)), "A∩B");
    assert_eq!(masks[1], Some(bounds(0.0, 0.0, 100.0, 100.0)), "pop restores A");
}

#[test]
fn glyph_origin_and_size_follow_transform() {
    let font = fixture_font();
    let mut sink = GpuiSink::new();
    {
        let mut p = Painter::new(&mut sink);
        p.glyphs(&font, Color::BLACK)
            .font_size(16.0)
            .transform(Affine::new([2.0, 0.0, 0.0, 2.0, 50.0, 100.0]))
            .draw(
                &peniko::Style::Fill(peniko::Fill::NonZero),
                vec![record::Glyph {
                    id: 42,
                    x: 3.0,
                    y: 0.0,
                }],
            );
    }
    let cmds = sink.finish();
    assert_eq!(cmds.len(), 1);
    match &cmds[0] {
        PaintCmd::Glyph { origin, size, glyph_id, .. } => {
            // Run transform baked per glyph: x' = 2*3 + 50, y' = 100.
            assert_eq!(*glyph_id, 42);
            assert_eq!(f32::from(origin.x), 56.0);
            assert_eq!(f32::from(origin.y), 100.0);
            assert!((f32::from(*size) - 32.0).abs() < 1e-4);
        }
        other => panic!("expected glyph, got {other:?}"),
    }
}

#[test]
fn font_embolden_emits_a_second_offset_glyph() {
    let font = fixture_font();
    // gpui cannot embolden glyph outlines, so the sink replays a non-zero
    // embolden as a second offset draw (appendix D-3; rword is a runtime
    // double-draw in the IR, rmark is a single run with embolden set).
    let mut sink = GpuiSink::new();
    {
        let mut p = Painter::new(&mut sink);
        p.glyphs(&font, Color::BLACK)
            .font_size(16.0)
            .font_embolden(Vec2::new(0.5, 0.0))
            .draw(
                &peniko::Style::Fill(peniko::Fill::NonZero),
                vec![record::Glyph {
                    id: 7,
                    x: 0.0,
                    y: 0.0,
                }],
            );
    }
    let cmds = sink.finish();
    assert_eq!(cmds.len(), 2, "embolden must emit the offset twin");
    match (&cmds[0], &cmds[1]) {
        (
            PaintCmd::Glyph { origin: a, glyph_id: ga, .. },
            PaintCmd::Glyph { origin: b, glyph_id: gb, .. },
        ) => {
            assert_eq!(ga, gb);
            assert_eq!(f32::from(a.x), 0.0);
            assert_eq!(f32::from(b.x), 0.5, "second draw offset by embolden.x");
        }
        other => panic!("expected glyph pair, got {other:?}"),
    }

    // Zero embolden stays a single draw.
    let mut sink = GpuiSink::new();
    {
        let mut p = Painter::new(&mut sink);
        p.glyphs(&font, Color::BLACK)
            .font_size(16.0)
            .draw(
                &peniko::Style::Fill(peniko::Fill::NonZero),
                vec![record::Glyph {
                    id: 7,
                    x: 0.0,
                    y: 0.0,
                }],
            );
    }
    assert_eq!(sink.finish().len(), 1);
}

/// A 1×1 red RGBA8 pixel blob (rmark stores DECODED pixels in the image
/// brush — the sink must not try to decode encoded formats).
fn red_pixel_data() -> ImageData {
    ImageData {
        data: peniko::Blob::new(Arc::new(vec![255u8, 0, 0, 255])),
        format: peniko::ImageFormat::Rgba8,
        alpha_type: peniko::ImageAlphaType::Alpha,
        width: 1,
        height: 1,
    }
}

#[test]
fn image_brush_becomes_render_image_without_decoding() {
    let data = red_pixel_data();
    let brush = Brush::Image(peniko::ImageBrush {
        image: data,
        sampler: Default::default(),
    });
    let mut sink = GpuiSink::new();
    {
        let mut p = Painter::new(&mut sink);
        p.fill_rect(Rect::new(0.0, 0.0, 10.0, 10.0), &brush);
    }
    let cmds = sink.finish();
    assert_eq!(cmds.len(), 1);
    match &cmds[0] {
        PaintCmd::Image { bounds: b, .. } => assert_eq!(*b, bounds(0.0, 0.0, 10.0, 10.0)),
        other => panic!("expected image, got {other:?}"),
    }

    // Same blob bytes again -> one cached RenderImage (Arc identity, no
    // second conversion).
    let mut sink = GpuiSink::new();
    {
        let mut p = Painter::new(&mut sink);
        p.fill_rect(Rect::new(0.0, 0.0, 10.0, 10.0), &brush);
        p.fill_rect(Rect::new(10.0, 0.0, 20.0, 10.0), &brush);
    }
    let cmds = sink.finish();
    assert_eq!(cmds.len(), 2);
    match (&cmds[0], &cmds[1]) {
        (PaintCmd::Image { image: a, .. }, PaintCmd::Image { image: b, .. }) => {
            assert!(Arc::ptr_eq(a, b), "same blob must reuse the RenderImage");
        }
        other => panic!("expected images, got {other:?}"),
    }
}

#[test]
fn groups_and_blur_degrade_once() {
    let mut sink = GpuiSink::new();
    {
        let mut p = Painter::new(&mut sink);
        p.push_group(imaging::GroupRef {
            clip: None,
            mask: None,
            filters: &[],
            composite: Default::default(),
        });
        p.blurred_rounded_rect(imaging::BlurredRoundedRect {
            transform: Affine::IDENTITY,
            rect: Rect::new(0.0, 0.0, 10.0, 10.0),
            color: Color::BLACK,
            radius: 2.0,
            std_dev: 4.0,
            composite: Default::default(),
        });
        p.pop_group();
    }
    assert!(sink.degraded(), "the degradation is surfaced on the sink");
    let cmds = sink.finish();
    assert!(cmds.is_empty(), "groups and shadows are skipped");
}
