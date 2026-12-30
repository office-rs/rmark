//! Table transforms (Plan E task 3): row/column insert and delete as
//! source surgery on the table's row lines — cells move only through the
//! scanned pipe positions, and no other byte is rearranged. Split out of
//! `block.rs` to keep the ratchet's per-file size bound.

use super::block_util::{
    caret_line, cell_caret, clamp_at, eol_after, map_offset, scan_row, snap_block, span_lines,
};
use super::result::TransformResult;
use crate::text_edit::TextEdit;
use rmark_doc::{dominant_eol, Block, Document};
use std::ops::Range;

/// Insert an empty row after the caret's table row (before that row's line
/// terminator, so the new row joins the table); the caret moves into the
/// new row's first cell. A caret on the HEADER or the DELIMITER row
/// targets the top of the body: the new row lands right after the
/// delimiter line, keeping GFM header/delimiter adjacency (the usual
/// editor behavior — asking for a row while editing the header adds a
/// body row) instead of mangling the table on reparse.
pub fn table_insert_row(doc: &Document, text: &str, at: usize) -> TransformResult {
    let at = clamp_at(at, text.len());
    let Some((line, cols)) = insert_target_row(doc, text, at) else {
        return TransformResult::none_at(at);
    };
    let eol = dominant_eol(text);
    let row = format!("| {} |", vec![" "; cols].join(" | "));
    let pos = line.end;
    TransformResult::caret_at(
        vec![TextEdit::insert(pos, format!("{eol}{row}"))],
        pos + eol.len() + 2,
    )
}

/// Delete the caret's table row. The header row (and the structural
/// delimiter row) cannot be deleted — that is a no-op. The caret lands on
/// the line that took the deleted row's place.
pub fn table_delete_row(doc: &Document, text: &str, at: usize) -> TransformResult {
    let at = clamp_at(at, text.len());
    let Some(block) = snap_block(doc, at) else {
        return TransformResult::none_at(at);
    };
    if !matches!(&block.kind, Block::Table { .. }) {
        return TransformResult::none_at(at);
    }
    let lines = span_lines(doc, block.span.clone());
    let line = caret_line(doc, at);
    let Some(idx) = lines.iter().position(|l| l.start == line.start) else {
        return TransformResult::none_at(at);
    };
    if idx < 2 {
        // Row 0 is the header, row 1 the delimiter: structural rows.
        return TransformResult::none_at(at);
    }
    let target = lines[idx].clone();
    let end = target.end + eol_after(text, target.end);
    let edit = TextEdit::delete(target.start..end);
    let caret =
        map_offset(at, std::slice::from_ref(&edit), true).min(text.len() - (end - target.start));
    TransformResult::caret_at(vec![edit], caret)
}

/// Insert a column after the caret's cell. A row without a trailing pipe
/// appends " | " (" | --- " on the delimiter row) at its end; a row with a
/// trailing pipe keeps that pipe as the separator — the delimiter row
/// gains " | --- " before it, a body/head row gains the new empty cell
/// plus a fresh closing pipe ("  |" after it). The caret moves into the
/// new cell of the caret's own row.
pub fn table_insert_column(doc: &Document, text: &str, at: usize) -> TransformResult {
    let at = clamp_at(at, text.len());
    let Some(cell) = doc.table_cell_at(at) else {
        return TransformResult::none_at(at);
    };
    let lines = span_lines(doc, cell.table.span.clone());
    let caret_row = caret_line(doc, at);
    let mut edits = Vec::with_capacity(lines.len());
    let mut caret = None;
    for l in &lines {
        let scan = scan_row(text, l);
        let trailing = scan.pipes.last().copied().filter(|p| p + 1 == l.end);
        let (pos, inserted) = if scan.is_delimiter {
            let pos = trailing.unwrap_or(l.end);
            (pos, " | --- ".to_string())
        } else {
            match trailing {
                // "| a | b |" → "| a | b |  |": the old pipe separates,
                // the new cell "  " gets a fresh closing pipe.
                Some(p) => (p + 1, "  |".to_string()),
                None => (l.end, " | ".to_string()),
            }
        };
        edits.push(TextEdit::insert(pos, inserted));
        if l.start == caret_row.start {
            // Inside the inserted cell: after its opening pipe. The "  |"
            // shape starts the cell at pos+1, the others at pos+2.
            caret = Some(
                pos + if trailing.is_some() && !scan.is_delimiter {
                    1
                } else {
                    2
                },
            );
        }
    }
    TransformResult::caret_at(edits, caret.unwrap_or(at))
}

/// Delete the caret's cell column: every row loses its k-th cell together
/// with one adjacent pipe (`<cell>|` for column 0, `|<cell>` otherwise);
/// rows with fewer cells are untouched, and no other byte moves. The caret
/// moves to the previous cell in its row, else the next surviving one,
/// else the table's end.
pub fn table_delete_column(doc: &Document, text: &str, at: usize) -> TransformResult {
    let at = clamp_at(at, text.len());
    let Some(cell) = doc.table_cell_at(at) else {
        return TransformResult::none_at(at);
    };
    let k = cell.col;
    let lines = span_lines(doc, cell.table.span.clone());
    let caret_row = caret_line(doc, at);
    let mut edits = Vec::new();
    let mut caret = None;
    for l in &lines {
        let scan = scan_row(text, l);
        if scan.cells.len() <= k {
            continue;
        }
        let range = if k == 0 {
            let Some(pipe) = scan.pipes.iter().copied().find(|p| *p >= scan.cells[0].end) else {
                continue;
            };
            scan.cells[0].start..pipe + 1
        } else {
            let Some(pipe) = scan
                .pipes
                .iter()
                .copied()
                .rev()
                .find(|p| *p < scan.cells[k].start)
            else {
                continue;
            };
            pipe..scan.cells[k].end
        };
        if l.start == caret_row.start {
            let survivor = if k > 0 {
                Some(scan.cells[k - 1].clone())
            } else {
                scan.cells.get(k + 1).cloned()
            };
            caret = survivor.as_ref().map(|c| cell_caret(text, c));
        }
        edits.push(TextEdit::delete(range));
    }
    if edits.is_empty() {
        return TransformResult::none_at(at);
    }
    // The surviving cell's caret is a pre-application offset; carry it
    // through the deletions, then clamp onto the shrunken table.
    let removed: usize = edits.iter().map(|e| e.range.len()).sum();
    let target = caret.unwrap_or(cell.table.span.end);
    let caret = map_offset(target, &edits, true).min(text.len() - removed);
    TransformResult::caret_at(edits, caret)
}

/// The caret's table row line (absolute, terminator excluded) together
/// with the table's column count.
/// The line a `table_insert_row` appends after: the caret's own row,
/// except on the structural rows — header (index 0) and delimiter
/// (index 1) both target the delimiter line itself, so the new row opens
/// the body instead of breaking the header/delimiter adjacency. Also
/// returns the table's column count (taken from the header row).
fn insert_target_row(doc: &Document, text: &str, at: usize) -> Option<(Range<usize>, usize)> {
    let block = snap_block(doc, at)?;
    if !matches!(&block.kind, Block::Table { .. }) {
        return None;
    }
    let lines = span_lines(doc, block.span.clone());
    let caret = caret_line(doc, at);
    let idx = lines.iter().position(|l| l.start == caret.start)?;
    let last = lines.len().saturating_sub(1);
    let target = lines[idx.max(1).min(last)].clone();
    let cols = scan_row(text, lines.first()?).cells.len();
    Some((target, cols))
}
