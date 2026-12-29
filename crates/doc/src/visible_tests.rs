//! Unit tests of `visible.rs`.

use super::*;
use std::ops::Range;

fn node(kind: Inline, span: Range<usize>) -> Node<Inline> {
    Node { kind, span }
}

fn ranges(inlines: &[Node<Inline>]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    visible_ranges(inlines, &mut out);
    out
}

#[test]
fn emphasis_markers_are_invisible() {
    // "**bold** x" hand-built: markers 0..2 and 6..8 belong to the Strong
    // span, the trailing word sits at 9..10.
    let inlines = vec![
        node(
            Inline::Strong(vec![node(
                Inline::Text {
                    text: "bold".into(),
                },
                2..6,
            )]),
            0..8,
        ),
        node(
            Inline::Text {
                text: "x".into(),
            },
            9..10,
        ),
    ];
    assert_eq!(ranges(&inlines), vec![2..6, 9..10]);
}

#[test]
fn code_backticks_are_invisible() {
    // "`code`": the backticks are span markers; only the content shows.
    let inlines = vec![node(
        Inline::Code {
            text: "code".into(),
            content_span: 1..5,
        },
        0..6,
    )];
    assert_eq!(ranges(&inlines), vec![1..5]);
}

#[test]
fn link_url_is_invisible() {
    // "[t](u)": only the label text is visible; the parens and URL are not.
    let inlines = vec![node(
        Inline::Link {
            dest: "u".into(),
            title: None,
            dest_span: 3..4,
            children: vec![node(
                Inline::Text {
                    text: "t".into(),
                },
                1..2,
            )],
        },
        0..5,
    )];
    assert_eq!(ranges(&inlines), vec![1..2]);
}

#[test]
fn soft_break_is_invisible_and_adjacent_merge() {
    // SoftBreak between two texts: the break itself shows nothing.
    let with_break = vec![
        node(
            Inline::Text {
                text: "a".into(),
            },
            0..1,
        ),
        node(Inline::SoftBreak, 1..2),
        node(
            Inline::Text {
                text: "b".into(),
            },
            2..3,
        ),
    ];
    assert_eq!(ranges(&with_break), vec![0..1, 2..3]);
    // Adjacent visible spans merge into one range.
    let adjacent = vec![
        node(
            Inline::Text {
                text: "a".into(),
            },
            0..1,
        ),
        node(
            Inline::Text {
                text: "b".into(),
            },
            1..2,
        ),
    ];
    assert_eq!(ranges(&adjacent), vec![0..2]);
}

#[test]
fn entity_cluster_is_visible_as_a_whole() {
    // "&amp;" decodes to "&" but the whole 5-byte cluster is visible.
    let inlines = vec![node(
        Inline::Text {
            text: "&".into(),
        },
        0..5,
    )];
    assert_eq!(ranges(&inlines), vec![0..5]);
}

#[test]
fn image_footnote_task_html_are_invisible() {
    let inlines = vec![
        node(
            Inline::Image {
                dest: "p.png".into(),
                title: None,
                dest_span: 7..12,
                alt: vec![],
            },
            0..13,
        ),
        node(
            Inline::FootnoteRef {
                label: "1".into(),
                number: Some(1),
            },
            14..18,
        ),
        node(Inline::TaskListMarker(true), 19..24),
        node(
            Inline::HtmlInline {
                text: "<br>".into(),
            },
            25..29,
        ),
        node(Inline::HardBreak, 30..32),
    ];
    assert!(ranges(&inlines).is_empty());
}
