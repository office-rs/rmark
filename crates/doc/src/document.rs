//! The derived read-only document: `Source` plus the top-level block tree
//! and the position-mapping APIs (spec §5.3). Rebuilt wholesale by the
//! parser on every change; nobody edits it.

use crate::block::{Alignment, Block, ListMarker, TableCell};
use crate::inline::Inline;
use crate::node::Node;
use crate::source::Source;
use crate::visible::plain_text;
use std::collections::HashMap;
use std::ops::Range;

/// Walk one block (and its children) collecting footnote reference
/// offsets. `at` is the enclosing block's span start; references inside
/// nested blocks report their own inline span start.
fn collect_footnote_refs(block: &Block, at: usize, out: &mut HashMap<usize, Vec<usize>>) {
    fn from_inlines(inlines: &[Node<Inline>], out: &mut HashMap<usize, Vec<usize>>) {
        for node in inlines {
            if let Inline::FootnoteRef {
                number: Some(n), ..
            } = &node.kind
            {
                out.entry(*n).or_default().push(node.span.start);
            }
        }
    }
    match block {
        Block::Paragraph(inlines) | Block::Heading { inlines, .. } => {
            from_inlines(inlines, out);
        }
        Block::List { items, .. } | Block::BlockQuote(items) | Block::Item(items) => {
            for item in items {
                collect_footnote_refs(&item.kind, item.span.start, out);
            }
        }
        Block::FootnoteDef { blocks, .. } => {
            for b in blocks {
                collect_footnote_refs(&b.kind, b.span.start, out);
            }
        }
        Block::Table { head, body, .. } => {
            for cell in head.iter().chain(body.iter().flatten()) {
                from_inlines(&cell.kind.inlines, out);
            }
        }
        _ => {}
    }
    let _ = at;
}

/// One outline entry of `Document::headings`.
pub struct HeadingRef<'a> {
    pub level: u8,
    pub id: &'a str,
    pub text: String,
    pub span: Range<usize>,
}

/// The list context an offset sits in (Plan E task 1): the innermost list
/// owning the innermost item around the offset, plus where that item's
/// first line ends — the bytes a transform rewrites.
pub struct ListContext<'a> {
    /// The innermost list containing the item (the list whose marker the
    /// item follows).
    pub list: &'a Node<Block>,
    /// That list's marker.
    pub marker: ListMarker,
    /// That list's tightness.
    pub tight: bool,
    /// 0 = the item sits directly in a top-level list, 1 = one list
    /// deeper, …
    pub depth: usize,
    /// The innermost `Item` block containing the offset.
    pub item: &'a Node<Block>,
    /// The item's first line, terminator excluded (`item.span.start` up to
    /// the first line terminator, or `item.span.end` when the item is a
    /// single line).
    pub item_first_line: Range<usize>,
}

/// The table cell an offset sits in (Plan E task 1), with its position and
/// the table's shape.
pub struct CellRef<'a> {
    /// The owning top-level (or nested) `Table` block.
    pub table: &'a Node<Block>,
    /// Head row is row 0 with `is_head == true`; body rows also count from
    /// 0 (body row 0 is the table's second row).
    pub row: usize,
    /// Cell column within its row.
    pub col: usize,
    /// `true` when the cell is the head row's cell.
    pub is_head: bool,
    /// The cell itself.
    pub cell: &'a Node<TableCell>,
    /// The delimiter row's per-column alignments.
    pub alignments: &'a [Alignment],
    /// Head (1) plus body rows.
    pub row_count: usize,
    /// Head row cell count.
    pub col_count: usize,
}

/// Source text + derived block tree + the anchor and footnote indexes.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    source: Source,
    blocks: Vec<Node<Block>>,
    /// Heading slug → source offset of the heading block's start.
    anchors: HashMap<String, usize>,
    /// Footnote number → source offsets of its references (source order).
    footnote_refs: HashMap<usize, Vec<usize>>,
}

