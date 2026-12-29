//! Table layout: simplified auto widths (spec §5.4) — measure each
//! column's max (whole content) and min (longest ASCII-space word) with
//! `shape_line`; give `max` when everything fits, otherwise pin the
//! unbreakable columns and share the rest proportionally, clamped and
//! never below 1 px.

use crate::block::{ColumnLayout, LaidBlock, RowLayout, TableLayout};
use crate::inline::{flatten, FlatText};
use crate::text_block::{HitTest, TextBlock};
use crate::types::{Rect, RunStyle};
use rmark_doc::{Alignment as DocAlignment, Node};
use rmark_theme::Theme;
use std::ops::Range;

/// Lay out one table at `(x0, y0)` within `width`.
#[allow(clippy::too_many_arguments)]
pub fn layout_table(
    stack: &mut crate::FontStack,
    theme: &Theme,
    alignments: &[DocAlignment],
    head: &[Node<rmark_doc::TableCell>],
    body: &[Vec<Node<rmark_doc::TableCell>>],
    x0: f32,
    y0: f32,
    width: f32,
) -> TableLayout {
    let pad_x = theme.spacing.table_cell_padding_x;
    let pad_y = theme.spacing.table_cell_padding_y;

    let ncols = alignments.len().max(1);
    let avail = (width - 2.0 * pad_x * ncols as f32).max(ncols as f32);

    // Gather every cell per column (head + body).
    let mut columns_cells: Vec<Vec<&Node<rmark_doc::TableCell>>> = vec![Vec::new(); ncols];
    for (i, cell) in head.iter().enumerate() {
        let col = i.min(ncols - 1);
        columns_cells[col].push(cell);
    }
    for row in body {
        for (i, cell) in row.iter().enumerate() {
            let col = i.min(ncols - 1);
            columns_cells[col].push(cell);
        }
    }

    // Measure: max = widest whole content, min = widest single word.
    let mut maxs = vec![0.0f32; ncols];
    let mut mins = vec![0.0f32; ncols];
    let measure_style = RunStyle::body(theme.sizes.base);
    for (i, cells) in columns_cells.iter().enumerate() {
        for cell in cells {
            let text = rmark_doc::plain_text(&cell.kind.inlines);
            maxs[i] = maxs[i].max(measure(stack, theme, &text, measure_style));
            for word in text.split_ascii_whitespace() {
                mins[i] = mins[i].max(measure(stack, theme, word, measure_style));
            }
        }
    }

    let widths = distribute_width(&maxs, &mins, avail);

    // Columns: x offsets.
    let mut columns = Vec::with_capacity(ncols);
    let mut x = x0;
    for (i, w) in widths.iter().enumerate() {
        columns.push(ColumnLayout {
            x,
            width: *w,
            align: match alignments.get(i) {
                Some(DocAlignment::Left) => DocAlignment::Left,
                Some(DocAlignment::Center) => DocAlignment::Center,
                Some(DocAlignment::Right) => DocAlignment::Right,
                _ => DocAlignment::None,
            },
        });
        x += w;
    }

    // Rows: head first, then body; each cell laid in its column width.
    let mut rows: Vec<RowLayout> = Vec::new();
    let mut y = y0;
    let lay_row = |cells: &[Node<rmark_doc::TableCell>],
                       is_head: bool,
                       y: f32,
                       rows: &mut Vec<RowLayout>,
                       stack: &mut crate::FontStack|
     -> f32 {
        let mut laid_cells: Vec<LaidBlock> = Vec::with_capacity(cells.len());
        let mut row_height = 0.0f32;
        for (i, cell) in cells.iter().enumerate() {
            let col = &columns[i.min(ncols - 1)];
            let inner_width = (col.width - 2.0 * pad_x).max(1.0);
            let inner_x = col.x + pad_x;
            let block = TextBlock::layout(
                stack,
                theme,
                &cell.kind.inlines,
                RunStyle::body(theme.sizes.base),
                inner_width,
                inner_x,
                y + pad_y,
                col.align,
            );
            row_height = row_height.max(block.rect.height() + 2.0 * pad_y);
            laid_cells.push(LaidBlock {
                span: cell.span.clone(),
                rect: Rect::new(
                    col.x,
                    y,
                    col.x + col.width,
                    y + block.rect.height() + 2.0 * pad_y,
                ),
                content: crate::block::BlockContent::Paragraph(block),
            });
        }
        let rect = Rect::new(x0, y, x0 + width, y + row_height);
        rows.push(RowLayout {
            rect,
            cells: laid_cells,
            is_head,
        });
        rect.y1
    };

    y = lay_row(head, true, y, &mut rows, stack);
    for row in body {
        y = lay_row(row, false, y, &mut rows, stack);
    }

    TableLayout {
        rect: Rect::new(x0, y0, x0 + width, y),
        columns,
        rows,
    }
}

