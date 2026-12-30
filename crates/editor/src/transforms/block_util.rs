//! Private helpers of the block transforms (Plan E task 3): offset
//! mapping, block/line snapping, marker spelling, and table-row line
//! scanning. Pure functions over `(doc, text)`; nothing here mutates.

use crate::text_edit::TextEdit;
use rmark_doc::{Block, Document, ListMarker, MarkerText, Node};
use std::ops::Range;

/// Clamp a caller-supplied caret onto the buffer.
pub(super) fn clamp_at(at: usize, len: usize) -> usize {
    at.min(len)
}

/// Map a pre-application offset to the post-application text. `at_or_before`
/// selects the convention for an edit boundary landing exactly on the
/// offset: `true` places the offset AFTER the edit's new text, `false`
/// keeps it BEFORE (identical convention to the inline transforms).
pub(super) fn map_offset(offset: usize, edits: &[TextEdit], at_or_before: bool) -> usize {
    let mut mapped = offset;
    for edit in edits {
        let shifted = if at_or_before {
            edit.range.end <= offset
        } else {
            edit.range.end < offset
        };
        if shifted {
            let delta = edit.text.len() as isize - (edit.range.end - edit.range.start) as isize;
            mapped = (mapped as isize + delta) as usize;
        }
    }
    mapped
}

/// The top-level block owning `at`: the block whose span contains it, or —
/// for a caret resting exactly on a block's end boundary (block ends carry
/// no terminator, so `span.end` is a legal caret) — the block ending there.
pub(super) fn snap_block(doc: &Document, at: usize) -> Option<&Node<Block>> {
    doc.blocks()
        .iter()
        .find(|b| b.span.contains(&at) || b.span.end == at)
}

/// The list context around `at`, falling back one byte earlier so a caret
/// resting on an item's end boundary (span ends are exclusive) still sees
/// the item.
pub(super) fn list_context_at(doc: &Document, at: usize) -> Option<rmark_doc::ListContext<'_>> {
    doc.list_context_at(at)
        .or_else(|| at.checked_sub(1).and_then(|a| doc.list_context_at(a)))
}

/// The line holding `at` (terminator excluded). A byte inside a terminator
/// counts as the following line, the same rule `Source::line_of` applies.
pub(super) fn caret_line(doc: &Document, at: usize) -> Range<usize> {
    let line = doc.source().line_of(at);
    doc.line_range(line).unwrap_or(0..0)
}

/// The first line of a span (terminator excluded) — the line a transform
/// rewrites the prefix of.
pub(super) fn first_line(doc: &Document, span: Range<usize>) -> Range<usize> {
    caret_line(doc, span.start)
}

/// Every line a span touches, as absolute ranges with terminators
/// excluded. An empty span yields the line it sits on.
pub(super) fn span_lines(doc: &Document, span: Range<usize>) -> Vec<Range<usize>> {
    if span.start >= span.end {
        return doc
            .line_range(doc.source().line_of(span.start))
            .into_iter()
            .collect();
    }
    let first = doc.source().line_of(span.start);
    let last = doc.source().line_of(span.end - 1);
    (first..=last)
        .filter_map(|line| doc.line_range(line))
        .collect()
}

/// The length of the line terminator immediately before `pos` (2 for CRLF,
/// 1 for LF, 0 when `pos` is not preceded by one).
pub(super) fn eol_before(text: &str, pos: usize) -> usize {
    let bytes = text.as_bytes();
    if pos >= 2 && bytes[pos - 2] == b'\r' && bytes[pos - 1] == b'\n' {
        2
    } else if pos >= 1 && bytes[pos - 1] == b'\n' {
        1
    } else {
        0
    }
}

/// The length of the line terminator starting at `pos` (2 for CRLF, 1 for
/// LF, 0 when none starts there).
pub(super) fn eol_after(text: &str, pos: usize) -> usize {
    let bytes = text.as_bytes();
    if bytes.get(pos) == Some(&b'\r') && bytes.get(pos + 1) == Some(&b'\n') {
        2
    } else if bytes.get(pos) == Some(&b'\n') {
        1
    } else {
        0
    }
}