impl Document {
    /// Take ownership of the source and the parsed top-level blocks; builds
    /// the anchor index. First heading wins on duplicate ids.
    pub fn new(source: Source, blocks: Vec<Node<Block>>) -> Self {
        let mut anchors = HashMap::new();
        for block in &blocks {
            if let Block::Heading { id, .. } = &block.kind {
                anchors.entry(id.clone()).or_insert(block.span.start);
            }
        }
        let mut footnote_refs: HashMap<usize, Vec<usize>> = HashMap::new();
        for block in &blocks {
            collect_footnote_refs(&block.kind, block.span.start, &mut footnote_refs);
        }
        Document {
            source,
            blocks,
            anchors,
            footnote_refs,
        }
    }

    /// The source offsets of a footnote number's references, in source
    /// order (the first one is the definition's backref target).
    pub fn footnote_refs(&self, number: usize) -> &[usize] {
        self.footnote_refs
            .get(&number)
            .map_or(&[], |refs| refs.as_slice())
    }

    pub fn source(&self) -> &Source {
        &self.source
    }

    pub fn text(&self) -> &str {
        self.source.text()
    }

    pub fn revision(&self) -> u64 {
        self.source.revision()
    }

    pub fn blocks(&self) -> &[Node<Block>] {
        &self.blocks
    }

    /// The top-level block whose span contains `offset`. Binary search by
    /// span start, then verify the offset is under the span end — gaps
    /// between blocks hold nothing.
    pub fn block_at(&self, offset: usize) -> Option<&Node<Block>> {
        let idx = self
            .blocks
            .partition_point(|block| block.span.start <= offset);
        if idx == 0 {
            return None;
        }
        let block = &self.blocks[idx - 1];
        (offset < block.span.end).then_some(block)
    }

    /// Source offset a heading slug anchors to.
    pub fn anchor_target(&self, slug: &str) -> Option<usize> {
        self.anchors.get(slug).copied()
    }

    /// The line's byte range (terminator excluded); delegates to `Source`.
    pub fn line_range(&self, line: usize) -> Option<Range<usize>> {
        self.source.line_range(line)
    }

