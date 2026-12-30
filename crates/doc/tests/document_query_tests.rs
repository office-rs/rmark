//! Integration tests of the Plan E document queries over real documents
//! produced by `rmark_parser::parse_str`. These live under `tests/`, not
//! as unit tests: a crate's own test build compiles `rmark_doc`
//! separately from the copy `rmark-parser` links, so only an integration
//! test (one linked `rmark_doc`) can compare parsed-tree types with this
//! crate's API. The pure `prefix.rs` functions are covered by the
//! unit tests in `src/prefix_tests.rs`.

use rmark_doc::{adjacent_list_marker, Alignment, Block, Inline, ListMarker};
use rmark_parser::ParseOptions;

#[test]
fn inline_path_and_text_node() {
    let doc = rmark_parser::parse_str("a **b *c*** d", &ParseOptions::default());
    // offset 7 sits on the "c" (span 7..8) inside Emphasis inside Strong
    let path = doc.inline_path_at(7);
    assert_eq!(path.len(), 3);
    assert!(matches!(path[0].kind, Inline::Strong(_)));
    assert_eq!(path[0].span, 2..11);
    assert!(matches!(path[1].kind, Inline::Emphasis(_)));
    assert_eq!(path[1].span, 6..9);
    assert!(matches!(path[2].kind, Inline::Text { .. }));
    assert_eq!(path[2].span, 7..8);
    let leaf = doc.text_node_at(7).unwrap();
    assert!(matches!(leaf.kind, Inline::Text { .. }));

    // plain text: the path is the single Text node
    let path = doc.inline_path_at(0);
    assert_eq!(path.len(), 1);
    assert!(matches!(path[0].kind, Inline::Text { .. }));
    assert!(doc.text_node_at(0).is_some());

    // offset on the opening `**`: only Strong itself contains it, so the
    // path ends there — no deeper node, no text leaf
    let path = doc.inline_path_at(2);
    assert_eq!(path.len(), 1);
    assert!(matches!(path[0].kind, Inline::Strong(_)));
    assert!(doc.text_node_at(2).is_none());

    // outside any inline: nothing at all
    assert!(doc.inline_path_at(99).is_empty());
    assert!(doc.text_node_at(99).is_none());
}

#[test]
fn list_context_depth_marker_tight() {
    let doc = rmark_parser::parse_str("- a\n  - b\n", &ParseOptions::default());
    // offset 8 is the "b" of the nested item (inner item span 6..9)
    let ctx = doc.list_context_at(8).unwrap();
    assert_eq!(ctx.depth, 1);
    // the owned list is the innermost list containing the item
    assert_eq!(ctx.list.span, 6..9);
    // the marker comes from the owned list (the input uses `-` bullets)
    assert_eq!(ctx.marker, ListMarker::Unordered('-'));
    assert!(ctx.tight);
    assert_eq!(ctx.item.span, 6..9);
    assert_eq!(ctx.item_first_line, 6..9);

    // the outer item: directly in the top-level list
    let ctx = doc.list_context_at(2).unwrap();
    assert_eq!(ctx.depth, 0);
    assert_eq!(ctx.list.span, 0..9);
    assert_eq!(ctx.item.span, 0..9);
    assert_eq!(ctx.item_first_line, 0..3);
    assert!(ctx.tight);

    // a blank line between items makes the list loose
    let doc = rmark_parser::parse_str("- x\n\n- y", &ParseOptions::default());
    let ctx = doc.list_context_at(7).unwrap();
    assert!(!ctx.tight);
    assert_eq!(ctx.depth, 0);
    assert_eq!(ctx.item_first_line, 5..8);

    // no list at all → no context
    let doc = rmark_parser::parse_str("plain\n", &ParseOptions::default());
    assert!(doc.list_context_at(0).is_none());
}

