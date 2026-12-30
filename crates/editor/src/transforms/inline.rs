//! Inline transforms (Plan E task 2, F-2): bold/italic/strikethrough
//! toggling, code spans, and link wrapping as pure functions over
//! `(doc, text, selection)`. Every result is a set of non-overlapping
//! `TextEdit`s plus the post-application selection; the component applies
//! them with `apply_edits` and stores `caret`/`anchor` against the
//! transformed text.

use super::result::TransformResult;
use crate::text_edit::TextEdit;
use rmark_doc::{visible_ranges, Block, Document, Inline, Node};
use std::ops::Range;

/// The inline styles a toggle covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineKind {
    Strong,
    Emphasis,
    Strikethrough,
}

impl InlineKind {
    /// Whether a tree node is of this kind.
    fn matches(self, kind: &Inline) -> bool {
        matches!(
            (self, kind),
            (Self::Strong, Inline::Strong(_))
                | (Self::Emphasis, Inline::Emphasis(_))
                | (Self::Strikethrough, Inline::Strikethrough(_))
        )
    }

    /// Source length of one delimiter pair side (`**` counts 2 bytes).
    fn delimiter_len(self) -> usize {
        match self {
            Self::Strong | Self::Strikethrough => 2,
            Self::Emphasis => 1,
        }
    }

    /// The delimiter used when the block has no same-kind node to imitate.
    fn default_delimiter(self) -> &'static str {
        match self {
            Self::Strong => "**",
            Self::Emphasis => "*",
            Self::Strikethrough => "~~",
        }
    }

    /// Every delimiter spelling the parser can produce for this kind.
    fn delimiters(self) -> &'static [&'static str] {
        match self {
            Self::Strong => &["__", "**"],
            Self::Emphasis => &["_", "*"],
            Self::Strikethrough => &["~~", "~"],
        }
    }
}

