//! The laid block tree: one `LaidBlock` per source top-level block, its
//! rectangle and its laid content. Task 9 lands Paragraph and Heading;
//! lists, quotes, code, tables, images and footnotes arrive in Task 10/11
//! (their layout structs exist here so later tasks don't move types).

use crate::text_block::{HitTest, TextBlock};
use crate::types::Rect;
use std::ops::Range;

/// A code block's laid content: lines never wrap; the flat text covers
/// the whole code body (per-line pieces appended) so hit tests and
/// rect_of map back to source offsets.
#[derive(Debug, Clone, PartialEq)]
pub struct CodeBlockLayout {
    pub rect: Rect,
    pub lines: Vec<crate::place::PlacedLine>,
    pub lang: Option<String>,
    pub flat: crate::inline::FlatText,
}

/// A laid list: laid items, marker lines, task checkboxes and the
/// nesting depth. `marker_flat` carries the marker glyphs ("•"/"1.") so
/// the renderer can paint and the digest can fold them.
#[derive(Debug, Clone, PartialEq)]
pub struct ListLayout {
    pub items: Vec<LaidBlock>,
    pub markers: Vec<crate::place::PlacedLine>,
    pub marker_flat: crate::inline::FlatText,
    pub checkboxes: Vec<Option<Rect>>,
    /// Per-item checked flag (task items only; mirrors `checkboxes`).
    pub checkbox_checked: Vec<bool>,
    pub depth: usize,
}

/// A laid table: columns (x, width, alignment) and rows of laid cells.
#[derive(Debug, Clone, PartialEq)]
pub struct TableLayout {
    pub rect: Rect,
    pub columns: Vec<ColumnLayout>,
    pub rows: Vec<RowLayout>,
}

/// One column's x offset, width and alignment.
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnLayout {
    pub x: f32,
    pub width: f32,
    pub align: rmark_doc::Alignment,
}

/// One row: its rectangle, the laid cells (paragraphs) and the head flag.
#[derive(Debug, Clone, PartialEq)]
pub struct RowLayout {
    pub rect: Rect,
    pub cells: Vec<LaidBlock>,
    pub is_head: bool,
}

/// A laid image (Task 10 fills the layout).
#[derive(Debug, Clone, PartialEq)]
pub struct ImageLayout {
    pub rect: Rect,
    pub alt: Option<crate::place::PlacedLine>,
    pub url: String,
    pub intrinsic: Option<(u32, u32)>,
}

/// The laid content of one block.
#[derive(Debug, Clone, PartialEq)]
pub enum BlockContent {
    Paragraph(TextBlock),
    Heading {
        level: u8,
        text: TextBlock,
    },
    Code(CodeBlockLayout),
    List(ListLayout),
    Quote {
        border: Rect,
        children: Vec<LaidBlock>,
    },
    Table(TableLayout),
    Rule {
        line: Rect,
    },
    Image(ImageLayout),
    Footnote {
        number: usize,
        children: Vec<LaidBlock>,
        backref: Option<usize>,
        /// The laid "{n}." marker line (renderer paints it muted).
        marker: Option<crate::place::PlacedLine>,
        marker_flat: crate::inline::FlatText,
    },
    Html(CodeBlockLayout),
    /// The LivePreview focus block: its source lines, one `LaidBlock`
    /// each in source-mode style. Lines share the block's document x0
    /// and carry a LOCAL y (top = 0); the parent block's rect carries
    /// the document offset (see `source_mode::layout_source_lines`).
    SourceBlock(Vec<LaidBlock>),
    /// Not laid out (unknown kind, or hidden by LayoutOptions).
    Hidden,
    /// Not yet laid out (progressive layout tail).
    Pending,
}

/// One source block's layout: its source span, rectangle and content.
#[derive(Debug, Clone, PartialEq)]
pub struct LaidBlock {
    pub span: Range<usize>,
    pub rect: Rect,
    pub content: BlockContent,
}

impl HitTest for LaidBlock {
    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        if !self.rect.contains(x, y) {
            return None;
        }
        match &self.content {
            BlockContent::Paragraph(text) | BlockContent::Heading { text, .. } => text.hit(x, y),
            BlockContent::Code(code) | BlockContent::Html(code) => code.hit(x, y),
            BlockContent::List(list) => list.items.iter().find_map(|item| item.hit(x, y)),
            BlockContent::Quote { children, .. } | BlockContent::Footnote { children, .. } => {
                children.iter().find_map(|child| child.hit(x, y))
            }
            BlockContent::SourceBlock(children) => {
                // The lines are local to the block's top edge.
                let local_y = y - self.rect.y0;
                children.iter().find_map(|child| child.hit(x, local_y))
            }
            BlockContent::Table(table) => table.hit(x, y),
            BlockContent::Image(_)
            | BlockContent::Rule { .. }
            | BlockContent::Hidden
            | BlockContent::Pending => None,
        }
    }

    fn rect_of(&self, source: usize) -> Option<Rect> {
        match &self.content {
            BlockContent::Paragraph(text) | BlockContent::Heading { text, .. } => {
                text.rect_of(source)
            }
            BlockContent::Code(code) | BlockContent::Html(code) => code.rect_of(source),
            BlockContent::List(list) => list.items.iter().find_map(|item| item.rect_of(source)),
            BlockContent::Quote { children, .. } | BlockContent::Footnote { children, .. } => {
                children.iter().find_map(|child| child.rect_of(source))
            }
            BlockContent::SourceBlock(children) => {
                // Local child rects shift back into document coordinates.
                let top = self.rect.y0;
                children.iter().find_map(|child| {
                    child
                        .rect_of(source)
                        .map(|rect| Rect::new(rect.x0, rect.y0 + top, rect.x1, rect.y1 + top))
                })
            }
            BlockContent::Table(table) => table.rect_of(source),
            BlockContent::Image(_)
            | BlockContent::Rule { .. }
            | BlockContent::Hidden
            | BlockContent::Pending => None,
        }
    }

    fn line_rects(&self, range: &Range<usize>) -> Vec<Rect> {
        match &self.content {
            BlockContent::Paragraph(text) | BlockContent::Heading { text, .. } => {
                text.line_rects(range)
            }
            BlockContent::Code(code) | BlockContent::Html(code) => code.line_rects(range),
            BlockContent::List(list) => list
                .items
                .iter()
                .flat_map(|item| item.line_rects(range))
                .collect(),
            BlockContent::Quote { children, .. } | BlockContent::Footnote { children, .. } => {
                children
                    .iter()
                    .flat_map(|child| child.line_rects(range))
                    .collect()
            }
            BlockContent::SourceBlock(children) => {
                let top = self.rect.y0;
                children
                    .iter()
                    .flat_map(|child| child.line_rects(range))
                    .map(|rect| Rect::new(rect.x0, rect.y0 + top, rect.x1, rect.y1 + top))
                    .collect()
            }
            BlockContent::Table(table) => table.line_rects(range),
            BlockContent::Image(_)
            | BlockContent::Rule { .. }
            | BlockContent::Hidden
            | BlockContent::Pending => Vec::new(),
        }
    }
}