#[test]
fn table_cell_ref_and_adjacent_list_marker() {
    let doc = rmark_parser::parse_str(
        "| h1 | h2 |\n|---|---|\n| a | b |\n| c | d |\n",
        &ParseOptions::default(),
    );
    // head cell "h1": row 0 with is_head, col 0
    let cell = doc.table_cell_at(2).unwrap();
    assert!(cell.is_head);
    assert_eq!(cell.row, 0);
    assert_eq!(cell.col, 0);
    assert_eq!(cell.cell.span, 1..5);
    assert_eq!(cell.row_count, 3);
    assert_eq!(cell.col_count, 2);
    assert_eq!(cell.alignments, &[Alignment::None, Alignment::None]);

    // body row 0 (the table's second row), col 0: the "a"
    let cell = doc.table_cell_at(24).unwrap();
    assert!(!cell.is_head);
    assert_eq!(cell.row, 0);
    assert_eq!(cell.col, 0);

    // body row 1, col 1: the "d"
    let cell = doc.table_cell_at(38).unwrap();
    assert!(!cell.is_head);
    assert_eq!(cell.row, 1);
    assert_eq!(cell.col, 1);
    assert_eq!(cell.cell.span, 37..40);

    // no cell owns the offsets between the pipes / outside the table
    assert!(doc.table_cell_at(11).is_none());
    let plain = rmark_parser::parse_str("text\n", &ParseOptions::default());
    assert!(plain.table_cell_at(0).is_none());

    // "- x\n\n- y" is ONE loose top-level list; from the second item the
    // adjacent marker is the owning list's own marker
    let doc = rmark_parser::parse_str("- x\n\n- y", &ParseOptions::default());
    assert_eq!(
        adjacent_list_marker(&doc, 7),
        Some(ListMarker::Unordered('-'))
    );
    // a paragraph right before a list borrows the list's marker ...
    let doc = rmark_parser::parse_str("para\n\n- item", &ParseOptions::default());
    assert_eq!(
        adjacent_list_marker(&doc, 1),
        Some(ListMarker::Unordered('-'))
    );
    // ... and right after one
    assert_eq!(
        adjacent_list_marker(&doc, 11),
        Some(ListMarker::Unordered('-'))
    );
    // no list in sight
    let doc = rmark_parser::parse_str("hello\n\nworld", &ParseOptions::default());
    assert_eq!(adjacent_list_marker(&doc, 0), None);
}

#[test]
fn block_of_line_maps_lines_to_top_level_blocks() {
    let doc = rmark_parser::parse_str("para\n\n- a\n  - b\n", &ParseOptions::default());
    // line 0 is "para" (span 0..4)
    assert_eq!(doc.block_of_line(0).unwrap().span, 0..4);
    // a whitespace-only line owns no block
    assert!(doc.block_of_line(1).is_none());
    // the nested item's line still belongs to the TOP-level list
    let block = doc.block_of_line(3).unwrap();
    assert!(matches!(block.kind, Block::List { .. }));
    assert_eq!(block.span, 6..15);
    // past the last line
    assert!(doc.block_of_line(4).is_none());
}

#[test]
fn visible_boundaries_of_block_are_sorted_unique_endpoints() {
    let doc = rmark_parser::parse_str("**bold** x", &ParseOptions::default());
    // visible "bold" 2..6 and " x" 8..10: the starts, interior char
    // boundaries and ENDS of both ranges (a caret may rest after the last
    // visible character), sorted and deduplicated.
    assert_eq!(
        doc.visible_boundaries_in_block(3),
        vec![2, 3, 4, 5, 6, 8, 9, 10]
    );
    // the doc-end caret resolves to the last block
    assert_eq!(
        doc.visible_boundaries_in_block(10),
        vec![2, 3, 4, 5, 6, 8, 9, 10]
    );
    // a gap caret (the blank line) belongs to the following block
    let doc = rmark_parser::parse_str("ab\n\ncd", &ParseOptions::default());
    assert_eq!(doc.visible_boundaries_in_block(3), vec![4, 5, 6]);
    // a block without visible text yields its first placeable offset
    let doc = rmark_parser::parse_str("![alt](url)\n\ntext", &ParseOptions::default());
    assert_eq!(doc.visible_boundaries_in_block(0), vec![0]);
}
