//! `format::lists` tests (Plan F task 2, G-3): bullet unification to the
//! list's first item's char, ordered renumbering from `start` with
//! continuation-indent shifts on digit-width changes, task boxes intact,
//! nested sub-lists as their own lists.

use super::{format_document, format_list, FormatOptions};
use crate::{apply_edits, TextEdit};
use rmark_doc::{Block, Document, ListMarker, Node, Source};
use std::ops::Range;

fn doc_of(text: &str) -> Document {
    rmark_parser::parse(Source::new(text.to_string()), &Default::default())
}

fn applied(text: &str, edits: &[TextEdit]) -> String {
    let mut out = text.to_string();
    apply_edits(&mut out, edits).expect("format edits apply");
    out
}

fn item(span: Range<usize>) -> Node<Block> {
    Node {
        kind: Block::Item(Vec::new()),
        span,
    }
}

/// Unify every item's marker byte to the list's own first item's char.
/// The parser hands mixed-bullet runs to us as sibling lists (CommonMark:
/// a bullet-char change starts a new list), so the within-list rule is
/// exercised on a constructed tree — the contract is format's, not the
/// parser's.
#[test]
fn unifies_bullet_marker_to_first_item() {
    let text = "* one\n- two\n+ three\n";
    let list = Node {
        kind: Block::List {
            marker: ListMarker::Unordered('*'),
            tight: true,
            items: vec![item(0..5), item(6..11), item(12..19)],
        },
        span: 0..19,
    };
    let doc = Document::new(Source::new(text.to_string()), vec![list]);
    let edits = format_list(&doc, text, 0..19);
    assert_eq!(applied(text, &edits), "* one\n* two\n* three\n");
}

/// Ordered items renumber sequentially from the list's `start`; a marker
/// that gains a digit shifts its item's continuation lines right by the
/// delta (and only its own lines).
#[test]
fn renumbers_ordered_from_start() {
    let text = "3. a\n4. b\n9. c\n";
    let doc = doc_of(text);
    let edits = format_document(&doc, text, FormatOptions::default());
    assert_eq!(applied(text, &edits), "3. a\n4. b\n5. c\n");

    let text = "9. one\n   cont\n9. two\n   deep\n";
    let doc = doc_of(text);
    let edits = format_document(&doc, text, FormatOptions::default());
    assert_eq!(
        applied(text, &edits),
        "9. one\n   cont\n10. two\n    deep\n",
        "9→10 grows the marker; only that item's continuation shifts"
    );
}

/// Task boxes `[ ]` / `[x]` are content bytes: renumbering around them
/// must not touch them.
#[test]
fn keeps_task_markers() {
    let text = "2. [ ] a\n2. [ ] b\n2. [x] c\n";
    let doc = doc_of(text);
    let edits = format_document(&doc, text, FormatOptions::default());
    assert_eq!(applied(text, &edits), "2. [ ] a\n3. [ ] b\n4. [x] c\n");
}

/// Nested sub-lists are their own lists: a nested list unifies to ITS
/// first item's char while the outer list keeps its own. In parsed trees
/// mixed bullets arrive as sibling lists — each stays its own list (no
/// merging: that would change the rendered block structure).
#[test]
fn nested_lists_unify_within_each_list() {
    // Constructed: one outer `-` item carrying one nested list whose items
    // mix `*` / `+` — the nested list unifies to `*`, the outer stays.
    let text = "- x\n  * n1\n  + n2\n";
    let nested = Node {
        kind: Block::List {
            marker: ListMarker::Unordered('*'),
            tight: true,
            items: vec![item(6..10), item(13..17)],
        },
        span: 6..17,
    };
    let outer_item = Node {
        kind: Block::Item(vec![nested]),
        span: 0..17,
    };
    let outer = Node {
        kind: Block::List {
            marker: ListMarker::Unordered('-'),
            tight: true,
            items: vec![outer_item],
        },
        span: 0..17,
    };
    let doc = Document::new(Source::new(text.to_string()), vec![outer]);
    let edits = format_list(&doc, text, 0..17);
    assert_eq!(applied(text, &edits), "- x\n  * n1\n  * n2\n");

    // Parser reality: sibling lists each already uniform — no edits, and
    // in particular no cross-list merging.
    let text = "- a\n  * b\n  + c\n";
    let doc = doc_of(text);
    assert!(format_document(&doc, text, FormatOptions::default()).is_empty());
}
