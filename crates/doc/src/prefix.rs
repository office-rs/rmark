//! Line-prefix parsing for the structured transforms (Plan E task 1): what
//! a single source line starts with — indent, list marker (with optional
//! GFM task box), a `>` quote chain, an ATX heading run — and where the
//! line's own content begins. Pure functions over raw text; they never
//! touch the derived tree.

use crate::block::{Block, ListMarker};
use crate::document::Document;
use crate::node::Node;
use std::ops::Range;

/// The list marker a line starts with, in source spelling. `Task` carries
/// the enclosing bullet (the checkbox state rides along); ordered tasks
/// (`1. [ ]`) are not represented — the transforms that need one can
/// combine `Ordered` with the box range themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerText {
    Bullet(char),
    Ordered(u64, char),
    Task(bool, char),
}

/// What a line starts with. The `line` argument of `line_prefix` is the
/// line's byte range EXCLUDING its terminator, and every range reported
/// here is ABSOLUTE — a byte range into `text`, never line-relative.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinePrefix {
    /// The line's leading whitespace (spaces and tabs); a zero-length
    /// range when the line starts at content.
    pub indent: Range<usize>,
    /// The list marker including its trailing space — and, for a task, the
    /// `[ ]`/`[x]` box plus its own trailing space.
    pub marker: Option<(Range<usize>, MarkerText)>,
    /// One range per `>` of a quote chain, each covering the `>` plus one
    /// following space when present.
    pub quote_marks: Vec<Range<usize>>,
    /// The ATX heading prefix: the `#`-run (1..=6) plus the spaces up to
    /// the content start.
    pub heading: Option<Range<usize>>,
    /// Absolute offset where the line's own content begins.
    pub content_start: usize,
}

/// Parse what `line` (a byte range into `text`, terminator excluded)
/// starts with. The stages run in a fixed order — indent, list marker
/// (with optional task box), quote chain, ATX heading — so `- > x` reports
/// marker then quote; a `>` before a possible marker (`> - x`) therefore
/// reports quotes only.
pub fn line_prefix(text: &str, line: Range<usize>) -> LinePrefix {
    let bytes = text.as_bytes();
    let end = line.end.min(text.len());
    let mut at = line.start.min(end);

    // 1. indent: leading spaces and tabs
    let indent_start = at;
    while at < end && (bytes[at] == b' ' || bytes[at] == b'\t') {
        at += 1;
    }
    let indent = indent_start..at;

    // 2. list marker, with optional task box
    let marker = parse_marker(text, bytes, &mut at, end);

    // 3. quote chain: repeated `>`, each taking one following space
    let mut quote_marks = Vec::new();
    while at < end && bytes[at] == b'>' {
        let start = at;
        at += 1;
        if at < end && bytes[at] == b' ' {
            at += 1;
        }
        quote_marks.push(start..at);
    }

    // 4. ATX heading: a 1..=6 `#`-run followed by spaces (or the line end)
    let mut heading = None;
    if at < end && bytes[at] == b'#' {
        let run_start = at;
        let mut after_run = at;
        let mut level = 0usize;
        while after_run < end && bytes[after_run] == b'#' {
            after_run += 1;
            level += 1;
        }
        if level <= 6 {
            let mut content = after_run;
            while content < end && bytes[content] == b' ' {
                content += 1;
            }
            // an ATX run needs a space after it, or the line ends right
            // here (`#` alone is an empty heading)
            if content > after_run || content == end {
                heading = Some(run_start..content);
                at = content;
            }
        }
    }

    LinePrefix {
        indent,
        marker,
        quote_marks,
        heading,
        content_start: at,
    }
}

