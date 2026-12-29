//! Footnote definition layout: the number marker laid like a list
//! marker, children indented, backref = the first reference's offset.

use crate::block::LaidBlock;
use crate::inline::{flatten_source_line, FlatText};
use crate::place::{place_line, PlacedLine};
use rmark_doc::{Block, Node};
use rmark_theme::Theme;

/// Lay out one footnote definition's children under a "{n}." marker.
#[allow(clippy::too_many_arguments)]
pub(crate) fn layout_footnote(
    stack: &mut crate::FontStack,
    theme: &Theme,
    number: usize,
    blocks: &[Node<Block>],
    x0: f32,
    y0: f32,
    width: f32,
    mut layout_children: impl FnMut(
        &mut crate::FontStack,
        &Theme,
        &[Node<Block>],
        usize,
        f32,
        f32,
        f32,
    ) -> Vec<LaidBlock>,
) -> (PlacedLine, Vec<LaidBlock>, f32, crate::inline::FlatText) {
    let indent = theme.spacing.list_indent;
    let mut marker_flat = FlatText::default();
    let marker = place_marker_line(stack, theme, &format!("{number}."), &mut marker_flat, x0, y0, indent);
    let _ = &mut marker_flat;
    let children = layout_children(stack, theme, blocks, 1, x0 + indent, y0, width - indent);
    let bottom = children
        .last()
        .map_or(y0 + theme.sizes.base * theme.line_heights.body, |c| c.rect.y1);
    (marker, children, bottom, marker_flat)
}

fn place_marker_line(
    stack: &mut crate::FontStack,
    theme: &Theme,
    text: &str,
    marker_flat: &mut FlatText,
    x0: f32,
    y: f32,
    width: f32,
) -> PlacedLine {
    let size = theme.sizes.base;
    let mut local = FlatText::default();
    flatten_source_line(text, crate::types::RunStyle::body(size), 0, &mut local);
    let shaped = crate::place::shape_flat(stack, &mut local, theme);
    let plan = crate::break_lines::break_lines(&shaped, width)
        .into_iter()
        .next()
        .unwrap_or_default();
    let line_height = if plan.cells.is_empty() {
        size * theme.line_heights.body
    } else {
        crate::place::line_metrics(&shaped, &plan, &local, theme).0
    };
    let placed = place_line(
        &plan,
        &shaped,
        &local,
        x0,
        y,
        line_height,
        rmark_doc::Alignment::None,
        width,
    );
    let base = marker_flat.text.len();
    marker_flat.text.push_str(&local.text);
    for (flat_off, src_off) in &local.map {
        marker_flat.map.push((flat_off + base, *src_off));
    }
    let mut placed = placed;
    for cell in &mut placed.cells {
        cell.flat = cell.flat.start + base..cell.flat.end + base;
    }
    placed
}
