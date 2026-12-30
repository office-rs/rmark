//! Block transforms (Plan E task 3, F-2/F-3): heading, list/task, quote,
//! code block, horizontal rule, image, table placement, indent, and
//! join/split as pure functions over `(doc, text, at)` returning a
//! [`TransformResult`]. Coordinates are POST-application offsets; the
//! edits are non-overlapping and applicable in any order via
//! `apply_edits`. Every inserted line terminator is the text's dominant
//! one, and bytes outside the targeted block never move. (The table
//! row/column operations live in the sibling [`super::table`] module.)

use super::block_util::{
    caret_line, clamp_at, column_letter, eol_after, eol_before, first_line, list_context_at,
    longest_backtick_run, map_offset, marker_string, marker_text_of, snap_block, span_lines,
};
use super::result::TransformResult;
use crate::text_edit::TextEdit;
use rmark_doc::{
    dominant_eol, line_prefix, marker_width, Block, Document, ListContext, ListMarker, MarkerText,
    Node,
};
use std::ops::Range;

/// The list flavor a toggle targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListKind {
    Bullet,
    Ordered,
    Task,
}

/// Set the heading level of the block at `at`. `None` cancels the heading:
/// an ATX `#`-run is stripped, a setext underline line is removed. A
/// paragraph gains `"#"*level + " "`; an ATX heading has its prefix
/// rewritten in place; a setext heading converts to ATX (prefix inserted,
/// underline line deleted with its leading newline). The caret keeps its
/// content-relative position; on a deleted underline it moves to the new
/// first line's end.
pub fn set_heading(doc: &Document, text: &str, at: usize, level: Option<u8>) -> TransformResult {
    let at = clamp_at(at, text.len());
    let Some(block) = snap_block(doc, at) else {
        return TransformResult::none_at(at);
    };
    let first = first_line(doc, block.span.clone());
    let prefix = line_prefix(text, first.clone());

    match (&block.kind, level) {
        // ATX heading: rewrite the `#`-run prefix in place.
        (Block::Heading { .. }, _) if prefix.heading.is_some() => {
            let Some(heading_range) = prefix.heading.clone() else {
                return TransformResult::none_at(at);
            };
            let new_prefix = level.map_or_else(String::new, atx_prefix);
            let edit = if new_prefix.is_empty() {
                TextEdit::delete(heading_range.clone())
            } else {
                TextEdit::replace(heading_range.clone(), new_prefix.clone())
            };
            let caret = map_offset(at, std::slice::from_ref(&edit), true).max(heading_range.start);
            TransformResult::caret_at(vec![edit], caret)
        }
        // Setext heading: the underline line carries the heading-ness.
        (Block::Heading { .. }, level) => {
            let lines = span_lines(doc, block.span.clone());
            let Some(underline) = lines.get(1).cloned() else {
                return TransformResult::none_at(at);
            };
            let mut edits = Vec::new();
            let mut first_line_end = first.end;
            if let Some(l) = level {
                let pfx = atx_prefix(l);
                first_line_end = first.start + pfx.len() + (first.end - prefix.content_start);
                edits.push(TextEdit::insert(first.start, pfx));
            }
            // The underline line goes away together with its leading newline.
            edits.push(TextEdit::delete(first.end..underline.end));
            let caret = if at >= first.end {
                first_line_end
            } else {
                map_offset(at, &edits, true)
            };
            TransformResult::caret_at(edits, caret)
        }
        // Plain paragraph: prefix the first line.
        (Block::Paragraph(_), Some(l)) => {
            let pfx = atx_prefix(l);
            let edit = TextEdit::insert(first.start, pfx.clone());
            TransformResult::caret_at(vec![edit], at + pfx.len())
        }
        _ => TransformResult::none_at(at),
    }
}

/// The ATX prefix for a level, clamped to the 1..=6 the syntax allows.
fn atx_prefix(level: u8) -> String {
    format!("{} ", "#".repeat(level.clamp(1, 6) as usize))
}

