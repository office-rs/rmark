//! Unit tests of `text_block.rs` — width respect, hit/rect round trips,
//! char-boundary snapping.

use super::*;
use crate::test_support::golden_engine;
use crate::types::RunStyle;
use rmark_doc::{Alignment, Inline, Node};
use std::ops::Range;

fn text_node(t: &str, span: Range<usize>) -> Node<Inline> {
    Node {
        kind: Inline::Text {
            text: t.to_string(),
        },
        span,
    }
}

fn layout_hello_world(width: f32) -> (TextBlock, crate::LayoutEngine) {
    let mut engine = golden_engine();
    let theme = rmark_theme::Theme::light();
    let inlines = vec![text_node(&"hello world ".repeat(20), 0..240)];
    let block = TextBlock::layout(
        engine.fonts(),
        &theme,
        &inlines,
        RunStyle::body(theme.sizes.base),
        width,
        0.0,
        0.0,
        Alignment::None,
    );
    (block, engine)
}

#[test]
fn respects_width_and_map_round_trip() {
    let (block, _engine) = layout_hello_world(300.0);
    assert!(block.lines.len() > 1, "240 chars at 300 px must wrap");
    for line in &block.lines {
        assert!(
            line.rect.width() <= 300.0,
            "line rect {} exceeds width 300",
            line.rect.width()
        );
    }
    // Every cell: rect_of(source_of(cell start)) center hit lands back in
    // the same cell's source range.
    for line in &block.lines {
        for cell in &line.cells {
            let source = block.flat.source_of(cell.flat.start);
            let Some(rect) = block.rect_of(source) else {
                panic!("rect_of({source}) is None");
            };
            let hit_offset = block
                .hit(rect.x0 + rect.width() / 2.0, rect.y0 + rect.height() / 2.0)
                .unwrap_or_else(|| panic!("hit at cell midpoint missed"));
            let cell_source_end = block.flat.source_of(cell.flat.end);
            assert!(
                hit_offset >= source && hit_offset <= cell_source_end,
                "hit {hit_offset} outside the cell's source {source}..{cell_source_end}"
            );
        }
    }
}

#[test]
fn non_boundary_offset_snaps_to_char_start() {
    let mut engine = golden_engine();
    let theme = rmark_theme::Theme::light();
    let inlines = vec![text_node("中文", 0..6)];
    let block = TextBlock::layout(
        engine.fonts(),
        &theme,
        &inlines,
        RunStyle::body(theme.sizes.base),
        300.0,
        0.0,
        0.0,
        Alignment::None,
    );
    // Offset 1 sits inside 中 (a 3-byte char): rect_of snaps to its start.
    let at_zero = block.rect_of(0);
    let at_one = block.rect_of(1);
    assert_eq!(at_one, at_zero, "intra-char offset must snap to char start");
}

#[test]
fn empty_inlines_give_one_empty_line() {
    let mut engine = golden_engine();
    let theme = rmark_theme::Theme::light();
    let block = TextBlock::layout(
        engine.fonts(),
        &theme,
        &[],
        RunStyle::body(theme.sizes.base),
        300.0,
        0.0,
        0.0,
        Alignment::None,
    );
    assert_eq!(block.lines.len(), 1);
    assert!(block.lines[0].runs.is_empty());
    assert!(block.rect.height() > 0.0, "an empty line still takes height");
    let _ = &mut engine;
}

#[test]
fn alignment_none_starts_at_x0() {
    let (block, _) = layout_hello_world(300.0);
    assert!(
        (block.lines[0].cells[0].x - block.rect.x0).abs() < 0.01,
        "default alignment starts at x0"
    );
}

#[test]
fn line_rects_cover_intersecting_cells() {
    let (block, _) = layout_hello_world(300.0);
    // The whole source range: every line contributes a rect.
    let rects = block.line_rects(&(0..240));
    assert!(!rects.is_empty());
    // A range past the text yields nothing.
    assert!(block.line_rects(&(1000..1100)).is_empty());
}