    /// The innermost inline node whose span contains `offset`, searched
    /// through every block (paragraphs, headings, list items, quotes,
    /// footnote definitions, table cells).
    pub fn inline_at(&self, offset: usize) -> Option<(Range<usize>, &Inline)> {
        fn from_inlines(
            inlines: &[Node<Inline>],
            offset: usize,
        ) -> Option<(Range<usize>, &Inline)> {
            for node in inlines {
                if !node.span.contains(&offset) {
                    continue;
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
                    if let Some(found) = from_inlines(children, offset) {
                        return Some(found);
                    }
                }
                return Some((node.span.clone(), &node.kind));
            }
            None
        }
        fn from_blocks(blocks: &[Node<Block>], offset: usize) -> Option<(Range<usize>, &Inline)> {
            for block in blocks {
                if !block.span.contains(&offset) {
                    continue;
                }
                match &block.kind {
                    Block::Paragraph(inlines) | Block::Heading { inlines, .. } => {
                        if let Some(found) = from_inlines(inlines, offset) {
                            return Some(found);
                        }
                    }
                    Block::List { items, .. } | Block::BlockQuote(items) | Block::Item(items) => {
                        if let Some(found) = from_blocks(items, offset) {
                            return Some(found);
                        }
                    }
                    Block::FootnoteDef { blocks, .. } => {
                        if let Some(found) = from_blocks(blocks, offset) {
                            return Some(found);
                        }
                    }
                    Block::Table { head, body, .. } => {
                        for cell in head.iter().chain(body.iter().flatten()) {
                            if let Some(found) = from_inlines(&cell.kind.inlines, offset) {
                                return Some(found);
                            }
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        from_blocks(&self.blocks, offset)
    }

    /// The innermost `Link` whose span contains `offset` (children first,
    /// then the node itself), searched through every block kind.
    pub fn link_at(&self, offset: usize) -> Option<&Inline> {
        fn link_in(inlines: &[Node<Inline>], offset: usize) -> Option<&Inline> {
            for node in inlines {
                if !node.span.contains(&offset) {
                    continue;
                }
                if let Inline::Emphasis(c)
                | Inline::Strong(c)
                | Inline::Strikethrough(c)
                | Inline::Link { children: c, .. } = &node.kind
                {
                    if let Some(found) = link_in(c, offset) {
                        return Some(found);
                    }
                }
                if let Inline::Link { .. } = &node.kind {
                    return Some(&node.kind);
                }
            }
            None
        }
        fn in_blocks(blocks: &[Node<Block>], offset: usize) -> Option<&Inline> {
            for block in blocks {
                if !block.span.contains(&offset) {
                    continue;
                }
                match &block.kind {
                    Block::Paragraph(inlines) | Block::Heading { inlines, .. } => {
                        if let Some(found) = link_in(inlines, offset) {
                            return Some(found);
                        }
                    }
                    Block::List { items, .. } | Block::BlockQuote(items) | Block::Item(items) => {
                        if let Some(found) = in_blocks(items, offset) {
                            return Some(found);
                        }
                    }
                    Block::FootnoteDef { blocks, .. } => {
                        if let Some(found) = in_blocks(blocks, offset) {
                            return Some(found);
                        }
                    }
                    Block::Table { head, body, .. } => {
                        for cell in head.iter().chain(body.iter().flatten()) {
                            if let Some(found) = link_in(&cell.kind.inlines, offset) {
                                return Some(found);
                            }
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        in_blocks(&self.blocks, offset)
    }

    /// Every heading, in source order.
    pub fn headings(&self) -> Vec<HeadingRef<'_>> {
        self.blocks
            .iter()
            .filter_map(|block| {
                let Block::Heading { level, inlines, id } = &block.kind else {
                    return None;
                };
                Some(HeadingRef {
                    level: *level,
                    id,
                    text: plain_text(inlines),
                    span: block.span.clone(),
                })
            })
            .collect()
    }

    /// The inline path an offset sits on (Plan E task 1): every inline
    /// container whose span contains the offset, outermost to innermost,
    /// ending at the innermost node — a `Text`/`Code` leaf when the offset
    /// is on text, otherwise the deepest container itself (an offset on
    /// `**b`'s opening asterisks gives just the `Strong`). Nodes not
    /// containing the offset are excluded; an offset outside every inline
    /// gives an empty path.
    pub fn inline_path_at(&self, offset: usize) -> Vec<&Node<Inline>> {
        fn path_in<'a>(
            inlines: &'a [Node<Inline>],
            offset: usize,
            out: &mut Vec<&'a Node<Inline>>,
        ) {
            for node in inlines {
                if !node.span.contains(&offset) {
                    continue;
                }
                let children: Option<&Vec<Node<Inline>>> = match &node.kind {
                    Inline::Emphasis(c)
                    | Inline::Strong(c)
                    | Inline::Strikethrough(c)
                    | Inline::Link { children: c, .. }
                    | Inline::Image { alt: c, .. } => Some(c),
                    _ => None,
                };
                out.push(node);
                if let Some(children) = children {
                    path_in(children, offset, out);
                }
                return;
            }
        }
        fn from_blocks<'a>(
            blocks: &'a [Node<Block>],
            offset: usize,
            out: &mut Vec<&'a Node<Inline>>,
        ) {
            for block in blocks {
                if !block.span.contains(&offset) {
                    continue;
                }
                match &block.kind {
                    Block::Paragraph(inlines) | Block::Heading { inlines, .. } => {
                        path_in(inlines, offset, out)
                    }
                    Block::List { items, .. } | Block::BlockQuote(items) | Block::Item(items) => {
                        from_blocks(items, offset, out)
                    }
                    Block::FootnoteDef { blocks, .. } => from_blocks(blocks, offset, out),
                    Block::Table { head, body, .. } => {
                        for cell in head.iter().chain(body.iter().flatten()) {
                            path_in(&cell.kind.inlines, offset, out);
                        }
                    }
                    _ => {}
                }
            }
        }
        let mut path = Vec::new();
        from_blocks(&self.blocks, offset, &mut path);
        path
    }

    /// The innermost `Text`/`Code` node containing the offset — the last
    /// element of `inline_path_at` when it is a text leaf. `None` when the
    /// offset sits on a marker byte or outside any inline.
    pub fn text_node_at(&self, offset: usize) -> Option<&Node<Inline>> {
        let node = self.inline_path_at(offset).pop()?;
        match &node.kind {
            Inline::Text { .. } | Inline::Code { .. } => Some(node),
            _ => None,
        }
    }

    /// The list context around the offset (Plan E task 1): `None` unless
    /// the offset lies inside an `Item` of some list, wherever that list
    /// nests (top level, quote, footnote definition).
    pub fn list_context_at(&self, offset: usize) -> Option<ListContext<'_>> {
        let mut lists = Vec::new();
        let item = list_at(&self.blocks, offset, &mut lists)?;
        let list = *lists.last()?;
        let Block::List { marker, tight, .. } = &list.kind else {
            return None;
        };
        // first line of the item: up to its first terminator, excluded
        let text = self.text();
        let mut line_end = text[item.span.clone()]
            .find('\n')
            .map_or(item.span.end, |at| item.span.start + at);
        if line_end > item.span.start && text.as_bytes()[line_end - 1] == b'\r' {
            line_end -= 1;
        }
        Some(ListContext {
            list,
            marker: *marker,
            tight: *tight,
            depth: lists.len() - 1,
            item,
            item_first_line: item.span.start..line_end,
        })
    }

    /// The table cell containing the offset (Plan E task 1), with its row
    /// / column position and the table's shape. `None` outside table
    /// cells — the pipes and the delimiter row belong to no cell.
    pub fn table_cell_at(&self, offset: usize) -> Option<CellRef<'_>> {
        fn cell_in<'a>(blocks: &'a [Node<Block>], offset: usize) -> Option<CellRef<'a>> {
            for block in blocks {
                if !block.span.contains(&offset) {
                    continue;
                }
                match &block.kind {
                    Block::Table {
                        alignments,
                        head,
                        body,
                    } => {
                        let shape = (alignments.as_slice(), head.len(), body.len() + 1);
                        for (col, cell) in head.iter().enumerate() {
                            if cell.span.contains(&offset) {
                                return Some(CellRef {
                                    table: block,
                                    row: 0,
                                    col,
                                    is_head: true,
                                    cell,
                                    alignments: shape.0,
                                    row_count: shape.2,
                                    col_count: shape.1,
                                });
                            }
                        }
                        for (row, cells) in body.iter().enumerate() {
                            for (col, cell) in cells.iter().enumerate() {
                                if cell.span.contains(&offset) {
                                    return Some(CellRef {
                                        table: block,
                                        row,
                                        col,
                                        is_head: false,
                                        cell,
                                        alignments: shape.0,
                                        row_count: shape.2,
                                        col_count: shape.1,
                                    });
                                }
                            }
                        }
                    }
                    Block::List { items, .. } | Block::BlockQuote(items) | Block::Item(items) => {
                        if let Some(found) = cell_in(items, offset) {
                            return Some(found);
                        }
                    }
                    Block::FootnoteDef { blocks, .. } => {
                        if let Some(found) = cell_in(blocks, offset) {
                            return Some(found);
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        cell_in(&self.blocks, offset)
    }

    /// The top-level block owning a line (Plan E task 1): the line's first
    /// non-whitespace byte decides. A whitespace-only line — or a line
    /// whose content lands in a gap between blocks — owns nothing.
    pub fn block_of_line(&self, line: usize) -> Option<&Node<Block>> {
        let range = self.source.line_range(line)?;
        let bytes = self.source.text().as_bytes();
        let content = bytes[range.clone()]
            .iter()
            .position(|b| !b.is_ascii_whitespace())
            .map(|at| range.start + at)?;
        self.block_at(content)
    }

    /// Every caret-stop offset inside the top-level block owning `offset`
    /// (Plan E task 6): the starts, interior char boundaries and ends of
    /// the block's visible ranges — a caret may rest after the last
    /// visible character, so a range's end is a boundary too. Sorted and
    /// deduplicated; a block without visible text yields its first
    /// placeable offset (the span start). An offset no block contains — a
    /// blank-line gap or the doc-end caret past a trailing terminator —
    /// resolves to the following block, or the last one past the end.
    pub fn visible_boundaries_in_block(&self, offset: usize) -> Vec<usize> {
        let idx = self
            .blocks
            .partition_point(|block| block.span.start <= offset);
        let block = self
            .block_at(offset)
            .or_else(|| self.blocks.get(idx))
            .or_else(|| self.blocks.last());
        block.map_or_else(Vec::new, |block| self.boundaries_of(block))
    }

    /// The visible caret stops of the block a BACKWARD-facing op (Left /
    /// Backspace) treats as owning `offset`: the block containing it, else
    /// the block ending there (a span end is a legal caret on the block's
    /// last visible boundary), else — a gap caret on a blank line — the
    /// last block starting at or before the offset. Empty without blocks.
    pub fn visible_boundaries_of_own_block(&self, offset: usize) -> Vec<usize> {
        let idx = self
            .blocks
            .partition_point(|block| block.span.start <= offset);
        let block = self
            .block_at(offset)
            .or_else(|| self.blocks.iter().find(|block| block.span.end == offset))
            .or_else(|| idx.checked_sub(1).and_then(|i| self.blocks.get(i)));
        block.map_or_else(Vec::new, |block| self.boundaries_of(block))
    }

    /// The visible caret stops of one top-level block, recursion included.
    fn boundaries_of(&self, block: &Node<Block>) -> Vec<usize> {
        let mut out = Vec::new();
        collect_visible_boundaries(&block.kind, self.text(), &mut out);
        if out.is_empty() {
            return vec![block.span.start];
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// Push the visible caret stops of one block, recursing into containers
/// (list items, quotes, footnote definitions, table cells). A code block's
/// body counts as visible — the rendered code is the body text.
fn collect_visible_boundaries(block: &Block, text: &str, out: &mut Vec<usize>) {
    match block {
        Block::Paragraph(inlines) | Block::Heading { inlines, .. } => {
            inline_boundaries(inlines, text, out);
        }
        Block::List { items, .. } | Block::BlockQuote(items) | Block::Item(items) => {
            for item in items {
                collect_visible_boundaries(&item.kind, text, out);
            }
        }
        Block::FootnoteDef { blocks, .. } => {
            for block in blocks {
                collect_visible_boundaries(&block.kind, text, out);
            }
        }
        Block::Table { head, body, .. } => {
            for cell in head.iter().chain(body.iter().flatten()) {
                inline_boundaries(&cell.kind.inlines, text, out);
            }
        }
        Block::CodeBlock { body, .. } => char_boundaries(body.clone(), text, out),
        _ => {}
    }
}

/// The visible caret stops of one block's inline run set.
fn inline_boundaries(inlines: &[Node<Inline>], text: &str, out: &mut Vec<usize>) {
    let mut ranges = Vec::new();
    crate::visible::visible_ranges(inlines, &mut ranges);
    for range in ranges {
        char_boundaries(range, text, out);
    }
}

/// Start, interior char boundaries and end of one visible range.
fn char_boundaries(range: Range<usize>, text: &str, out: &mut Vec<usize>) {
    out.push(range.start);
    let mut at = range.start;
    for ch in text[range.clone()].chars() {
        at += ch.len_utf8();
        if at < range.end {
            out.push(at);
        }
    }
    out.push(range.end);
}

/// The innermost `Item` whose span contains the offset, with every `List`
/// ancestor it sits under (outermost first). Any block kind may contain
/// the offset; only a `List → Item` chain produces context.
fn list_at<'a>(
    blocks: &'a [Node<Block>],
    offset: usize,
    lists: &mut Vec<&'a Node<Block>>,
) -> Option<&'a Node<Block>> {
    for block in blocks {
        if !block.span.contains(&offset) {
            continue;
        }
        match &block.kind {
            Block::List { items, .. } => {
                lists.push(block);
                let found = list_at(items, offset, lists);
                if found.is_none() {
                    lists.pop();
                }
                if found.is_some() {
                    return found;
                }
            }
            Block::Item(children) => {
                if let Some(inner) = list_at(children, offset, lists) {
                    return Some(inner);
                }
                return Some(block);
            }
            Block::BlockQuote(children) => {
                if let Some(found) = list_at(children, offset, lists) {
                    return Some(found);
                }
            }
            Block::FootnoteDef {
                blocks: children, ..
            } => {
                if let Some(found) = list_at(children, offset, lists) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}
