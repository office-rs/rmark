//! The builder's frame stack: one open container per open pulldown tag.
//! Block frames carry block payloads; inline frames carry inline children;
//! the two never mix on the same frame.

use std::ops::Range;

use rmark_doc::{Alignment, Block, Inline, Node, TableCell};

/// One open container. Block frames carry block payloads; inline frames
/// carry inline children; the two never mix on the same frame.
pub(crate) enum Frame {
    Paragraph {
        inlines: Vec<Node<Inline>>,
        start: usize,
        end: usize,
    },
    Heading {
        level: u8,
        inlines: Vec<Node<Inline>>,
        id: Option<String>,
        span: Range<usize>,
    },
    CodeBlock {
        lang: Option<String>,
        body: Option<Range<usize>>,
        span: Range<usize>,
    },
    List {
        ordered: Option<u64>,
        saw_paragraph: bool,
        items: Vec<Node<Block>>,
        span: Range<usize>,
    },
    Item {
        blocks: Vec<Node<Block>>,
        inlines: Vec<Node<Inline>>,
        saw_paragraph: bool,
        span: Range<usize>,
    },
    Quote {
        blocks: Vec<Node<Block>>,
        inlines: Vec<Node<Inline>>,
        span: Range<usize>,
    },
    Footnote {
        label: String,
        number: usize,
        blocks: Vec<Node<Block>>,
        inlines: Vec<Node<Inline>>,
        span: Range<usize>,
    },
    Table {
        alignments: Vec<Alignment>,
        head: Option<Vec<Node<TableCell>>>,
        row: Vec<Node<TableCell>>,
        rows: Vec<Vec<Node<TableCell>>>,
        in_head: bool,
        span: Range<usize>,
    },
    Cell {
        inlines: Vec<Node<Inline>>,
        span: Range<usize>,
    },
    /// Emphasis / Strong / Strikethrough.
    Styled {
        inline: Inline,
        children: Vec<Node<Inline>>,
        span: Range<usize>,
    },
    Link {
        dest: String,
        title: Option<String>,
        dest_span: Range<usize>,
        children: Vec<Node<Inline>>,
        span: Range<usize>,
    },
    Image {
        dest: String,
        title: Option<String>,
        dest_span: Range<usize>,
        alt: Vec<Node<Inline>>,
        span: Range<usize>,
    },
    /// Swallows the events of a block that was closed at `Start` time
    /// (frontmatter, html block): nothing inside becomes a node.
    Swallow,
}

impl Frame {
    /// Where leaf inlines land (`None` for swallowers and block-only
    /// containers).
    pub(crate) fn inlines_mut(&mut self) -> Option<&mut Vec<Node<Inline>>> {
        match self {
            Frame::Paragraph { inlines, .. }
            | Frame::Heading { inlines, .. }
            | Frame::Item { inlines, .. }
            | Frame::Quote { inlines, .. }
            | Frame::Footnote { inlines, .. }
            | Frame::Cell { inlines, .. }
            | Frame::Styled { children: inlines, .. }
            | Frame::Link { children: inlines, .. }
            | Frame::Image { alt: inlines, .. } => Some(inlines),
            Frame::CodeBlock { .. }
            | Frame::List { .. }
            | Frame::Table { .. }
            | Frame::Swallow => None,
        }
    }

    /// Widen the frame's span to cover `range` (children extend it).
    pub(crate) fn cover(&mut self, range: &Range<usize>) {
        match self {
            Frame::Paragraph { start, end, .. } => {
                *start = (*start).min(range.start);
                *end = (*end).max(range.end);
            }
            Frame::Heading { span, .. }
            | Frame::CodeBlock { span, .. }
            | Frame::List { span, .. }
            | Frame::Item { span, .. }
            | Frame::Quote { span, .. }
            | Frame::Footnote { span, .. }
            | Frame::Table { span, .. }
            | Frame::Cell { span, .. }
            | Frame::Styled { span, .. }
            | Frame::Link { span, .. }
            | Frame::Image { span, .. } => {
                span.start = span.start.min(range.start);
                span.end = span.end.max(range.end);
            }
            Frame::Swallow => {}
        }
    }

    /// Where finished child blocks land.
    pub(crate) fn blocks_mut(&mut self) -> Option<&mut Vec<Node<Block>>> {
        match self {
            Frame::Item { blocks, .. }
            | Frame::Quote { blocks, .. }
            | Frame::Footnote { blocks, .. }
            | Frame::List { items: blocks, .. } => Some(blocks),
            _ => None,
        }
    }
}