/// Toggle the list kind at `at`. A paragraph becomes an item (the marker
/// borrows the adjacent list's spelling, ordered numbering continues from
/// it); a same-kind item exits the list; a different-kind item rewrites
/// its first-line marker and shifts continuation indents by the width
/// delta.
pub fn toggle_list(doc: &Document, text: &str, at: usize, kind: ListKind) -> TransformResult {
    let at = clamp_at(at, text.len());
    let eol = dominant_eol(text);
    if let Some(ctx) = list_context_at(doc, at) {
        let own = line_prefix(text, ctx.item_first_line.clone())
            .marker
            .map(|(_, m)| m);
        let same_kind = match (kind, ctx.marker, own) {
            (ListKind::Ordered, ListMarker::Ordered { .. }, _) => true,
            (ListKind::Bullet, _, Some(MarkerText::Bullet(_)))
            | (ListKind::Task, _, Some(MarkerText::Task(..))) => true,
            // A first line without its own marker text defaults to the
            // list's marker: an unordered list is bullet/task shaped.
            (ListKind::Bullet | ListKind::Task, ListMarker::Unordered(_), None) => true,
            _ => false,
        };
        return if same_kind {
            exit_item(doc, text, at, eol, &ctx)
        } else {
            switch_item(doc, text, at, kind, &ctx)
        };
    }
    // Only a plain paragraph gains a list prefix.
    let Some(block) = snap_block(doc, at) else {
        return TransformResult::none_at(at);
    };
    if !matches!(&block.kind, Block::Paragraph(_)) {
        return TransformResult::none_at(at);
    }
    let lines = span_lines(doc, block.span.clone());
    let (marker, mtext) = new_list_marker(doc, at, kind);
    let width = marker_width(&marker);
    let mut edits = Vec::with_capacity(lines.len());
    for (i, line) in lines.iter().enumerate() {
        if i == 0 {
            edits.push(TextEdit::insert(line.start, mtext.clone()));
        } else {
            edits.push(TextEdit::insert(line.start, " ".repeat(width)));
        }
    }
    let caret = map_offset(at, &edits, true);
    TransformResult::caret_at(edits, caret)
}

/// The marker a paragraph should receive when joining a list: the adjacent
/// list's spelling when one borders the block (previous neighbor first),
/// otherwise the default (`- `, `1. `, `- [ ] `). Ordered numbering
/// continues after the adjacent list's items.
fn new_list_marker(doc: &Document, at: usize, kind: ListKind) -> (MarkerText, String) {
    let adjacent = adjacent_list(doc, at);
    let marker = match (kind, adjacent) {
        (ListKind::Bullet, Some((ListMarker::Unordered(c), _))) => MarkerText::Bullet(c),
        (ListKind::Task, Some((ListMarker::Unordered(c), _))) => MarkerText::Task(false, c),
        (ListKind::Ordered, Some((ListMarker::Ordered { start }, items))) => {
            MarkerText::Ordered(start + items, '.')
        }
        (ListKind::Bullet, _) => MarkerText::Bullet('-'),
        (ListKind::Task, _) => MarkerText::Task(false, '-'),
        (ListKind::Ordered, _) => MarkerText::Ordered(1, '.'),
    };
    let spelling = marker_string(&marker);
    (marker, spelling)
}

/// The top-level `List` immediately before (preferred) or after the block
/// at `at`, with its item count. The same neighbor rule
/// `rmark_doc::prefix::adjacent_list_marker` applies; the count supports
/// ordered numbering continuation.
fn adjacent_list(doc: &Document, at: usize) -> Option<(ListMarker, u64)> {
    let blocks = doc.blocks();
    let idx = blocks.partition_point(|block| block.span.start <= at);
    let containing = idx
        .checked_sub(1)
        .and_then(|i| blocks.get(i))
        .filter(|block| at < block.span.end);
    let (before, after) = match containing {
        Some(_) => (
            idx.checked_sub(2).and_then(|i| blocks.get(i)),
            blocks.get(idx),
        ),
        None => (
            idx.checked_sub(1).and_then(|i| blocks.get(i)),
            blocks.get(idx),
        ),
    };
    let marker_of = |block: &Node<Block>| match &block.kind {
        Block::List { marker, items, .. } => Some((*marker, items.len() as u64)),
        _ => None,
    };
    before
        .and_then(marker_of)
        .or_else(|| after.and_then(marker_of))
}

