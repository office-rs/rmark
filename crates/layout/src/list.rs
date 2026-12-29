//! List layout: markers (bullets by depth, numbers for ordered), task
//! checkboxes in place of markers, and item content indented by the
//! theme's list indent — width bottoms out at 50 px (spec Review Focus 4).

use crate::block::{BlockContent, LaidBlock, ListLayout};
use crate::inline::{flatten_source_line, FlatText};
use crate::place::{place_line, PlacedLine};
use crate::types::{Rect, RunStyle};
use rmark_doc::{Block, Inline, ListMarker, Node};
use rmark_theme::Theme;

/// The bullet glyph for `depth` (cycles • ◦ ▪).
pub fn bullet_for(depth: usize) -> &'static str {
    ["•", "◦", "▪"][depth % 3]
}

/// The marker text of item `index` (0-based): a bullet or "n.".
pub fn marker_text(marker: &ListMarker, index: usize, depth: usize) -> String {
    match marker {
        ListMarker::Ordered { start } => format!("{}.", start + index as u64),
        ListMarker::Unordered(_) => bullet_for(depth).to_string(),
    }
}

/// Whether an item is a task item (`Some(checked)`), detected by the item
/// content's first inline.
pub(crate) fn task_marker(item: &Node<Block>) -> Option<bool> {
    let Block::Item(blocks) = &item.kind else {
        return None;
    };
    let Some(Block::Paragraph(inlines)) = blocks.first().map(|b| &b.kind) else {
        return None;
    };
    match &inlines.first()?.kind {
        Inline::TaskListMarker(done) => Some(*done),
        _ => None,
    }
}

/// Shape and place one marker line at `(x0, y)`, folding its flat text
/// into `marker_flat` (cell ranges shift by the fold base).
#[allow(clippy::too_many_arguments)]
fn place_marker(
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
    flatten_source_line(text, RunStyle::body(size), 0, &mut local);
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
    let mut placed = place_line(
        &plan,
        &shaped,
        &local,
        x0,
        y,
        line_height,
        rmark_doc::Alignment::None,
        width,
    );
    // Fold the local flat into the shared one; remap the cell ranges.
    let base = marker_flat.text.len();
    marker_flat.text.push_str(&local.text);
    for (flat_off, src_off) in &local.map {
        marker_flat.map.push((flat_off + base, *src_off));
    }
    marker_flat
        .runs
        .extend(local.runs.iter().map(|run| crate::inline::FlatRun {
            range: run.range.start + base..run.range.end + base,
            style: run.style,
        }));
    for cell in &mut placed.cells {
        cell.flat = cell.flat.start + base..cell.flat.end + base;
    }
    placed
}

/// Lay out a list. `layout_children` lays one item's child blocks (the
/// engine's dispatcher, injected to break the module cycle).
#[allow(clippy::too_many_arguments)]
pub(crate) fn layout_list(
    stack: &mut crate::FontStack,
    theme: &Theme,
    marker: &ListMarker,
    tight: bool,
    items: &[Node<Block>],
    depth: usize,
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
) -> ListLayout {
    let indent = theme.spacing.list_indent.min((width - 50.0).max(0.0));
    let checkbox_extra = theme.spacing.checkbox_size + 8.0;
    let mut marker_flat = FlatText::default();
    let mut markers: Vec<PlacedLine> = Vec::new();
    let mut checkboxes: Vec<Option<Rect>> = Vec::new();
    let mut checkbox_checked: Vec<bool> = Vec::new();
    let mut laid_items: Vec<LaidBlock> = Vec::new();
    let gap = if tight {
        theme.spacing.list_item_gap_tight
    } else {
        theme.spacing.list_item_gap_loose
    };
    let mut y = y0;
    for (index, item) in items.iter().enumerate() {
        let task = task_marker(item);
        if let Some(checked) = task {
            checkboxes.push(Some(Rect::new(
                x0 + 2.0,
                y + 2.0,
                x0 + 2.0 + theme.spacing.checkbox_size,
                y + 2.0 + theme.spacing.checkbox_size,
            )));
            checkbox_checked.push(checked);
        } else {
            checkboxes.push(None);
            checkbox_checked.push(false);
            markers.push(place_marker(
                stack,
                theme,
                &marker_text(marker, index, depth),
                &mut marker_flat,
                x0,
                y,
                indent,
            ));
        }
        // Item content: indented, narrower; task items shift for the box.
        let extra = u32::from(task.is_some()) as f32 * checkbox_extra;
        let item_x = x0 + indent + extra;
        let item_width = (width - indent - extra).max(50.0);
        let children = match &item.kind {
            Block::Item(blocks) => {
                layout_children(stack, theme, blocks, depth + 1, item_x, y, item_width)
            }
            _ => Vec::new(),
        };
        let bottom = children.last().map_or(
            y + theme.sizes.base * theme.line_heights.body,
            |c| c.rect.y1,
        );
        // One LaidBlock per item: a single child passes through, several
        // children wrap in a Quote container (zero border — the renderer
        // paints nothing for it; Task 10 ruling in the ledger).
        let (span, content) = match children.as_slice() {
            [] => (item.span.clone(), BlockContent::Hidden),
            [one] => (one.span.clone(), one.content.clone()),
            many => (
                many.first().map_or(item.span.clone(), |c| c.span.clone()),
                BlockContent::Quote {
                    border: Rect::new(item_x, y, item_x, bottom),
                    children: children.clone(),
                },
            ),
        };
        laid_items.push(LaidBlock {
            span,
            rect: Rect::new(item_x, y, item_x + item_width, bottom),
            content,
        });
        y = bottom + gap;
    }
    ListLayout {
        items: laid_items,
        markers,
        marker_flat,
        checkboxes,
        checkbox_checked,
        depth,
    }
}
