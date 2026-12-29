//! Unit tests of `list.rs` (lists, task checkboxes, footnotes).

use super::*;
use crate::test_support::golden_engine;
use rmark_parser::{parse_str, ParseOptions};

fn layout(text: &str) -> DocumentLayout {
    let mut engine = golden_engine();
    let doc = parse_str(text, &ParseOptions::default());
    engine.layout(&doc, 800.0, Mode::Rendered, &LayoutOptions::default())
}

fn marker_text(line: &crate::place::PlacedLine, flat: &FlatText) -> String {
    let start = line.cells.first().map_or(0, |c| c.flat.start);
    let end = line.cells.last().map_or(0, |c| c.flat.end);
    flat.text[start..end].to_string()
}

/// Descend a laid content to its first nested list (items with several
/// children wrap them in a Quote container).
fn walk_min_width(content: &BlockContent) -> f32 {
    match content {
        BlockContent::Paragraph(p) | BlockContent::Heading { text: p, .. } => p.rect.width(),
        BlockContent::List(list) => list
            .items
            .iter()
            .map(|item| walk_min_width(&item.content))
            .fold(f32::INFINITY, f32::min),
        BlockContent::Quote { children, .. } => children
            .iter()
            .map(|c| walk_min_width(&c.content))
            .fold(f32::INFINITY, f32::min),
        _ => f32::INFINITY,
    }
}

fn descend_to_list(content: &BlockContent) -> Option<&ListLayout> {
    match content {
        BlockContent::List(list) => Some(list),
        BlockContent::Quote { children, .. } => {
            children.iter().find_map(|c| descend_to_list(&c.content))
        }
        _ => None,
    }
}

#[test]
fn nested_list_indents_and_numbers() {
    let mut engine = golden_engine();
    let doc = parse_str("- a\n  - b\n\n1. x\n2. y\n", &ParseOptions::default());
    let laid = engine.layout(&doc, 800.0, Mode::Rendered, &LayoutOptions::default());
    let BlockContent::List(outer) = &laid.blocks[0].content else {
        panic!("block 0 is the unordered list");
    };
    assert_eq!(outer.depth, 0);
    assert_eq!(outer.markers.len(), 1);
    assert_eq!(marker_text(&outer.markers[0], &outer.marker_flat), "•");
    let nested = descend_to_list(&outer.items[0].content);
    let nested = nested.expect("the item holds a nested list");
    assert_eq!(nested.depth, 1);
    assert_eq!(marker_text(&nested.markers[0], &nested.marker_flat), "◦");

    let BlockContent::List(ordered) = &laid.blocks[1].content else {
        panic!("block 1 is the ordered list");
    };
    assert_eq!(ordered.markers.len(), 2);
    assert_eq!(marker_text(&ordered.markers[0], &ordered.marker_flat), "1.");
    assert_eq!(marker_text(&ordered.markers[1], &ordered.marker_flat), "2.");
}

#[test]
fn task_items_get_checkboxes_instead_of_markers() {
    let laid = layout("- [ ] a\n- [x] b\n");
    let BlockContent::List(list) = &laid.blocks[0].content else {
        panic!("list");
    };
    assert_eq!(list.checkboxes.len(), 2);
    assert!(list.markers.is_empty(), "task items draw no markers");
    for box_rect in list.checkboxes.iter().flatten() {
        assert_eq!(box_rect.width(), 16.0, "checkbox_size from the theme");
    }
    // The checked state survives: [ ] false, [x] true.
    assert_eq!(list.checkbox_checked, [false, true], "[x] must be checked");
}

#[test]
fn loose_list_gaps_items_more_than_tight() {
    let tight = layout("- a\n- b\n");
    let loose = layout("- a\n\n- b\n");
    let BlockContent::List(t) = &tight.blocks[0].content else {
        panic!("tight list");
    };
    let BlockContent::List(l) = &loose.blocks[0].content else {
        panic!("loose list");
    };
    let tight_gap = t.items[1].rect.y0 - t.items[0].rect.y1;
    let loose_gap = l.items[1].rect.y0 - l.items[0].rect.y1;
    assert!(
        loose_gap > tight_gap,
        "loose {loose_gap} must gap more than tight {tight_gap}"
    );
}

#[test]
fn deep_nesting_keeps_positive_width() {
    let mut text = String::new();
    for depth in 0..20 {
        text.push_str(&"  ".repeat(depth));
        text.push_str("- level\n");
    }
    let laid = layout(&text);
    let mut inner = laid.blocks[0].rect;
    let mut cursor = &laid.blocks[0].content;
    for _ in 0..20 {
        let BlockContent::List(list) = cursor else {
            panic!("nested list chain");
        };
        let Some(item) = list.items.first() else {
            panic!("item");
        };
        // Every laid text inside must keep a positive width floor.
        let min_width = walk_min_width(&item.content);
        assert!(min_width >= 50.0, "width bottomed out below 50 px: {min_width}");
        cursor = match &item.content {
            BlockContent::Quote { children, .. } => {
                &children.iter().find(|c| matches!(c.content, BlockContent::List(_))).expect("nested list").content
            }
            other => other,
        };
        let _ = inner;
    }
}

#[test]
fn footnote_def_has_number_and_backref() {
    let laid = layout("a[^1]\n\n[^1]: note\n");
    let footnote = laid
        .blocks
        .iter()
        .find(|b| matches!(b.content, BlockContent::Footnote { .. }))
        .unwrap_or_else(|| panic!("footnote def block"));
    let BlockContent::Footnote {
        number, backref, ..
    } = &footnote.content
    else {
        panic!("footnote");
    };
    assert_eq!(*number, 1);
    assert_eq!(
        *backref,
        Some(1),
        "backref points at the reference's source offset"
    );
}
