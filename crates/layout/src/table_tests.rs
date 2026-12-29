//! Unit tests of `table.rs` (auto column widths, alignment, clamping).

use super::*;
use crate::test_support::golden_engine;
use rmark_doc::Alignment;
use rmark_parser::{parse_str, ParseOptions};

fn layout(text: &str) -> DocumentLayout {
    let mut engine = golden_engine();
    let doc = parse_str(text, &ParseOptions::default());
    engine.layout(&doc, 800.0, Mode::Rendered, &LayoutOptions::default())
}

#[test]
fn columns_fit_available_width() {
    let laid = layout("| a | bb | ccc |\n|:--|:-:|--:|\n| 1 | 22 | 333 |\n");
    let BlockContent::Table(table) = &laid.blocks[0].content else {
        panic!("table");
    };
    let total: f32 = table.columns.iter().map(|c| c.width).sum();
    assert!(
        total <= laid.content_width + 0.5,
        "columns sum {total} exceeds content width {}",
        laid.content_width
    );
    for window in table.columns.windows(2) {
        assert!(window[1].x >= window[0].x, "column x must ascend");
    }
}

#[test]
fn narrow_column_wraps() {
    // One short column, one long: the long cell wraps inside its width.
    let long = "word ".repeat(30);
    let laid = layout(&format!("| s | long |\n|---|------|\n| 1 | {long}|\n"));
    let BlockContent::Table(table) = &laid.blocks[0].content else {
        panic!("table");
    };
    let body = table.rows.last().unwrap();
    let long_cell = &body.cells[1];
    let BlockContent::Paragraph(p) = &long_cell.content else {
        panic!("cell is a paragraph");
    };
    assert!(p.lines.len() > 1, "the long cell must wrap");
}

#[test]
fn alignment_propagates() {
    let laid = layout("|:--|--:|\n|:-:|---:|\n".replace(":--|", ":--|").as_str());
    let _ = laid;
    let laid = layout("| l | r |\n|:--|--:|\n| a | b |\n");
    let BlockContent::Table(table) = &laid.blocks[0].content else {
        panic!("table");
    };
    assert_eq!(table.columns[0].align, Alignment::Left);
    assert_eq!(table.columns[1].align, Alignment::Right);
}

#[test]
fn unbreakable_cell_is_clamped_and_does_not_panic() {
    let long = "x".repeat(300);
    let laid = layout(&format!("| s | long |\n|---|------|\n| 1 | {long} |\n"));
    let BlockContent::Table(table) = &laid.blocks[0].content else {
        panic!("table");
    };
    let avail = laid.content_width - 2.0 * rmark_theme::Theme::light().spacing.table_cell_padding_x * 2.0;
    let total: f32 = table.columns.iter().map(|c| c.width).sum();
    assert!(
        total <= avail + 1.0,
        "columns sum {total} exceeds available {avail}"
    );
    let body = table.rows.last().unwrap();
    let BlockContent::Paragraph(p) = &body.cells[1].content else {
        panic!("cell paragraph");
    };
    // The unbreakable word cannot wrap: its one line overflows the column
    // (spec Review Focus 3 demands no panic and no negative width, not
    // impossible clamping), while the COLUMN widths stay inside avail.
    assert_eq!(p.lines.len(), 1);
    for line in &p.lines {
        assert!(line.rect.width() >= 0.0);
    }
}

#[test]
fn head_row_flagged() {
    let laid = layout("| a | b |\n|---|---|\n| 1 | 2 |\n");
    let BlockContent::Table(table) = &laid.blocks[0].content else {
        panic!("table");
    };
    assert_eq!(table.rows.len(), 2);
    assert!(table.rows[0].is_head);
    assert!(!table.rows[1].is_head);
}