/// Measure one text's one-line advance with the body style.
fn measure(stack: &mut crate::FontStack, theme: &Theme, text: &str, style: RunStyle) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let mut flat = FlatText::default();
    flatten(
        &[Node {
            kind: rmark_doc::Inline::Text {
                text: text.to_string(),
            },
            span: 0..text.len(),
        }],
        style,
        theme,
        &mut flat,
    );
    let shaped = crate::place::shape_flat(stack, &mut flat, theme);
    shaped.advance
}

/// The plan's column-width algorithm (spec §5.4): max widths when they
/// fit; otherwise pin min==max columns and share the rest by their
/// stretch, clamped to [min, max]; all-min overflow shares by min with a
/// 1 px floor.
fn distribute_width(maxs: &[f32], mins: &[f32], avail: f32) -> Vec<f32> {
    let n = maxs.len();
    let sum = |v: &[f32]| v.iter().sum::<f32>();
    if sum(maxs) <= avail {
        return maxs.to_vec();
    }
    if sum(mins) > avail {
        // Everything clamped: share by min proportion, never below 1 px.
        let total = sum(mins).max(1.0);
        return mins
            .iter()
            .map(|m| (m / total * avail).max(1.0))
            .collect();
    }
    // Pin the unbreakable columns; the rest share the remainder by
    // (max - min) ratio, clamped into [min, max].
    let mut widths = vec![0.0f32; n];
    let mut fixed = 0.0f32;
    let mut flexible: Vec<usize> = Vec::new();
    for i in 0..n {
        if mins[i] >= maxs[i] {
            widths[i] = mins[i];
            fixed += mins[i];
        } else {
            flexible.push(i);
        }
    }
    let mut remaining = (avail - fixed).max(0.0);
    // First pass: every flexible column gets its min.
    for &i in &flexible {
        widths[i] = mins[i];
        remaining -= mins[i];
    }
    let stretch_total: f32 = flexible.iter().map(|&i| maxs[i] - mins[i]).sum();
    if stretch_total > 0.0 && remaining > 0.0 {
        for &i in &flexible {
            let share = (maxs[i] - mins[i]) / stretch_total * remaining;
            widths[i] = (mins[i] + share).min(maxs[i]);
        }
    } else if remaining < 0.0 {
        // Mins alone overflowed the flexible share: scale them down.
        let mins_total: f32 = flexible.iter().map(|&i| mins[i]).sum::<f32>().max(1.0);
        let pool = (avail - fixed).max(flexible.len() as f32);
        for &i in &flexible {
            widths[i] = (mins[i] / mins_total * pool).max(1.0);
        }
    }
    widths
}

/// The table answers hits through its rows' cells.
impl HitTest for TableLayout {
    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        self.rows
            .iter()
            .filter(|row| y >= row.rect.y0 && y <= row.rect.y1)
            .find_map(|row| row.cells.iter().find_map(|cell| cell.hit(x, y)))
    }

    fn rect_of(&self, source: usize) -> Option<Rect> {
        self.rows
            .iter()
            .find_map(|row| row.cells.iter().find_map(|cell| cell.rect_of(source)))
    }

    fn line_rects(&self, range: &Range<usize>) -> Vec<Rect> {
        self.rows
            .iter()
            .flat_map(|row| {
                row.cells
                    .iter()
                    .flat_map(|cell| cell.line_rects(range))
            })
            .collect()
    }
}
