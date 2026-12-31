//! Emphasis delimiter normalization (Plan F task 2, G-3): inside a block's
//! span, every parsed `Emphasis` / `Strong` node's delimiter bytes are
//! rewritten `_` → `*` / `__` → `**`. Word-internal underscores produce no
//! node and stay untouched — the parse tree is the truth. A node whose
//! delimiter run is longer than its own delimiters (`***x***`,
//! `___x___`: one node covering a shared run) is skipped: rewriting shared
//! bytes would corrupt the text, and such runs are already stars or are
//! deliberately left alone.

use crate::text_edit::TextEdit;
use rmark_doc::{Block, Document, Inline, Node};
use std::ops::Range;

/// Collect the delimiter rewrites of every `Emphasis` / `Strong` node
/// whose span lies fully inside `block_span`.
pub fn format_emphasis(doc: &Document, text: &str, block_span: Range<usize>) -> Vec<TextEdit> {
    let mut edits = Vec::new();
    collect_blocks(doc.blocks(), &block_span, text, &mut edits);
    edits
}

/// The same collection rooted at ONE block subtree — the orchestrator's
/// per-block entry point. Rooting at the block (instead of re-walking the
/// whole document per container level) is what keeps every node collected
/// exactly once.
pub(super) fn collect_in_block(block: &Node<Block>, text: &str, edits: &mut Vec<TextEdit>) {
    let span = block.span.clone();
    collect_blocks(std::slice::from_ref(block), &span, text, edits);
}

/// Half-open overlap (empty spans overlap nothing).
fn spans_overlap(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}

fn collect_blocks(
    blocks: &[Node<Block>],
    span: &Range<usize>,
    text: &str,
    edits: &mut Vec<TextEdit>,
) {
    for block in blocks {
        if !spans_overlap(&block.span, span) {
            continue;
        }
        match &block.kind {
            Block::Paragraph(inlines) | Block::Heading { inlines, .. } => {
                collect_inlines(inlines, span, text, edits);
            }
            Block::List { items, .. } | Block::Item(items) | Block::BlockQuote(items) => {
                collect_blocks(items, span, text, edits);
            }
            Block::FootnoteDef { blocks, .. } => collect_blocks(blocks, span, text, edits),
            Block::Table { head, body, .. } => {
                for cell in head.iter().chain(body.iter().flatten()) {
                    collect_inlines(&cell.kind.inlines, span, text, edits);
                }
            }
            _ => {}
        }
    }
}

fn collect_inlines(
    inlines: &[Node<Inline>],
    span: &Range<usize>,
    text: &str,
    edits: &mut Vec<TextEdit>,
) {
    for node in inlines {
        if !spans_overlap(&node.span, span) {
            continue;
        }
        match &node.kind {
            Inline::Emphasis(children) | Inline::Strong(children) => {
                rewrite_delimiters(node, span, text, edits);
                collect_inlines(children, span, text, edits);
            }
            Inline::Link { children, .. } | Inline::Image { alt: children, .. } => {
                collect_inlines(children, span, text, edits);
            }
            _ => {}
        }
    }
}

/// The delimiter rewrite of one emphasis node: both runs must be exactly
/// the node's own delimiter length (longer runs are shared with a sibling
/// node and must not move), and `_` runs become `*` runs. Already-`*`
/// runs produce no edit.
fn rewrite_delimiters(
    node: &Node<Inline>,
    span: &Range<usize>,
    text: &str,
    edits: &mut Vec<TextEdit>,
) {
    if node.span.start < span.start || node.span.end > span.end {
        return;
    }
    let expected = match &node.kind {
        Inline::Strong(_) => 2,
        Inline::Emphasis(_) => 1,
        _ => return,
    };
    let bytes = &text.as_bytes()[node.span.clone()];
    let Some(&first) = bytes.first() else {
        return;
    };
    if first != b'_' && first != b'*' {
        return;
    }
    let run_open = bytes.iter().take_while(|&&b| b == first).count();
    let run_close = bytes.iter().rev().take_while(|&&b| b == first).count();
    if run_open != expected || run_close != expected {
        return;
    }
    if first == b'*' {
        return;
    }
    let star = "*".repeat(expected);
    edits.push(TextEdit::replace(
        node.span.start..node.span.start + expected,
        star.clone(),
    ));
    edits.push(TextEdit::replace(
        node.span.end - expected..node.span.end,
        star,
    ));
}
