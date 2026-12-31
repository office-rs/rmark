//! Table realignment (Plan F task 2, G-3). The rules:
//!
//! - every row spells `| a | b |` — missing leading / trailing pipes are
//!   added, padding whitespace outside cells is normalized;
//! - every cell is right-padded with spaces to its column's width (the
//!   plan's 所有单元格右补空格到同宽 — alignment marks live on the
//!   separator row only);
//! - a column's width is the maximum display width over ALL of that
//!   column's cells (header + body) and the separator's canonical core
//!   (`---` / `:--` / `--:` count 3; a center column's symmetric `:--:`
//!   core counts 4 — the plan's own example writes it so);
//! - the separator row is rewritten to the column's alignment marks,
//!   dash-padded to the same width;
//! - rows with fewer cells than the header gain empty cells at the end;
//!   cells beyond the header are kept as trailing extra columns (no byte
//!   of the user's text is dropped);
//! - `\|` inside a cell is not a separator;
//! - nothing outside the table's span is touched, and row edits never
//!   cover a cell's interior bytes — so emphasis rewrites inside cells
//!   can never overlap a row edit.

use crate::text_edit::TextEdit;
use rmark_doc::{Alignment, Block, Document, Node};
use std::ops::Range;

// ----- display width -----

/// The display width of one char: 2 inside the East-Asian W/F ranges
/// (see [`east_asian_width`]), 1 everywhere else.
pub fn char_width(ch: char) -> usize {
    if east_asian_width(ch) {
        2
    } else {
        1
    }
}

/// The display width of a string: the sum of its chars' widths.
pub fn str_width(s: &str) -> usize {
    s.chars().map(char_width).sum()
}

/// East-Asian-Width W and F membership, by a self-written interval table
/// (layer 5 stays std-only; the ranges come from Unicode's
/// `EastAsianWidth.txt`). Boundary, documented: combining marks, variation
/// selectors and astral-plane emoji are not special-cased — anything
/// outside this table counts 1. Cell alignment prettiness is the only
/// consumer, so a rare off-by-one there never reaches the renderer.
fn east_asian_width(ch: char) -> bool {
    let c = ch as u32;
    matches!(c,
        0x1100..=0x115F // Hangul Jamo initial consonants
        | 0x231A..=0x231B | 0x2329..=0x232A // EAW W singles (watch, brackets)
        | 0x23E9..=0x23EC | 0x23F0 | 0x23F3
        | 0x25FD..=0x25FE | 0x2614..=0x2615 | 0x2648..=0x2653
        | 0x267F | 0x2693 | 0x26A1 | 0x26AA..=0x26AB
        | 0x26BD..=0x26BE | 0x26C4..=0x26C5 | 0x26CE | 0x26D4
        | 0x26EA | 0x26F2..=0x26F3 | 0x26F5 | 0x26FA | 0x26FD
        | 0x2705 | 0x270A..=0x270B | 0x2728 | 0x274C | 0x274E
        | 0x2753..=0x2755 | 0x2757 | 0x2795..=0x2797
        | 0x27B0 | 0x27BF | 0x2B1B..=0x2B1C | 0x2B50 | 0x2B55
        | 0x2E80..=0x2E99 | 0x2E9B..=0x2EF3 // CJK radicals
        | 0x2F00..=0x2FD5 // Kangxi radicals
        | 0x3000..=0x303E // CJK symbols and punctuation
        | 0x3041..=0x3096 // hiragana
        | 0x3099..=0x30FF // katakana
        | 0x3105..=0x312F // bopomofo
        | 0x3131..=0x318E // hangul compatibility jamo
        | 0x3190..=0x31E3 // kanbun, bopomofo extended, CJK strokes
        | 0x31F0..=0x321E | 0x3220..=0x3247
        | 0x3250..=0x4DBF // enclosed ideographs + extension A
        | 0x4E00..=0xA4C6 // CJK unified ideographs + yijing hexagrams
        | 0xA960..=0xA97C // hangul jamo extended-A
        | 0xAC00..=0xD7A3 // hangul syllables
        | 0xF900..=0xFAFF // CJK compatibility ideographs
        | 0xFE10..=0xFE19 // vertical forms
        | 0xFE30..=0xFE52 | 0xFE54..=0xFE66 | 0xFE68..=0xFE6B // CJK compat
        | 0xFF01..=0xFF60 // fullwidth forms
        | 0xFFE0..=0xFFE6 // fullwidth signs
        | 0x20000..=0x2FFFD | 0x30000..=0x3FFFD // ideograph extensions B+
    )
}

