//! The derived read-only document: `Source` plus the top-level block tree
//! and the position-mapping APIs (spec §5.3). Rebuilt wholesale by the
//! parser on every change; nobody edits it.

use crate::block::Block;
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
            if let Inline::FootnoteRef { number: Some(n), .. } = &node.kind {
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
        fn from_inlines(inlines: &[Node<Inline>], offset: usize) -> Option<(Range<usize>, &Inline)> {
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
}