/// Exit the list: strip the item's markers and continuation indents; when
/// the list keeps other items, blank lines are inserted around the exited
/// item so it parses as its own paragraph (the leading one breaks the lazy
/// continuation; the trailing one separates it from the next item).
fn exit_item(
    doc: &Document,
    text: &str,
    at: usize,
    eol: &str,
    ctx: &ListContext<'_>,
) -> TransformResult {
    let mut edits = Vec::new();
    let lines = span_lines(doc, ctx.item.span.clone());
    for (i, line) in lines.iter().enumerate() {
        let p = line_prefix(text, line.clone());
        if i == 0 {
            if let Some((range, _)) = p.marker {
                edits.push(TextEdit::delete(range));
            }
            if p.indent.start < p.indent.end {
                edits.push(TextEdit::delete(p.indent.clone()));
            }
        } else if p.indent.start < p.indent.end {
            edits.push(TextEdit::delete(p.indent.clone()));
        }
    }
    let (is_first, is_last) = item_position(ctx);
    if !is_first {
        let back = eol_before(text, ctx.item.span.start);
        if back > 0 {
            edits.push(TextEdit::insert(
                ctx.item.span.start - back,
                eol.to_string(),
            ));
        }
    }
    if !is_last {
        if let Some(last) = lines.last() {
            let forward = eol_after(text, last.end);
            if forward > 0 {
                edits.push(TextEdit::insert(last.end + forward, eol.to_string()));
            }
        }
    }
    let caret = map_offset(at, &edits, true);
    TransformResult::caret_at(edits, caret)
}

/// Whether the item is its list's first / last one.
fn item_position(ctx: &ListContext<'_>) -> (bool, bool) {
    let Block::List { items, .. } = &ctx.list.kind else {
        return (true, true);
    };
    let idx = items.iter().position(|item| item.span == ctx.item.span);
    let idx = idx.unwrap_or(0);
    (idx == 0, idx + 1 >= items.len())
}

/// Rewrite a different-kind item's first-line marker, shifting every
/// continuation line's indent by the marker-width delta.
fn switch_item(
    doc: &Document,
    text: &str,
    at: usize,
    kind: ListKind,
    ctx: &ListContext<'_>,
) -> TransformResult {
    let first = ctx.item_first_line.clone();
    let p = line_prefix(text, first.clone());
    let Some((marker_range, old)) = p.marker else {
        return TransformResult::none_at(at);
    };
    let bullet = match old {
        MarkerText::Bullet(c) | MarkerText::Task(_, c) => c,
        MarkerText::Ordered(..) => '-',
    };
    let terminator = match old {
        MarkerText::Ordered(_, term) => term,
        _ => '.',
    };
    let new_marker = match kind {
        ListKind::Bullet => MarkerText::Bullet(bullet),
        ListKind::Ordered => MarkerText::Ordered(item_number(ctx), terminator),
        ListKind::Task => MarkerText::Task(false, bullet),
    };
    let mut edits = vec![TextEdit::replace(marker_range, marker_string(&new_marker))];
    let delta = marker_width(&new_marker) as isize - marker_width(&old) as isize;
    let lines = span_lines(doc, ctx.item.span.clone());
    for line in lines.iter().skip(1) {
        let lp = line_prefix(text, line.clone());
        if delta > 0 {
            edits.push(TextEdit::insert(lp.indent.end, " ".repeat(delta as usize)));
        } else if delta < 0 {
            let width = (lp.indent.end - lp.indent.start).saturating_sub((-delta) as usize);
            edits.push(TextEdit::replace(lp.indent.clone(), " ".repeat(width)));
        }
    }
    let caret = map_offset(at, &edits, true);
    TransformResult::caret_at(edits, caret)
}