// ----- alignment cores -----

/// The canonical separator core's own width — the floor a column cannot
/// go under. Center spells `:--:` (4, the plan's example); the rest
/// `---` / `:--` / `--:` (3).
fn core_width(alignment: Alignment) -> usize {
    match alignment {
        Alignment::Center => 4,
        Alignment::None | Alignment::Left | Alignment::Right => 3,
    }
}

/// The canonical separator core for one column at its final width.
/// Requires `width >= core_width(alignment)` — guaranteed, because the
/// canonical width participates in the column max.
fn separator_cell(alignment: Alignment, width: usize) -> String {
    match alignment {
        Alignment::None => "-".repeat(width),
        Alignment::Left => format!(":{}", "-".repeat(width - 1)),
        Alignment::Right => format!("{}:", "-".repeat(width - 1)),
        Alignment::Center => format!(":{}:", "-".repeat(width - 2)),
    }
}

// ----- line and row model -----

/// One physical line of the table's span, terminator (`\r\n` / `\n`)
/// excluded — the EOL rule: format rewrites content between terminators
/// and never the terminators themselves.
pub(super) struct Line {
    pub(super) start: usize,
    pub(super) end: usize,
}

/// The physical-line splitter of a span (lists.rs shares it for
/// continuation-line indent shifts).
pub(super) fn lines_of(text: &str, span: Range<usize>) -> Vec<Line> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = span.start;
    while at < span.end {
        let nl = bytes[at..span.end]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(span.end, |p| at + p);
        let mut end = nl;
        if end > at && bytes[end - 1] == b'\r' {
            end -= 1;
        }
        out.push(Line { start: at, end });
        at = nl + 1;
    }
    out
}

/// One cell of a parsed row: its display width and the ABSOLUTE byte
/// range the content occupies (its interior — edits never cover it).
struct Cell {
    width: usize,
    start: usize,
    end: usize,
}

/// One parsed row line.
struct Row {
    /// Absolute end of the line's non-table prefix (indent / `>` quote).
    prefix_end: usize,
    leading_pipe: bool,
    cells: Vec<Cell>,
}

/// A pipe is escaped when preceded by an odd number of backslashes
/// (`\|` is content, `\\|` is a separator after an escaped backslash).
fn escaped(bytes: &[u8], at: usize) -> bool {
    let mut n = 0;
    while at > n && bytes[at - n - 1] == b'\\' {
        n += 1;
    }
    n % 2 == 1
}

