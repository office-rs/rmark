//! Unit tests of `progressive.rs` — viewport-first layout, stepping, and
//! the geometry API on partially laid documents.

use super::*;
use crate::test_support::golden_engine;
use rmark_corpus as corpus;
use rmark_parser::{parse_str, ParseOptions};

fn engine_and_doc(text: &str) -> (crate::LayoutEngine, rmark_doc::Document) {
    let mut engine = golden_engine();
    let doc = parse_str(text, &ParseOptions::default());
    (engine, doc)
}

#[test]
fn viewport_first_leaves_a_pending_tail() {
    let text = corpus::large_markdown(2000);
    let (mut engine, doc) = engine_and_doc(&text);
    let mut layout =
        engine.layout_viewport(&doc, 800.0, Mode::Rendered, &LayoutOptions::default(), 0.0..600.0);
    assert!(
        layout.laid < doc.blocks().len(),
        "the viewport lays a prefix, not everything"
    );
    assert!(layout.pending);
    let mut steps = 0;
    while engine.layout_step(&mut layout, &doc, 800.0, &LayoutOptions::default(), 32) {
        steps += 1;
        assert!(steps < 500, "stepping must terminate");
    }
    assert_eq!(layout.laid, doc.blocks().len());
    assert!(!layout.pending);
}

#[test]
fn progressive_result_equals_full_layout() {
    let text = corpus::large_markdown(120);
    let (mut engine, doc) = engine_and_doc(&text);
    let full = engine.layout(&doc, 800.0, Mode::Rendered, &LayoutOptions::default());
    let mut progressive =
        engine.layout_viewport(&doc, 800.0, Mode::Rendered, &LayoutOptions::default(), 0.0..300.0);
    while engine.layout_step(&mut progressive, &doc, 800.0, &LayoutOptions::default(), 8) {}
    assert_eq!(progressive, full, "stepped layout must equal the full one");
}

#[test]
fn visible_source_range_covers_intersecting_blocks() {
    let text = corpus::large_markdown(100);
    let (mut engine, doc) = engine_and_doc(&text);
    let mut layout =
        engine.layout_viewport(&doc, 800.0, Mode::Rendered, &LayoutOptions::default(), 0.0..600.0);
    let range = layout.visible_source_range(0.0..600.0);
    assert!(!range.is_empty());
    assert_eq!(range.start, 0);
    while engine.layout_step(&mut layout, &doc, 800.0, &LayoutOptions::default(), 32) {}
    // The band just above the bottom padding overlaps the last block.
    let total = layout.total_height;
    let tail = layout.visible_source_range((total - 30.0)..(total - 2.0));
    let last_block = layout.blocks.last().unwrap();
    assert!(
        tail.end >= last_block.span.end - 1,
        "the visible range at the bottom reaches the last block's span"
    );
    let _ = doc;
}

#[test]
fn y_of_source_scrolls_to_block_top() {
    let (mut engine, doc) = engine_and_doc("# T\n\npara");
    let layout = engine.layout(&doc, 800.0, Mode::Rendered, &LayoutOptions::default());
    // Offset 2 is the T inside the heading (offset 5 is the paragraph).
    let y = layout.y_of_source(2).expect("offset 2 is the heading");
    assert_eq!(
        y,
        layout.blocks[0].rect.y0,
        "y_of_source lands on the heading block's top"
    );
    assert!(layout.rect_of(2).is_some());
}

#[test]
fn estimate_is_monotone_and_close() {
    let text = corpus::large_markdown(2000);
    let (mut engine, doc) = engine_and_doc(&text);
    let mut layout =
        engine.layout_viewport(&doc, 800.0, Mode::Rendered, &LayoutOptions::default(), 0.0..600.0);
    let first_estimate = layout.estimate_total_height();
    assert!(first_estimate > 0.0);
    // Half way: the estimate stays within ±50% of the eventual TRUE height
    // (captured after the loop completes).
    let mut steps = 0;
    let mut half_way_estimate = None;
    while engine.layout_step(&mut layout, &doc, 800.0, &LayoutOptions::default(), 32) {
        steps += 1;
        let estimate = layout.estimate_total_height();
        assert!(
            estimate >= first_estimate - 1.0,
            "the estimate may only grow (monotone)"
        );
        if steps == 30 {
            half_way_estimate = Some(estimate);
        }
    }
    let truth = layout.total_height;
    let estimate = half_way_estimate.expect("more than 30 steps in 2000 blocks");
    assert!(
        estimate > truth * 0.5 && estimate < truth * 1.5,
        "half-way estimate {estimate} outside ±50% of the true {truth}"
    );
    assert_eq!(layout.estimate_total_height(), layout.total_height);
}

#[test]
fn hit_test_alias_agrees_with_trait() {
    let (mut engine, doc) = engine_and_doc("# T\n\npara text");
    let layout = engine.layout(&doc, 800.0, Mode::Rendered, &LayoutOptions::default());
    let rect = layout.rect_of(5).expect("heading rect");
    let via_alias = layout.hit_test(rect.x0 + 2.0, rect.y0 + rect.height() / 2.0);
    let via_trait = crate::text_block::HitTest::hit(&layout, rect.x0 + 2.0, rect.y0 + rect.height() / 2.0);
    assert_eq!(via_alias, via_trait);
}