/// Parse the list marker at `at` and advance past it; `None` (with `at`
/// untouched) when the line does not start with one there.
fn parse_marker(
    text: &str,
    bytes: &[u8],
    at: &mut usize,
    end: usize,
) -> Option<(Range<usize>, MarkerText)> {
    let start = *at;
    if start >= end {
        return None;
    }
    // the marker token: a bullet char, or digits plus `.` / `)`
    let mut pos = start;
    let ordered: Option<(u64, char)>;
    let bullet: Option<char> = match bytes[pos] {
        b @ (b'-' | b'*' | b'+') => {
            pos += 1;
            ordered = None;
            Some(b as char)
        }
        b if b.is_ascii_digit() => {
            while pos < end && bytes[pos].is_ascii_digit() {
                pos += 1;
            }
            // the terminator byte must lie on this line
            if pos >= end || (bytes[pos] != b'.' && bytes[pos] != b')') {
                return None;
            }
            ordered = Some((text[start..pos].parse().ok()?, bytes[pos] as char));
            pos += 1;
            None
        }
        _ => return None,
    };

    // a marker needs a following space, or the line ends right here
    if pos < end && bytes.get(pos) == Some(&b' ') {
        pos += 1;
    } else if pos != end {
        return None;
    }

    // optional GFM task box (`[ ]`, `[x]`, `[X]`) after the marker's space
    if bullet.is_some()
        && pos + 3 <= end
        && bytes[pos] == b'['
        && matches!(bytes[pos + 1], b' ' | b'x' | b'X')
        && bytes[pos + 2] == b']'
    {
        let box_end = pos + 3;
        if box_end == end || bytes[box_end] == b' ' {
            let checked = bytes[pos + 1] != b' ';
            pos = box_end;
            if pos < end && bytes.get(pos) == Some(&b' ') {
                pos += 1;
            }
            *at = pos;
            let marker = MarkerText::Task(checked, bullet.unwrap_or('-'));
            return Some((start..pos, marker));
        }
    }

    // the marker's range covers its trailing space (an end-of-line marker
    // without one keeps the bare token)
    *at = pos;
    let marker = match ordered {
        Some((n, term)) => MarkerText::Ordered(n, term),
        None => MarkerText::Bullet(bullet.unwrap_or('-')),
    };
    Some((start..pos, marker))
}

/// The marker's canonical width, trailing space included — the offset
/// delta an inserted marker costs, and the continuation-indent column.
/// A task marker is the full `- [x] ` prefix (bullet width + box).
pub fn marker_width(m: &MarkerText) -> usize {
    match m {
        MarkerText::Bullet(_) => 2,
        MarkerText::Ordered(n, _) => n.to_string().len() + 2,
        MarkerText::Task(_, bullet) => marker_width(&MarkerText::Bullet(*bullet)) + 4,
    }
}

/// The document's line terminator as a string: `"\r\n"` when CRLF
/// terminators strictly outnumber lone LFs, `"\n"` otherwise (the same
/// rule `Source::dominant_line_ending` applies).
pub fn dominant_eol(text: &str) -> &'static str {
    let bytes = text.as_bytes();
    let mut lf = 0usize;
    let mut crlf = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
            crlf += 1;
            i += 2;
        } else {
            if bytes[i] == b'\n' {
                lf += 1;
            }
            i += 1;
        }
    }
    if crlf > lf {
        "\r\n"
    } else {
        "\n"
    }
}

/// The list marker to offer when a transform makes the block at `offset`
/// join a list. An offset inside a list reports the innermost owning
/// list's marker — `- x\n\n- y` is one loose top-level list, so the second
/// item's "adjacent" marker is its own list's. Otherwise the top-level
/// blocks immediately before and after the block containing `offset` (or,
/// on a line owning no block, around the gap) are checked, previous block
/// first; a neighboring `List` lends its marker.
pub fn adjacent_list_marker(doc: &Document, offset: usize) -> Option<ListMarker> {
    if let Some(ctx) = doc.list_context_at(offset) {
        return Some(ctx.marker);
    }
    let blocks = doc.blocks();
    let idx = blocks.partition_point(|block| block.span.start <= offset);
    let containing = idx
        .checked_sub(1)
        .and_then(|i| blocks.get(i))
        .filter(|block| offset < block.span.end);
    // the neighbors of the containing block, or of the gap itself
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
        Block::List { marker, .. } => Some(*marker),
        _ => None,
    };
    before
        .and_then(marker_of)
        .or_else(|| after.and_then(marker_of))
}