fn parse_row(line: &str, line_start: usize) -> Row {
    // The prefix is the leading run of whitespace and `>` quote markers;
    // everything from the first row byte on is the row's business.
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\t' => i += 1,
            b'>' => {
                i += 1;
                if bytes.get(i) == Some(&b' ') {
                    i += 1;
                }
            }
            _ => break,
        }
    }
    let prefix_end = line_start + i;
    let rest = &line[i..];
    let rest_start = line_start + i;
    let leading_pipe = rest.starts_with('|');
    let trailing_pipe = match rest.as_bytes().last() {
        Some(&b'|') => !escaped(rest.as_bytes(), rest.len() - 1),
        _ => false,
    };

    // Split on unescaped top-level pipes; the segments outside the
    // structural pipes are nothing, the rest are cells (possibly empty).
    let mut regions: Vec<(usize, usize)> = Vec::new();
    let mut seg_start = 0;
    for (i, &b) in rest.as_bytes().iter().enumerate() {
        if b == b'|' && !escaped(rest.as_bytes(), i) {
            regions.push((rest_start + seg_start, rest_start + i));
            seg_start = i + 1;
        }
    }
    regions.push((rest_start + seg_start, rest_start + rest.len()));
    if leading_pipe {
        regions.remove(0);
    }
    if trailing_pipe {
        regions.pop();
    }
    let cells = regions
        .into_iter()
        .map(|(start, end)| {
            let text_slice = &line[start - line_start..end - line_start];
            let trim = text_slice.trim_matches(|c: char| c == ' ' || c == '\t');
            let lead = text_slice.len() - text_slice.trim_start_matches([' ', '\t']).len();
            Cell {
                width: str_width(trim),
                start: start + lead,
                end: end - (text_slice.len() - lead - trim.len()),
            }
        })
        .collect();
    Row {
        prefix_end,
        leading_pipe,
        cells,
    }
}

// ----- the pass -----

/// Format the table at `table_span` (looked up in the tree) to the
/// alignment marks in `alignments`. Empty when already aligned.
pub fn format_table(
    doc: &Document,
    text: &str,
    table_span: Range<usize>,
    alignments: &[Alignment],
) -> Vec<TextEdit> {
    match find_table(doc, &table_span) {
        Some(table) => format_table_in(doc, text, table, alignments),
        // Column count falls back to the alignments the caller handed in.
        None => align_table(text, table_span, alignments.len(), alignments),
    }
}

/// The edits for a table block the walk already holds.
pub(super) fn format_table_in(
    _doc: &Document,
    text: &str,
    table: &Node<Block>,
    alignments: &[Alignment],
) -> Vec<TextEdit> {
    let Block::Table {
        alignments: node_aligns,
        head,
        ..
    } = &table.kind
    else {
        return Vec::new();
    };
    let marks = if alignments.is_empty() {
        node_aligns
    } else {
        alignments
    };
    align_table(text, table.span.clone(), head.len().max(marks.len()), marks)
}

fn find_table<'a>(doc: &'a Document, span: &Range<usize>) -> Option<&'a Node<Block>> {
    fn walk<'a>(blocks: &'a [Node<Block>], span: &Range<usize>) -> Option<&'a Node<Block>> {
        for block in blocks {
            if block.span == *span {
                if matches!(block.kind, Block::Table { .. }) {
                    return Some(block);
                }
                return None;
            }
            match &block.kind {
                Block::List { items, .. } | Block::Item(items) | Block::BlockQuote(items) => {
                    if let Some(found) = walk(items, span) {
                        return Some(found);
                    }
                }
                Block::FootnoteDef { blocks, .. } => {
                    if let Some(found) = walk(blocks, span) {
                        return Some(found);
                    }
                }
                _ => {}
            }
        }
        None
    }
    walk(doc.blocks(), span)
}