/// The item's 1-based number in its list: the list's start number plus the
/// item position.
fn item_number(ctx: &ListContext<'_>) -> u64 {
    let start = match ctx.marker {
        ListMarker::Ordered { start } => start,
        ListMarker::Unordered(_) => 1,
    };
    let Block::List { items, .. } = &ctx.list.kind else {
        return start;
    };
    let idx = items.iter().position(|item| item.span == ctx.item.span);
    start + idx.unwrap_or(0) as u64
}

/// Toggle a block quote at `at`: every line of the target block gains
/// `"> "` after its indent; inside a top-level quote the OUTERMOST `>`
/// (plus one space) is stripped from every line of the quote block.
pub fn toggle_blockquote(doc: &Document, text: &str, at: usize) -> TransformResult {
    let at = clamp_at(at, text.len());
    let Some(block) = snap_block(doc, at) else {
        return TransformResult::none_at(at);
    };
    let line = caret_line(doc, at);
    let p = line_prefix(text, line.clone());
    let lines = span_lines(doc, block.span.clone());
    let in_quote = p
        .quote_marks
        .first()
        .is_some_and(|mark| mark.start == line.start);

    let mut edits = Vec::with_capacity(lines.len());
    if in_quote {
        for l in &lines {
            let lp = line_prefix(text, l.clone());
            if let Some(mark) = lp.quote_marks.first() {
                edits.push(TextEdit::delete(mark.clone()));
            }
        }
    } else if quoteable(&block.kind) {
        for l in &lines {
            let lp = line_prefix(text, l.clone());
            edits.push(TextEdit::insert(lp.indent.end, "> "));
        }
    } else {
        return TransformResult::none_at(at);
    }
    let caret = map_offset(at, &edits, true);
    TransformResult::caret_at(edits, caret)
}

/// The block kinds a quote prefix may be added to.
fn quoteable(kind: &Block) -> bool {
    matches!(
        kind,
        Block::Paragraph(_)
            | Block::Heading { .. }
            | Block::List { .. }
            | Block::BlockQuote(_)
            | Block::Item(_)
            | Block::FootnoteDef { .. }
    )
}

/// Wrap the selection's containing block in a fenced code block (a fence
/// one longer than the block's longest backtick run, at least three) — or,
/// when the block already is a fenced code block, strip the fence lines:
/// both when the block is closed (merged into one deletion when the body
/// is empty), only the opening one when the fence is unclosed at EOF (the
/// body survives). The caret lands on the block's first content byte,
/// clamped onto the shrunken text.
pub fn make_code_block(
    doc: &Document,
    text: &str,
    selection: Range<usize>,
    lang: Option<&str>,
) -> TransformResult {
    let start = clamp_at(selection.start, text.len());
    let Some(block) = snap_block(doc, start) else {
        return TransformResult::none_at(start);
    };
    let eol = dominant_eol(text);

    if let Block::CodeBlock { body, .. } = &block.kind {
        // The opening fence is the block's first line (terminator
        // included). The closing fence, when the parser saw one, is the
        // line containing `body.end` — but for an EMPTY body the parser
        // anchors `body` at the span start, so there the closing fence is
        // simply the block's last line, and being adjacent to the opening
        // one the two deletions merge into a single range (two ranges
        // sharing the separating newline would overlap and `apply_edits`
        // would reject them). An unclosed fence (the body runs to EOF, no
        // fence line after it) has no closing line: the minimal unwrap
        // removes just the opening fence and leaves the body untouched.
        let first = first_line(doc, block.span.clone());
        let first_end = first.end + eol_after(text, first.end);
        let closing = if body.is_empty() {
            let lines = span_lines(doc, block.span.clone());
            if lines.len() >= 2 {
                lines.last().cloned()
            } else {
                None
            }
        } else {
            doc.line_range(doc.source().line_of(body.end))
                .filter(|line| line.start >= body.end && line.end <= block.span.end)
        };
        let mut edits = Vec::new();
        match closing {
            Some(line) if body.is_empty() => {
                edits.push(TextEdit::delete(first.start..line.end));
            }
            Some(line) => {
                let last_start = line.start - eol_before(text, line.start);
                edits.push(TextEdit::delete(first.start..first_end));
                edits.push(TextEdit::delete(last_start..line.end));
            }
            None => edits.push(TextEdit::delete(first.start..first_end)),
        }
        // An empty-body unwrap maps the caret past the whole (now empty)
        // buffer — clamp onto the shrunken text.
        let removed: usize = edits.iter().map(|e| e.range.len()).sum();
        let caret = map_offset(body.start, &edits, true).min(text.len() - removed);
        return TransformResult::caret_at(edits, caret);
    }

    // Wrap the containing block (a fence cannot start mid-line, so the
    // block is the unit regardless of the selection's exact width).
    let fence = "`".repeat((longest_backtick_run(&text[block.span.clone()]) + 1).max(3));
    let open = match lang {
        Some(l) => format!("{eol}{fence}{l}{eol}"),
        None => format!("{eol}{fence}{eol}"),
    };
    let close = format!("{eol}{fence}");
    let first = first_line(doc, block.span.clone());
    let content_start = line_prefix(text, first).content_start;
    let edits = vec![
        TextEdit::insert(block.span.start, open),
        TextEdit::insert(block.span.end, close),
    ];
    let caret = map_offset(content_start, &edits, true);
    TransformResult::caret_at(edits, caret)
}

