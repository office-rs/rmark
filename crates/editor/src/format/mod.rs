//! Explicit formatting (Plan F task 2, spec appendix G-3): table
//! realignment, list marker unification / renumbering and emphasis
//! delimiter normalization as pure edit computation over `(doc, text)`.
//! Format touches whitespace and delimiter bytes only — the derived tree
//! the renderer sees is semantically unchanged, which the component pins
//! by comparing `Rendered` layout digests before and after on every golden
//! fixture.

mod emphasis;
mod lists;
mod tables;

pub use emphasis::format_emphasis;
pub use lists::format_list;
pub use tables::{char_width, format_table, str_width};

use crate::text_edit::TextEdit;
use crate::transforms::TransformResult;
use rmark_doc::{Block, Document, Node};

/// Which rules a format pass applies (G-3). Default: all on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatOptions {
    pub tables: bool,
    pub lists: bool,
    pub emphasis: bool,
}

impl Default for FormatOptions {
    /// G-3: every rule on unless the caller narrows the pass.
    fn default() -> Self {
        Self {
            tables: true,
            lists: true,
            emphasis: true,
        }
    }
}

/// Format the top-level block owning `at` (a table / list as a whole,
/// a paragraph's emphasis, a quote's children). The caret and anchor are
/// reported unchanged — format is an in-place whitespace/delimiter pass,
/// selection mapping stays the caller's business.
pub fn format_block(doc: &Document, text: &str, at: usize, opts: FormatOptions) -> TransformResult {
    match doc.block_at(at) {
        Some(block) => TransformResult::caret_at(block_edits(doc, text, block, opts), at),
        None => TransformResult::none_at(at),
    }
}

/// Format the whole document: the same rules over every top-level block.
pub fn format_document(doc: &Document, text: &str, opts: FormatOptions) -> Vec<TextEdit> {
    let mut edits = Vec::new();
    for block in doc.blocks() {
        edits.extend(block_edits(doc, text, block, opts));
    }
    edits
}

/// The edits for one top-level block: the structure rules over the block
/// kind, then ONE emphasis pass rooted at the block itself. Emphasis is
/// never collected by the container recursion — a quoted node collected by
/// both its container and a parent-span re-walk would produce duplicate
/// overlapping edits, and `apply_edits` refuses those (which used to make
/// the whole pass a silent no-op on any quote / footnote with emphasis).
fn block_edits(
    doc: &Document,
    text: &str,
    block: &Node<Block>,
    opts: FormatOptions,
) -> Vec<TextEdit> {
    let mut edits = Vec::new();
    structure_edits(doc, text, block, opts, &mut edits);
    if opts.emphasis {
        emphasis::collect_in_block(block, text, &mut edits);
    }
    edits
}

/// The structure rules of one block, recursing through quote / footnote
/// containers (format targets the caret's TOP-LEVEL block, so a quote's
/// children format as part of it). Emphasis is deliberately absent here —
/// the caller adds it once for the outermost block.
fn structure_edits(
    doc: &Document,
    text: &str,
    block: &Node<Block>,
    opts: FormatOptions,
    edits: &mut Vec<TextEdit>,
) {
    match &block.kind {
        Block::Table { alignments, .. } => {
            if opts.tables {
                edits.extend(tables::format_table_in(doc, text, block, alignments));
            }
        }
        Block::List { items, .. } => {
            if opts.lists {
                edits.extend(lists::format_list_in(doc, text, block));
            }
            // Tables nested inside items are their own structure rule; the
            // list pass protects their lines from indent shifts.
            if opts.tables {
                for table in nested_tables(items) {
                    edits.extend(tables::format_table_in(doc, text, table, &[]));
                }
            }
        }
        Block::BlockQuote(items) => {
            for item in items {
                structure_edits(doc, text, item, opts, edits);
            }
        }
        Block::FootnoteDef { blocks, .. } => {
            for child in blocks {
                structure_edits(doc, text, child, opts, edits);
            }
        }
        _ => {}
    }
}

/// Every `Table` nested anywhere under `items` (list items may carry
/// tables wherever a block can sit).
fn nested_tables(items: &[Node<Block>]) -> Vec<&Node<Block>> {
    let mut out = Vec::new();
    fn walk<'a>(blocks: &'a [Node<Block>], out: &mut Vec<&'a Node<Block>>) {
        for block in blocks {
            match &block.kind {
                Block::Table { .. } => out.push(block),
                Block::List { items, .. } | Block::Item(items) | Block::BlockQuote(items) => {
                    walk(items, out)
                }
                Block::FootnoteDef { blocks, .. } => walk(blocks, out),
                _ => {}
            }
        }
    }
    walk(items, &mut out);
    out
}

#[cfg(test)]
#[path = "tables_tests.rs"]
mod tables_tests;

#[cfg(test)]
#[path = "lists_tests.rs"]
mod lists_tests;

#[cfg(test)]
#[path = "emphasis_tests.rs"]
mod emphasis_tests;
