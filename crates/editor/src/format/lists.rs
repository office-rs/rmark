//! List marker unification and ordered renumbering (Plan F task 2, G-3):
//!
//! - bullets: every item's marker byte is unified to the list's first
//!   item's character (`ListMarker::Unordered`). The parser hands mixed
//!   bullet runs to us as sibling lists (CommonMark: a bullet-char change
//!   starts a new list), so in parsed trees each list is already uniform —
//!   the rule is the kernel's contract and stays defensive;
//! - ordered: items renumber sequentially from the list's `start`; when a
//!   new marker has more / fewer digits than the old one, the item's
//!   continuation lines' indent shifts by the marker-width delta (nested
//!   subtrees shift by the sum of the deltas they sit under);
//! - task boxes (`[ ]` / `[x]`) are content bytes and survive untouched;
//! - nested sub-lists are their own lists: each unifies / renumbers from
//!   its own first item;
//! - lines carrying nested tables are never indent-shifted — the table
//!   pass owns those lines outright, so the two edit families can never
//!   overlap.

use crate::text_edit::TextEdit;
use rmark_doc::{Block, Document, ListMarker, Node};
use std::ops::Range;

/// One collected item: its span, the absolute start of its first physical
/// line, its marker-width delta, and the marker rewrite itself.
struct ItemInfo {
    span: Range<usize>,
    first_line_start: usize,
    delta: isize,
    marker_edit: Option<TextEdit>,
}

/// Format the list at `list_span` (looked up in the tree), nested
/// sub-lists included. Empty when nothing moves.
pub fn format_list(doc: &Document, text: &str, list_span: Range<usize>) -> Vec<TextEdit> {
    match find_list(doc, &list_span) {
        Some(list) => format_list_in(doc, text, list),
        None => Vec::new(),
    }
}

/// The edits for a list block the walk already holds.
pub(super) fn format_list_in(_doc: &Document, text: &str, list: &Node<Block>) -> Vec<TextEdit> {
    let mut items: Vec<ItemInfo> = Vec::new();
    let mut protected: Vec<Range<usize>> = Vec::new();
    visit_list(list, text, &mut items, &mut protected);

    let lines = super::tables::lines_of(text, list.span.clone());
    let mut edits: Vec<TextEdit> = Vec::new();
    for info in &items {
        if let Some(edit) = &info.marker_edit {
            edits.push(edit.clone());
        }
    }
    // Continuation lines: every line strictly after an item's first line
    // shifts by the sum of the deltas of all items whose span contains it
    // (its own item, plus each ancestor item it nests under).
    for line in &lines {
        if protected
            .iter()
            .any(|p| line.start >= p.start && line.start < p.end)
        {
            continue;
        }
        let indent_end = leading_whitespace_end(text, line.start, line.end);
        let lead = &text[line.start..indent_end];
        if lead.chars().any(|c| c != ' ' && c != '\t') {
            // Quote-prefixed continuation (`> cont`): the leading run is
            // not pure whitespace; leave the line alone rather than guess.
            continue;
        }
        let delta: isize = items
            .iter()
            .filter(|it| {
                it.span.start <= line.start
                    && line.start < it.span.end
                    && line.start != it.first_line_start
            })
            .map(|it| it.delta)
            .sum();
        if delta == 0 {
            continue;
        }
        let desired = if delta > 0 {
            let mut owned = lead.to_string();
            owned.push_str(&" ".repeat(delta as usize));
            owned
        } else {
            let strip = lead.len().min((-delta) as usize);
            lead[strip..].to_string()
        };
        if desired != lead {
            edits.push(TextEdit::replace(line.start..indent_end, desired));
        }
    }
    edits
}

/// Walk one list: collect its direct items' marker rewrites and deltas,
/// then recurse into the items' nested lists (each unifies / renumbers
/// from its own marker) and record every nested table's span as protected.
fn visit_list(
    list: &Node<Block>,
    text: &str,
    items: &mut Vec<ItemInfo>,
    protected: &mut Vec<Range<usize>>,
) {
    let Block::List {
        marker,
        items: nodes,
        ..
    } = &list.kind
    else {
        return;
    };
    let desired_bullet = match marker {
        ListMarker::Unordered(c) => Some(*c),
        ListMarker::Ordered { .. } => None,
    };
    let start = match marker {
        ListMarker::Ordered { start } => *start,
        ListMarker::Unordered(_) => 0,
    };
    let lines = super::tables::lines_of(text, list.span.clone());
    for (index, item) in nodes.iter().enumerate() {
        let (marker_edit, delta) = item_marker_edit(item, text, desired_bullet, start, index);
        let first_line_start = lines
            .iter()
            .find(|line| line.start <= item.span.start && item.span.start <= line.end)
            .map_or(item.span.start, |line| line.start);
        items.push(ItemInfo {
            span: item.span.clone(),
            first_line_start,
            delta,
            marker_edit,
        });
        walk_item_children(&item.kind, text, items, protected);
    }
}