/// Insert a horizontal rule after the block at `at` (`eol eol "---" eol eol`
/// so it parses as its own block); on a line owning no block, right at the
/// caret without the leading gap. The caret rests on the virtual empty
/// line after the rule.
pub fn insert_horizontal_rule(doc: &Document, text: &str, at: usize) -> TransformResult {
    let at = clamp_at(at, text.len());
    let eol = dominant_eol(text);
    let (pos, gap, _) = insert_point_after_block(doc, at, eol);
    let inserted = format!("{gap}---{eol}{eol}");
    let caret = pos + inserted.len() - eol.len();
    TransformResult::caret_at(vec![TextEdit::insert(pos, inserted)], caret)
}

/// Insert `![alt](url)` at the caret.
pub fn insert_image(
    _doc: &Document,
    text: &str,
    at: usize,
    url: &str,
    alt: &str,
) -> TransformResult {
    let at = clamp_at(at, text.len());
    let snippet = format!("![{alt}]({url})");
    TransformResult::caret_at(
        vec![TextEdit::insert(at, snippet.clone())],
        at + snippet.len(),
    )
}

/// Insert a table after the block at `at`: header (`| a | b |`), delimiter
/// (`| --- | --- |`) and `rows` empty body rows, each line ending with the
/// dominant eol and the whole thing led by `eol eol`. On a line owning no
/// block (empty document) the table lands at the caret with no eol padding.
/// The caret moves into the header's first cell.
pub fn insert_table(
    doc: &Document,
    text: &str,
    at: usize,
    rows: usize,
    cols: usize,
) -> TransformResult {
    let at = clamp_at(at, text.len());
    let eol = dominant_eol(text);
    let (pos, gap, tail) = insert_point_after_block(doc, at, eol);
    let cols = cols.max(1);
    let header: Vec<String> = (0..cols).map(|c| column_letter(c).to_string()).collect();
    let delimiter = vec!["---"; cols].join(" | ");
    let row = vec![" "; cols].join(" | ");
    let mut lines = vec![
        format!("| {} |", header.join(" | ")),
        format!("| {delimiter} |"),
    ];
    for _ in 0..rows {
        lines.push(format!("| {row} |"));
    }
    let inserted = format!("{gap}{}{tail}", lines.join(eol));
    TransformResult::caret_at(vec![TextEdit::insert(pos, inserted)], pos + gap.len() + 2)
}

