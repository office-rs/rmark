//! Unit tests of `document.rs` over a hand-built two-block document.

use super::*;
use std::ops::Range;

fn node(kind: Inline, span: Range<usize>) -> Node<Inline> {
    Node { kind, span }
}

fn block_node(kind: Block, span: Range<usize>) -> Node<Block> {
    Node { kind, span }
}

/// "abc\n# intro" — Paragraph 0..3, Heading 4..10.
fn fixture() -> Document {
    let source = Source::new("abc\n# intro");
    let blocks = vec![
        block_node(
            Block::Paragraph(vec![node(
                Inline::Text {
                    text: "abc".into(),
                },
                0..3,
            )]),
            0..3,
        ),
        block_node(
            Block::Heading {
                level: 1,
                inlines: vec![node(
                    Inline::Text {
                        text: "intro".into(),
                    },
                    6..11,
                )],
                id: "intro".into(),
            },
            4..10,
        ),
    ];
    Document::new(source, blocks)
}

#[test]
fn block_at_binary_searches_and_rejects_gaps() {
    let doc = fixture();
    assert_eq!(doc.block_at(2).map(|b| b.span.clone()), Some(0..3));
    assert_eq!(doc.block_at(5).map(|b| b.span.clone()), Some(4..10));
    assert!(doc.block_at(3).is_none(), "the gap between blocks holds nothing");
    assert!(doc.block_at(999).is_none());
    assert!(doc.block_at(11).is_none(), "past the heading span end");
}

#[test]
fn anchor_target_is_span_start() {
    let doc = fixture();
    assert_eq!(doc.anchor_target("intro"), Some(4));
    assert_eq!(doc.anchor_target("nope"), None);
}

#[test]
fn plain_text_joins_children() {
    let soft = vec![
        node(
            Inline::Strong(vec![node(
                Inline::Text {
                    text: "a".into(),
                },
                0..3,
            )]),
            0..5,
        ),
        node(Inline::SoftBreak, 5..6),
        node(
            Inline::Text {
                text: "b".into(),
            },
            6..7,
        ),
    ];
    assert_eq!(plain_text(&soft), "a b");
    let hard = vec![
        node(
            Inline::Text {
                text: "a".into(),
            },
            0..1,
        ),
        node(Inline::HardBreak, 1..3),
        node(
            Inline::Text {
                text: "b".into(),
            },
            3..4,
        ),
    ];
    assert_eq!(plain_text(&hard), "a\nb");
}

#[test]
fn headings_list_source_order_and_plain_text() {
    let doc = fixture();
    let headings = doc.headings();
    assert_eq!(headings.len(), 1);
    assert_eq!(headings[0].level, 1);
    assert_eq!(headings[0].id, "intro");
    assert_eq!(headings[0].text, "intro");
    assert_eq!(headings[0].span, 4..10);
}

#[test]
fn line_range_delegates_to_source() {
    let doc = fixture();
    assert_eq!(doc.line_range(0), Some(0..3));
    assert_eq!(doc.line_range(1), Some(4..11));
    assert_eq!(doc.text(), "abc\n# intro");
    assert_eq!(doc.revision(), 1);
}