/// Recurse an item's children: nested lists continue the walk (their own
/// items are collected with their own list's marker), tables are
/// protected, and container blocks are transparent so a list or table
/// inside a nested quote still formats.
fn walk_item_children(
    block: &Block,
    text: &str,
    items: &mut Vec<ItemInfo>,
    protected: &mut Vec<Range<usize>>,
) {
    let Block::Item(children) = block else {
        return;
    };
    walk_blocks(children, text, items, protected);
}

fn walk_blocks(
    blocks: &[Node<Block>],
    text: &str,
    items: &mut Vec<ItemInfo>,
    protected: &mut Vec<Range<usize>>,
) {
    for block in blocks {
        match &block.kind {
            Block::List { .. } => visit_list(block, text, items, protected),
            Block::Table { .. } => protected.push(block.span.clone()),
            Block::Item(children) | Block::BlockQuote(children) => {
                walk_blocks(children, text, items, protected);
            }
            Block::FootnoteDef { blocks, .. } => walk_blocks(blocks, text, items, protected),
            _ => {}
        }
    }
}

/// The marker rewrite of one item plus its marker-width delta. Bullets
/// rewrite the single marker char to the desired one; ordered items
/// rewrite the digit run to `start + index` (delimiter byte untouched,
/// task boxes are content bytes further in and survive).
fn item_marker_edit(
    item: &Node<Block>,
    text: &str,
    desired_bullet: Option<char>,
    start: u64,
    index: usize,
) -> (Option<TextEdit>, isize) {
    let bytes = text.as_bytes();
    let at = item.span.start;
    if at >= bytes.len() {
        return (None, 0);
    }
    match desired_bullet {
        Some(c) => {
            let current = bytes[at];
            if matches!(current, b'-' | b'*' | b'+') && current != c as u8 {
                (
                    Some(TextEdit::replace(at..at + 1, c.to_string())),
                    0, // one char out, one char in
                )
            } else {
                (None, 0)
            }
        }
        None => {
            let mut end = at;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            // A marker is digits followed by `.` or `)`; anything else is
            // not ours to rewrite.
            if end == at || !matches!(bytes.get(end), Some(b'.') | Some(b')')) {
                return (None, 0);
            }
            let number = start + index as u64;
            let new = number.to_string();
            let delta = new.len() as isize - (end - at) as isize;
            let edit = if &bytes[at..end] == new.as_bytes() {
                None
            } else {
                Some(TextEdit::replace(at..end, new))
            };
            (edit, delta)
        }
    }
}

/// The end of the line's leading whitespace run (exclusive).
fn leading_whitespace_end(text: &str, from: usize, to: usize) -> usize {
    let mut at = from;
    for c in text[from..to].chars() {
        if c == ' ' || c == '\t' {
            at += c.len_utf8();
        } else {
            break;
        }
    }
    at
}

fn find_list<'a>(doc: &'a Document, span: &Range<usize>) -> Option<&'a Node<Block>> {
    fn walk<'a>(blocks: &'a [Node<Block>], span: &Range<usize>) -> Option<&'a Node<Block>> {
        for block in blocks {
            if block.span == *span {
                if matches!(block.kind, Block::List { .. }) {
                    return Some(block);
                }
                return None;
            }
            match &block.kind {
                Block::List { items, .. } | Block::Item(items) | Block::BlockQuote(items) => {
                    if let Some(found) = walk(items, span) {
                        return Some(found);
                    }
                }
                Block::FootnoteDef { blocks, .. } => {
                    if let Some(found) = walk(blocks, span) {
                        return Some(found);
                    }
                }
                _ => {}
            }
        }
        None
    }
    walk(doc.blocks(), span)
}