/// The byte offset to insert after the block at `at` (its span end, led by
/// an `eol eol` gap and followed by one eol), or the caret itself when the
/// line owns no block (no gap, no tail).
fn insert_point_after_block(doc: &Document, at: usize, eol: &str) -> (usize, String, String) {
    match snap_block(doc, at).map(|b| b.span.end) {
        Some(end) => (end, format!("{eol}{eol}"), eol.to_string()),
        None => (at, String::new(), String::new()),
    }
}

/// Indent / outdent every line of the list item at `at`. Indenting inserts
/// `marker_width` of the item's current indent style (tabs when its indents
/// carry a tab) at each line start; outdenting removes up to that much
/// leading whitespace per line — a depth-0 item with no leading indent
/// loses its marker instead (becoming a paragraph).
pub fn indent_item(doc: &Document, text: &str, at: usize, outdent: bool) -> TransformResult {
    let at = clamp_at(at, text.len());
    let Some(ctx) = list_context_at(doc, at) else {
        return TransformResult::none_at(at);
    };
    let lines = span_lines(doc, ctx.item.span.clone());
    let prefixes: Vec<_> = lines.iter().map(|l| line_prefix(text, l.clone())).collect();
    let uses_tabs = prefixes
        .iter()
        .any(|p| text[p.indent.clone()].contains('\t'));
    let unit = if uses_tabs { "\t" } else { " " };
    let own = prefixes
        .first()
        .and_then(|p| p.marker.clone())
        .map(|(_, m)| m)
        .unwrap_or_else(|| marker_text_of(ctx.marker));
    let width = marker_width(&own);

    let mut edits = Vec::with_capacity(lines.len());
    for (i, p) in prefixes.iter().enumerate() {
        if !outdent {
            edits.push(TextEdit::insert(lines[i].start, unit.repeat(width)));
        } else {
            let indent_len = p.indent.end - p.indent.start;
            if indent_len > 0 {
                let remove = indent_len.min(width);
                edits.push(TextEdit::delete(p.indent.start..p.indent.start + remove));
            } else if i == 0 && ctx.depth == 0 {
                if let Some((range, _)) = p.marker.clone() {
                    edits.push(TextEdit::delete(range));
                }
            }
        }
    }
    let caret = map_offset(at, &edits, true);
    TransformResult::caret_at(edits, caret)
}

/// Join the block at `at` with its neighbor. Backward (Backspace at the
/// block's first visible offset): delete from the previous block's end
/// through this block's first-line content start (the blank lines and the
/// prefix between them); the caret lands on the previous block's end.
/// Forward (Delete at the block's end): the symmetric deletion through the
/// next block's first content byte. Without a neighbor: a no-op.
pub fn join_blocks(doc: &Document, text: &str, at: usize, forward: bool) -> TransformResult {
    let at = clamp_at(at, text.len());
    let blocks = doc.blocks();
    let Some(idx) = blocks
        .iter()
        .position(|b| b.span.contains(&at) || b.span.end == at)
    else {
        return TransformResult::none_at(at);
    };
    let range = if forward {
        let Some(next) = blocks.get(idx + 1) else {
            return TransformResult::none_at(at);
        };
        let content = line_prefix(text, first_line(doc, next.span.clone())).content_start;
        blocks[idx].span.end..content
    } else {
        let Some(prev) = idx.checked_sub(1).and_then(|i| blocks.get(i)) else {
            return TransformResult::none_at(at);
        };
        let content = line_prefix(text, first_line(doc, blocks[idx].span.clone())).content_start;
        prev.span.end..content
    };
    let caret = if forward {
        blocks[idx].span.end
    } else {
        blocks[idx.saturating_sub(1)].span.end
    };
    TransformResult::caret_at(vec![TextEdit::delete(range)], caret)
}