/// The source spelling of a marker: `- `, `n. `, or `- [ ] ` (trailing
/// space included — the same shape `marker_width` measures).
pub(super) fn marker_string(m: &MarkerText) -> String {
    match *m {
        MarkerText::Bullet(c) => format!("{c} "),
        MarkerText::Ordered(n, term) => format!("{n}{term} "),
        MarkerText::Task(_, c) => format!("{c} [ ] "),
    }
}

/// The `MarkerText` matching a parsed list marker (the tree keeps only
/// `ListMarker`; the transforms spell prefixes from `MarkerText`).
pub(super) fn marker_text_of(m: ListMarker) -> MarkerText {
    match m {
        ListMarker::Unordered(c) => MarkerText::Bullet(c),
        ListMarker::Ordered { start } => MarkerText::Ordered(start, '.'),
    }
}

/// The longest run of consecutive backticks in `text` (0 when none).
pub(super) fn longest_backtick_run(text: &str) -> usize {
    let mut longest = 0;
    let mut run = 0;
    for byte in text.bytes() {
        if byte == b'`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    longest
}

/// One scanned table row line: the absolute cell ranges between the row's
/// pipes, and whether every cell is a delimiter-row cell (`---`, `:---:`
/// and friends).
pub(super) struct RowScan {
    /// Cell segments between pipes, absolute. A row that does not start
    /// with `|` contributes its head as cell 0; a row that does not end
    /// with `|` contributes its tail as the last cell.
    pub cells: Vec<Range<usize>>,
    /// Absolute positions of every `|` on the line.
    pub pipes: Vec<usize>,
    /// `true` when every cell matches a delimiter-row cell shape.
    pub is_delimiter: bool,
}

/// Scan a table row line into cells and pipe positions.
pub(super) fn scan_row(text: &str, line: &Range<usize>) -> RowScan {
    let bytes = text.as_bytes();
    let mut pipes = Vec::new();
    for (i, b) in bytes[line.clone()].iter().enumerate() {
        if *b == b'|' {
            pipes.push(line.start + i);
        }
    }

    // Cells are the segments BETWEEN pipes (exclusive): a head before the
    // first pipe when the row does not start with `|`, the spans between
    // consecutive pipes, and a tail after the last pipe when the row does
    // not end with `|`.
    let mut cells: Vec<Range<usize>> = Vec::new();
    let mut prev: Option<usize> = None;
    for p in &pipes {
        let start = match prev {
            Some(q) => q + 1,
            None if *p > line.start => line.start,
            None => {
                prev = Some(*p);
                continue;
            }
        };
        cells.push(start..*p);
        prev = Some(*p);
    }
    if let Some(last) = pipes.last() {
        if last + 1 < line.end {
            cells.push(last + 1..line.end);
        }
    }

    let is_delimiter = !cells.is_empty()
        && cells.iter().all(|c| {
            cell_is_delimiter(text[c.start..c.end].trim_matches(|ch: char| ch == ' ' || ch == '\t'))
        });
    RowScan {
        cells,
        pipes,
        is_delimiter,
    }
}

/// Whether a trimmed cell body is a delimiter-row cell: only `:`, `-` and
/// at least one `-`.
fn cell_is_delimiter(trimmed: &str) -> bool {
    !trimmed.is_empty()
        && trimmed.bytes().all(|b| b == b':' || b == b'-')
        && trimmed.bytes().any(|b| b == b'-')
}

/// The caret position inside a scanned cell: its first non-whitespace byte,
/// or the byte before its end when the cell is blank.
pub(super) fn cell_caret(text: &str, cell: &Range<usize>) -> usize {
    let stripped =
        text[cell.clone()].len() - text[cell.clone()].trim_start_matches([' ', '\t']).len();
    let at = cell.start + stripped;
    at.max(cell.start)
        .min(cell.end.saturating_sub(1).max(cell.start))
}

/// The column header letters for `insert_table`: `a`, `b`, … wrapping
/// after `z`.
pub(super) fn column_letter(col: usize) -> char {
    (b'a' + (col % 26) as u8) as char
}
