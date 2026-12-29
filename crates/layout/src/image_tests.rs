//! Unit tests of `image.rs` (block image layout, placeholders, intrinsic
//! sizes).

use super::*;
use crate::test_support::golden_engine;
use rmark_parser::{parse_str, ParseOptions};

fn layout_with_sizes_at(text: &str, width: f32, sizes: &[(&str, u32, u32)]) -> DocumentLayout {
    let mut engine = golden_engine();
    for (url, w, h) in sizes {
        engine.set_image_size(url, *w, *h);
    }
    let doc = parse_str(text, &ParseOptions::default());
    engine.layout(&doc, width, Mode::Rendered, &LayoutOptions::default())
}

fn layout_with_sizes(text: &str, sizes: &[(&str, u32, u32)]) -> DocumentLayout {
    layout_with_sizes_at(text, 800.0, sizes)
}

#[test]
fn placeholder_until_intrinsic_size_known() {
    let laid = layout_with_sizes("![a](p.png)\n", &[]);
    let BlockContent::Image(image) = &laid.blocks[0].content else {
        panic!("block image");
    };
    assert_eq!(image.rect.width(), 320.0, "placeholder width");
    assert_eq!(image.rect.height(), 180.0, "placeholder height");

    let laid = layout_with_sizes("![a](p.png)\n", &[("p.png", 640, 480)]);
    let BlockContent::Image(image) = &laid.blocks[0].content else {
        panic!("block image");
    };
    assert_eq!(image.rect.width(), 640.0);
    assert_eq!(image.rect.height(), 480.0);

    // Oversized intrinsic sizes clamp to the content width, keeping ratio.
    let laid = layout_with_sizes("![a](p.png)\n", &[("p.png", 2000, 1000)]);
    let BlockContent::Image(image) = &laid.blocks[0].content else {
        panic!("block image");
    };
    assert!((image.rect.width() - 752.0).abs() < 1.0, "clamped to {}", image.rect.width());
    assert!((image.rect.height() - 376.0).abs() < 1.0, "scaled to {}", image.rect.height());
}

#[test]
fn inline_image_is_an_object_placeholder() {
    let laid = layout_with_sizes("a ![i](u) b\n", &[]);
    let BlockContent::Paragraph(block) = &laid.blocks[0].content else {
        panic!("stays a paragraph");
    };
    let image_cell = block
        .lines
        .iter()
        .flat_map(|line| &line.cells)
        .find(|cell| cell.style.image);
    let cell = image_cell.unwrap_or_else(|| panic!("image cell"));
    assert!(
        cell.advance > 0.0,
        "the placeholder occupies its shaped advance (the font-size box is the renderer's)"
    );
}