/// Split the block at `at` (Enter / Shift+Enter) with prefix inheritance.
/// A paragraph takes one eol (soft) or two (hard); a list item inherits
/// its indent and marker (bullet char kept, ordered number +1, task items
/// spawn a fresh unchecked box), while a hard Enter on an EMPTY item exits
/// the list by deleting the line's prefix (the blank line stays behind) —
/// and a zero-byte line owning no block is already that blank line, so
/// Enter there is a no-op. A quote line continues its `>` chain (soft:
/// `eol + "> "`, hard: `eol + ">" + eol + "> "`). Headings always break
/// into a following paragraph (`eol eol`); fenced code takes a bare eol;
/// a table cell never splits.
pub fn split_block(doc: &Document, text: &str, at: usize, soft: bool) -> TransformResult {
    let at = clamp_at(at, text.len());
    let eol = dominant_eol(text);
    let Some(block) = snap_block(doc, at) else {
        return TransformResult::none_at(at);
    };
    // A table cell never splits; neither does a caret on the table's
    // structural bytes (pipes, delimiter row).
    if doc.table_cell_at(at).is_some() || matches!(&block.kind, Block::Table { .. }) {
        return TransformResult::none_at(at);
    }
    // Fenced code: a bare eol, no prefix inheritance.
    if let Block::CodeBlock { body, .. } = &block.kind {
        let pos = at.clamp(body.start, body.end);
        return TransformResult::caret_at(
            vec![TextEdit::insert(pos, eol.to_string())],
            pos + eol.len(),
        );
    }

    let line = caret_line(doc, at);
    let p = line_prefix(text, line.clone());

    // A line whose first byte opens a quote chain: inherit the chain.
    if p.quote_marks
        .first()
        .is_some_and(|mark| mark.start == line.start)
    {
        if let Some((first_mark, last_mark)) = p.quote_marks.first().zip(p.quote_marks.last()) {
            let chain = text[first_mark.start..last_mark.end].to_string();
            let inserted = if soft {
                format!("{eol}{chain}")
            } else {
                let opened = chain.strip_suffix(' ').unwrap_or(&chain).to_string();
                format!("{eol}{opened}{eol}{chain}")
            };
            return TransformResult::caret_at(
                vec![TextEdit::insert(at, inserted.clone())],
                at + inserted.len(),
            );
        }
    }

    // A list item: hard Enter on an empty first line exits the list;
    // otherwise the new line inherits indent and marker.
    if let Some(ctx) = list_context_at(doc, at) {
        let first = ctx.item_first_line.clone();
        let fp = line_prefix(text, first.clone());
        let item_empty = fp.content_start >= first.end;
        if !soft && item_empty && line.start == first.start {
            let mut edits = Vec::new();
            if p.indent.start < p.indent.end {
                edits.push(TextEdit::delete(p.indent.clone()));
            }
            if let Some((range, _)) = p.marker {
                edits.push(TextEdit::delete(range));
            }
            return TransformResult::caret_at(edits, line.start);
        }
        let indent_text = text[p.indent.clone()].to_string();
        let item_marker = fp
            .marker
            .map(|(_, m)| m)
            .unwrap_or_else(|| marker_text_of(ctx.marker));
        let tail = if soft {
            " ".repeat(marker_width(&item_marker))
        } else {
            // The spawned sibling continues the numbering.
            let next = match item_marker {
                MarkerText::Ordered(n, term) => MarkerText::Ordered(n + 1, term),
                other => other,
            };
            marker_string(&next)
        };
        let inserted = format!("{eol}{indent_text}{tail}");
        return TransformResult::caret_at(
            vec![TextEdit::insert(at, inserted.clone())],
            at + inserted.len(),
        );
    }

    // Headings always break hard: the tail becomes a paragraph.
    let inserted = match &block.kind {
        Block::Heading { .. } => format!("{eol}{eol}"),
        _ if soft => eol.to_string(),
        _ => format!("{eol}{eol}"),
    };
    TransformResult::caret_at(
        vec![TextEdit::insert(at, inserted.clone())],
        at + inserted.len(),
    )
}