/// The delimiter style a new same-kind node in the block containing
/// `block_offset` should use: the majority source delimiter among the
/// block's existing same-kind nodes (`__` vs `**`, `*` vs `_`, `~~` vs
/// `~`); first seen wins a tie; the kind's default when there are none.
pub fn delimiter_for(doc: &Document, block_offset: usize, kind: InlineKind) -> &'static str {
    let Some(block) = doc.block_at(block_offset) else {
        return kind.default_delimiter();
    };
    let mut spans = Vec::new();
    collect_kind_spans(&block.kind, kind, &mut spans);
    let text = doc.text();
    let mut counts: Vec<(&'static str, usize)> = Vec::new();
    for span in spans {
        // Longest spelling first, so a `~~` run is never read as `~`.
        let source = &text[span.start..];
        let Some(known) = kind.delimiters().iter().find(|d| source.starts_with(**d)) else {
            continue;
        };
        match counts.iter_mut().find(|(d, _)| *d == *known) {
            Some((_, n)) => *n += 1,
            None => counts.push((known, 1)),
        }
    }
    let mut best: Option<(&'static str, usize)> = None;
    for (delimiter, n) in counts {
        // Strictly greater: the first-seen delimiter wins a tie.
        if best.is_none_or(|(_, best_n)| n > best_n) {
            best = Some((delimiter, n));
        }
    }
    best.map_or_else(|| kind.default_delimiter(), |(d, _)| d)
}

/// Toggle `kind` over `selection` (spec F-2). A selection spanning more
/// than one top-level block wraps each block's chunk separately; otherwise
/// the innermost same-kind node at the selection start (if any — a caret
/// ON a delimiter byte is in the node's span and toggles) unwraps, and
/// everything else wraps with `delimiter_for` style.
pub fn toggle_inline(
    doc: &Document,
    text: &str,
    selection: Range<usize>,
    kind: InlineKind,
) -> TransformResult {
    let selection = clamp_selection(selection, text.len());
    let chunks = selection_chunks(doc, &selection);
    if chunks.len() > 1 {
        return wrap_chunks(doc, &chunks, kind);
    }

    // Unwrap: the requested kind's node in the path at the selection start.
    // Path membership implies the caret lies within the node's span
    // (delimiters included), per the task ruling.
    let path = doc.inline_path_at(selection.start);
    if let Some(node) = path.iter().rev().find(|n| kind.matches(&n.kind)) {
        let open_len = match_delimiter_len(doc.text(), node.span.start, kind, false);
        let close_len = match_delimiter_len(doc.text(), node.span.end, kind, true);
        return unwrap_inline(node, open_len, close_len);
    }

    // Wrap: snap non-visible endpoints (on markers, in gaps) to the
    // containing block's nearest visible offsets, then insert delimiters.
    // A caret inside a block without inline content (fenced code, HTML,
    // thematic break) must not receive delimiters.
    let visible = match block_inlines_at(doc, selection.start) {
        BlockInlines::NoInlineContent => return TransformResult::none_at(selection.start),
        BlockInlines::Visible(ranges) => ranges,
        BlockInlines::NoBlock => Vec::new(),
    };
    wrap_range(doc, &selection, &visible, kind)
}

/// Toggle an inline code span (F-2). A `Code` node at the selection start
/// unwraps (its backtick runs are deleted); an empty selection inserts
/// ` `` ` with the caret between; otherwise the selection wraps in a fence
/// one longer than the longest backtick run inside it, padded with a
/// space on the inner sides when the selection itself touches a backtick.
pub fn toggle_code_span(doc: &Document, text: &str, selection: Range<usize>) -> TransformResult {
    let selection = clamp_selection(selection, text.len());

    // Unwrap: a Code leaf at the caret. The Code node's own span includes
    // its backtick runs, so a caret on a backtick is still "in code".
    if let Some(node) = doc.text_node_at(selection.start) {
        if let Inline::Code { content_span, .. } = &node.kind {
            let mut edits = Vec::new();
            let open = node.span.start..content_span.start;
            let close = content_span.end..node.span.end;
            if open.start < open.end {
                edits.push(TextEdit::delete(open));
            }
            if close.start < close.end {
                edits.push(TextEdit::delete(close));
            }
            let anchor = map_offset(content_span.start, &edits, true);
            let caret = map_offset(content_span.end, &edits, false);
            return TransformResult {
                edits,
                caret: caret.max(anchor),
                anchor: Some(anchor),
            };
        }
    }

    // A caret inside a block without inline content (fenced code, HTML)
    // must not receive a fence pair — neither for the empty-selection
    // insert nor for the wrap below.
    if matches!(
        block_inlines_at(doc, selection.start),
        BlockInlines::NoInlineContent
    ) {
        return TransformResult::none_at(selection.start);
    }

    if selection.is_empty() {
        let edits = vec![TextEdit::insert(selection.start, "``")];
        return TransformResult {
            edits,
            caret: selection.start + 2,
            anchor: None,
        };
    }

    // Wrap: fence length = longest backtick run inside the selection + 1.
    let inner = &text[selection.clone()];
    let fence_len = longest_backtick_run(inner) + 1;
    let fence = "`".repeat(fence_len);
    // A selection whose first or last byte is a backtick would fuse with
    // the fence — pad the inner sides with one space each.
    let padded = inner.starts_with('`') || inner.ends_with('`');
    let left = if padded {
        format!("{fence} ")
    } else {
        fence.clone()
    };
    let right = if padded { format!(" {fence}") } else { fence };

    let edits = vec![
        TextEdit::insert(selection.start, left),
        TextEdit::insert(selection.end, right),
    ];
    TransformResult {
        caret: map_offset(selection.end, &edits, false),
        anchor: Some(map_offset(selection.start, &edits, true)),
        edits,
    }
}

/// Wrap the selection in a link: `[sel](url)` with an optional
/// double-quoted title. An empty selection inserts `[](url)` with the
/// caret after the `[`. A target inside a block without inline content
/// (fenced code, HTML) no-ops with the caret unchanged.
pub fn wrap_link(
    doc: &Document,
    text: &str,
    selection: Range<usize>,
    url: &str,
    title: Option<&str>,
) -> TransformResult {
    let selection = clamp_selection(selection, text.len());
    let suffix = match title {
        Some(title) => format!("]({url} \"{title}\")"),
        None => format!("]({url})"),
    };
    // A caret inside a block without inline content (fenced code, HTML)
    // must not receive link syntax.
    if matches!(
        block_inlines_at(doc, selection.start),
        BlockInlines::NoInlineContent
    ) {
        return TransformResult::none_at(selection.start);
    }
    if selection.is_empty() {
        // "[](url)" — the suffix already starts at the `]`.
        let edits = vec![TextEdit::insert(
            selection.start,
            format!("[]{}", &suffix[1..]),
        )];
        return TransformResult {
            caret: selection.start + 1,
            anchor: None,
            edits,
        };
    }
    let edits = vec![
        TextEdit::insert(selection.start, "["),
        TextEdit::insert(selection.end, suffix),
    ];
    TransformResult {
        caret: map_offset(selection.end, &edits, false),
        anchor: Some(map_offset(selection.start, &edits, true)),
        edits,
    }
}

/// Unwrap a same-kind node: delete its opening and closing delimiter runs
/// (`open_len` / `close_len` bytes at each end of the span — a `~y~`
/// strikethrough carries one byte per side even though the kind's canonical
/// delimiter is `~~`); the result selection is the surviving visible
/// content range mapped through the deletions.
fn unwrap_inline(node: &Node<Inline>, open_len: usize, close_len: usize) -> TransformResult {
    let open = node.span.start..(node.span.start + open_len).min(node.span.end);
    let close = node.span.end.saturating_sub(close_len)..node.span.end;
    let edits = vec![TextEdit::delete(open), TextEdit::delete(close)];
    let content = content_range_of(node, open_len, close_len);
    let anchor = map_offset(content.start, &edits, true);
    let caret = map_offset(content.end, &edits, false);
    TransformResult {
        // A node with no visible content (`****`) maps to an inverted
        // range; collapse instead of producing anchor > caret.
        caret: caret.max(anchor),
        anchor: Some(anchor),
        edits,
    }
}

/// Wrap each cross-block chunk in its own block's delimiter style; the
/// result selection spans the internal text of all wrapped chunks.
fn wrap_chunks(doc: &Document, chunks: &[Range<usize>], kind: InlineKind) -> TransformResult {
    let mut edits = Vec::new();
    let mut first_start: Option<usize> = None;
    let mut last_end = 0;
    for chunk in chunks {
        // A chunk inside a block without inline content (fenced code,
        // HTML, thematic break) is skipped: no delimiters may land there.
        let visible = match block_inlines_at(doc, chunk.start) {
            BlockInlines::Visible(ranges) => ranges,
            BlockInlines::NoInlineContent | BlockInlines::NoBlock => continue,
        };
        let start = snap_to_visible(chunk.start, &visible, false);
        let end = snap_to_visible(chunk.end, &visible, true);
        if start >= end {
            continue;
        }
        let delimiter = delimiter_for(doc, start, kind);
        edits.push(TextEdit::insert(start, delimiter));
        edits.push(TextEdit::insert(end, delimiter));
        if first_start.is_none() {
            first_start = Some(start);
        }
        last_end = end;
    }
    let Some(first_start) = first_start else {
        return TransformResult::none_at(chunks.first().map_or(0, |c| c.start));
    };
    let anchor = map_offset(first_start, &edits, true);
    let caret = map_offset(last_end, &edits, false);
    TransformResult {
        caret: caret.max(anchor),
        anchor: Some(anchor),
        edits,
    }
}

/// Wrap one already-snapped-or-visible range with `kind`'s delimiter.
fn wrap_range(
    doc: &Document,
    selection: &Range<usize>,
    visible: &[Range<usize>],
    kind: InlineKind,
) -> TransformResult {
    let start = snap_to_visible(selection.start, visible, false);
    let end = snap_to_visible(selection.end, visible, true);
    let delimiter = delimiter_for(doc, start, kind);
    if start == end {
        // Nothing visible to wrap: insert a delimiter pair with the caret
        // between (both inserts share the point, so the offset mapping
        // above cannot express this caret).
        let edits = vec![
            TextEdit::insert(start, delimiter),
            TextEdit::insert(start, delimiter),
        ];
        return TransformResult {
            caret: start + delimiter.len(),
            anchor: None,
            edits,
        };
    }
    let edits = vec![
        TextEdit::insert(start, delimiter),
        TextEdit::insert(end, delimiter),
    ];
    TransformResult {
        caret: map_offset(end, &edits, false),
        anchor: Some(map_offset(start, &edits, true)),
        edits,
    }
}

/// The selection's intersections with the top-level blocks, in source
/// order. More than one chunk means the selection crosses a block gap.
fn selection_chunks(doc: &Document, selection: &Range<usize>) -> Vec<Range<usize>> {
    let mut chunks = Vec::new();
    for block in doc.blocks() {
        let start = block.span.start.max(selection.start);
        let end = block.span.end.min(selection.end);
        if start < end {
            chunks.push(start..end);
        }
    }
    chunks
}

/// The inline-bearing state of the offset's containing top-level block.
enum BlockInlines {
    /// The offset owns no block (blank line, inter-block gap): nothing
    /// constrains a transform there.
    NoBlock,
    /// The block carries no visible inline content (fenced code block,
    /// HTML block, thematic break, an image-only run): a transform must
    /// not insert into it.
    NoInlineContent,
    /// The block's visible source ranges, non-empty.
    Visible(Vec<Range<usize>>),
}

fn block_inlines_at(doc: &Document, offset: usize) -> BlockInlines {
    let Some(block) = doc.block_at(offset) else {
        return BlockInlines::NoBlock;
    };
    let mut ranges = Vec::new();
    push_block_visible(&block.kind, &mut ranges);
    if ranges.is_empty() {
        BlockInlines::NoInlineContent
    } else {
        BlockInlines::Visible(ranges)
    }
}

/// Push the visible ranges of every inline run a block kind carries.
fn push_block_visible(block: &Block, out: &mut Vec<Range<usize>>) {
    match block {
        Block::Paragraph(inlines) | Block::Heading { inlines, .. } => visible_ranges(inlines, out),
        Block::List { items, .. } | Block::BlockQuote(items) | Block::Item(items) => {
            for item in items {
                push_block_visible(&item.kind, out);
            }
        }
        Block::FootnoteDef { blocks, .. } => {
            for block in blocks {
                push_block_visible(&block.kind, out);
            }
        }
        Block::Table { head, body, .. } => {
            for cell in head.iter().chain(body.iter().flatten()) {
                visible_ranges(&cell.kind.inlines, out);
            }
        }
        _ => {}
    }
}

/// Collect the spans of every same-kind node in a block, however nested
/// (through list items, table cells, links, emphasis).
fn collect_kind_spans(block: &Block, kind: InlineKind, out: &mut Vec<Range<usize>>) {
    match block {
        Block::Paragraph(inlines) | Block::Heading { inlines, .. } => {
            collect_kind_in_inlines(inlines, kind, out);
        }
        Block::List { items, .. } | Block::BlockQuote(items) | Block::Item(items) => {
            for item in items {
                collect_kind_spans(&item.kind, kind, out);
            }
        }
        Block::FootnoteDef { blocks, .. } => {
            for block in blocks {
                collect_kind_spans(&block.kind, kind, out);
            }
        }
        Block::Table { head, body, .. } => {
            for cell in head.iter().chain(body.iter().flatten()) {
                collect_kind_in_inlines(&cell.kind.inlines, kind, out);
            }
        }
        _ => {}
    }
}

fn collect_kind_in_inlines(
    inlines: &[Node<Inline>],
    kind: InlineKind,
    out: &mut Vec<Range<usize>>,
) {
    for node in inlines {
        if kind.matches(&node.kind) {
            out.push(node.span.clone());
        }
        let children: Option<&Vec<Node<Inline>>> = match &node.kind {
            Inline::Emphasis(c)
            | Inline::Strong(c)
            | Inline::Strikethrough(c)
            | Inline::Link { children: c, .. }
            | Inline::Image { alt: c, .. } => Some(c),
            _ => None,
        };
        if let Some(children) = children {
            collect_kind_in_inlines(children, kind, out);
        }
    }
}

/// The range a node's unwrapping leaves selected: its visible content
/// (first visible start .. last visible end), or the span minus the
/// delimiter runs when the node carries no visible content.
fn content_range_of(node: &Node<Inline>, open_len: usize, close_len: usize) -> Range<usize> {
    let mut ranges = Vec::new();
    if let Inline::Emphasis(children) | Inline::Strong(children) | Inline::Strikethrough(children) =
        &node.kind
    {
        visible_ranges(children, &mut ranges);
    }
    if let (Some(first), Some(last)) = (ranges.first(), ranges.last()) {
        return first.start..last.end;
    }
    node.span.start + open_len..node.span.end.saturating_sub(close_len)
}

/// The delimiter run length a node actually carries at `offset` (its span
/// start for the opening side, its span end for the closing side): the
/// longest recognized spelling matching the source bytes, falling back to
/// the kind's canonical length.
fn match_delimiter_len(text: &str, offset: usize, kind: InlineKind, close: bool) -> usize {
    let at = offset.min(text.len());
    let matches = |spelling: &str| -> bool {
        if close {
            at >= spelling.len() && &text[at - spelling.len()..at] == spelling
        } else {
            text[at..].starts_with(spelling)
        }
    };
    kind.delimiters()
        .iter()
        .find(|d| matches(d))
        .map_or(kind.delimiter_len(), |d| d.len())
}

/// The longest run of consecutive backticks in `text` (0 when none).
fn longest_backtick_run(text: &str) -> usize {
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

/// Snap `offset` to the nearest visible offset. An offset already inside
/// a visible range stays. Otherwise, forward first: the smallest visible
/// offset at or after `offset`; then back: the largest visible offset
/// before it (for an exclusive range end, a visible range's end boundary
/// itself is acceptable — nothing visible is skipped).
fn snap_to_visible(offset: usize, visible: &[Range<usize>], is_end: bool) -> usize {
    if visible.is_empty() || visible.iter().any(|r| r.contains(&offset)) {
        return offset;
    }
    if is_end {
        if let Some(max_end) = visible.iter().map(|r| r.end).max() {
            if offset >= max_end {
                return max_end;
            }
        }
    } else if let Some(min_start) = visible.iter().map(|r| r.start).min() {
        if offset <= min_start {
            return min_start;
        }
    }
    let forward = visible
        .iter()
        .filter(|r| r.end > offset)
        .map(|r| r.start.max(offset))
        .min();
    if let Some(at) = forward {
        return at;
    }
    let backward = visible
        .iter()
        .filter(|r| r.start < offset)
        .map(|r| if is_end { r.end.min(offset) } else { r.end - 1 })
        .max();
    backward.unwrap_or(offset)
}

/// Map a pre-application offset to the post-application text. `at_or_before`
/// selects the convention for an edit boundary landing exactly on the
/// offset: `true` places the offset AFTER the edit's new text (a
/// selection's anchored start moves past an inserted prefix), `false`
/// keeps it BEFORE (an exclusive end stays ahead of an inserted suffix).
fn map_offset(offset: usize, edits: &[TextEdit], at_or_before: bool) -> usize {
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

/// Clamp a caller-supplied selection onto the buffer.
fn clamp_selection(selection: Range<usize>, len: usize) -> Range<usize> {
    let start = selection.start.min(len);
    let end = selection.end.clamp(start, len);
    start..end
}
