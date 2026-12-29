//! Block-level payloads of the derived tree (spec §5.3). Shape decided by
//! the plan (2026-12-29 core pipeline, Task 3 Interfaces): lists nest via
//! `Item`, tables keep head/body apart, footnote definitions carry their
//! resolved number.

use crate::inline::Inline;
use crate::node::Node;
use std::ops::Range;

/// List bullet shape. `Unordered` keeps the marker byte actually used
/// (`-`, `*`, `+`); `Ordered` keeps the start number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListMarker {
    Unordered(char),
    Ordered { start: u64 },
}

/// Table column alignment (from the delimiter row).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alignment {
    None,
    Left,
    Center,
    Right,
}

/// Which frontmatter fence the block uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetadataKind {
    Yaml,
    Pluses,
}

/// One table cell: the visible inlines only (the parser already dropped the
/// `|` pipes and padding).
#[derive(Debug, Clone, PartialEq)]
pub struct TableCell {
    pub inlines: Vec<Node<Inline>>,
}

/// Top-level and nested block payloads. Everything nests through
/// `Node<Block>` so every block keeps its source span.
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Paragraph(Vec<Node<Inline>>),
    Heading {
        level: u8,
        inlines: Vec<Node<Inline>>,
        id: String,
    },
    CodeBlock {
        lang: Option<String>,
        /// Byte range of the code body (between the fences), excluding the
        /// fence lines themselves.
        body: Range<usize>,
    },
    List {
        marker: ListMarker,
        tight: bool,
        /// Every item's kind is `Item`.
        items: Vec<Node<Block>>,
    },
    Item(Vec<Node<Block>>),
    BlockQuote(Vec<Node<Block>>),
    Table {
        alignments: Vec<Alignment>,
        head: Vec<Node<TableCell>>,
        body: Vec<Vec<Node<TableCell>>>,
    },
    ThematicBreak,
    HtmlBlock,
    Frontmatter {
        kind: MetadataKind,
    },
    FootnoteDef {
        label: String,
        number: usize,
        blocks: Vec<Node<Block>>,
    },
}