/// The realignment of one table: widths, then per-line edits.
fn align_table(
    text: &str,
    span: Range<usize>,
    col_count: usize,
    marks: &[Alignment],
) -> Vec<TextEdit> {
    let lines = lines_of(text, span.clone());
    // A table is a header row plus a delimiter row at minimum; anything
    // else is not ours to touch.
    if lines.len() < 2 {
        return Vec::new();
    }
    let head = parse_row(&text[lines[0].start..lines[0].end], lines[0].start);
    let rows: Vec<Row> = lines[2..]
        .iter()
        .map(|line| parse_row(&text[line.start..line.end], line.start))
        .collect();

    // Column widths: the max over every cell of the column (header and
    // body; the delimiter row contributes its canonical core instead) and
    // trailing extra columns get a plain `---` floor.
    let mut widths: Vec<usize> = (0..col_count)
        .map(|ci| core_width(marks.get(ci).copied().unwrap_or(Alignment::None)))
        .collect();
    for row in std::iter::once(&head).chain(rows.iter()) {
        for (ci, cell) in row.cells.iter().enumerate() {
            while ci >= widths.len() {
                widths.push(core_width(Alignment::None));
            }
            widths[ci] = widths[ci].max(cell.width);
        }
    }

    let mut edits = Vec::new();

    // The delimiter row: rewritten whole (no cell interiors to protect —
    // it holds nothing but dashes and colons).
    let sep = parse_row(&text[lines[1].start..lines[1].end], lines[1].start);
    let mut desired = String::new();
    {
        let line = &text[lines[1].start..lines[1].end];
        let cut = sep.prefix_end - lines[1].start;
        desired.push_str(&line[..cut]);
        desired.push('|');
        for (ci, width) in widths.iter().take(col_count).enumerate() {
            let core = separator_cell(marks.get(ci).copied().unwrap_or(Alignment::None), *width);
            desired.push_str(&format!(" {core} |"));
        }
    }
    if text[lines[1].start..lines[1].end] != desired {
        edits.push(TextEdit::replace(lines[1].start..lines[1].end, desired));
    }

    // Data rows: per-region edits that leave cell interiors alone.
    for row in std::iter::once(&head).chain(rows.iter()) {
        row_edits(text, row, col_count, &widths, &mut edits);
    }
    edits
}

/// The row's gap edits: before the first cell, between cells, and after
/// the last cell (which also fills missing trailing cells). Desired bytes:
/// `prefix` (untouched) + `|` + per cell ` ` + content + right-pad +
/// ` ` + `|`. Every edit covers only the bytes BETWEEN cell interiors.
fn row_edits(text: &str, row: &Row, col_count: usize, widths: &[usize], edits: &mut Vec<TextEdit>) {
    if row.cells.is_empty() {
        // A line with no cells at all: only pipes and padding would be
        // written; leave such a line alone (no content to align).
        return;
    }
    if row.leading_pipe {
        // [after the leading pipe, first cell): normalize to exactly one
        // space — cells are right-padded, never left-padded.
        let first = &row.cells[0];
        let from = row.prefix_end + 1;
        if &text[from..first.start] != " " {
            edits.push(TextEdit::replace(from..first.start, " "));
        }
    } else {
        // No leading pipe: insert the row's opening `| ` right before the
        // first cell's content (the prefix keeps its bytes).
        edits.push(TextEdit::insert(row.cells[0].start, "| "));
    }
    // Between cell ci and ci+1: right-pad of ci, then ` | `, then nothing
    // (the next cell's own padding goes on its right).
    for (ci, (here, next)) in row.cells.iter().zip(row.cells.iter().skip(1)).enumerate() {
        let fill = " ".repeat(widths[ci].saturating_sub(here.width));
        let desired = format!("{fill} | ");
        if &text[here.end..next.start] != desired.as_str() {
            edits.push(TextEdit::replace(here.end..next.start, desired));
        }
    }
    // After the last cell: its right-pad, the closing pipe, then one
    // ` <empty padded> |` per missing column. The region runs to the end
    // of the physical line (terminator excluded).
    let last = row.cells.last().expect("cells checked non-empty");
    let last_ci = row.cells.len() - 1;
    let mut desired = format!(
        "{} |",
        " ".repeat(widths[last_ci].saturating_sub(last.width))
    );
    // One ` <empty padded> |` per missing column; rows with EXTRA cells
    // (beyond the header) skip this entirely.
    for width in widths
        .iter()
        .skip(row.cells.len())
        .take(col_count.saturating_sub(row.cells.len()))
    {
        desired.push_str(&format!(" {} |", " ".repeat(*width)));
    }
    let end = row_line_end(text, last.end);
    if &text[last.end..end] != desired.as_str() {
        edits.push(TextEdit::replace(last.end..end, desired));
    }
}

/// The end of the physical line holding `at` (terminator excluded).
fn row_line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |p| {
        let mut e = at + p;
        if e > at && text.as_bytes()[e - 1] == b'\r' {
            e -= 1;
        }
        e
    })
}
