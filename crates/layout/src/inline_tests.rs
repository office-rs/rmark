//! Unit tests of `inline.rs` (flattening + flat↔source mapping).

use super::*;
use crate::types::{FontRole, RunStyle};
use rmark_doc::{Inline, Node};
use std::ops::Range;

fn node(kind: Inline, span: Range<usize>) -> Node<Inline> {
    Node { kind, span }
}

fn text(t: &str, span: Range<usize>) -> Node<Inline> {
    node(
        Inline::Text {
            text: t.to_string(),
        },
        span,
    )
}

fn flatten_one(inlines: &[Node<Inline>]) -> FlatText {
    let mut out = FlatText::default();
    flatten(inlines, RunStyle::body(16.0), &rmark_theme::Theme::light(), &mut out);
    out
}

#[test]
fn escaped_text_maps_endpoints_and_snaps_inside() {
    // "a &amp; b" decodes to "a & b" (5 flat bytes over 9 source bytes).
    let flat = flatten_one(&[text("a & b", 0..9)]);
    assert_eq!(flat.text, "a & b");
    assert_eq!(flat.source_of(0), 0);
    assert_eq!(flat.source_of(5), 9);
    assert_eq!(flat.source_of(2), 0, "inside an unequal segment snaps to its start");
    // A 1:1 text maps linearly.
    let flat = flatten_one(&[text("hello", 0..5)]);
    assert_eq!(flat.source_of(3), 3);
    assert_eq!(flat.flat_of(3), 3);
}

#[test]
fn soft_break_is_one_space_even_for_crlf() {
    // "a\r\nb": SoftBreak span 1..3 (two bytes) flattens to one space.
    let flat = flatten_one(&[
        text("a", 0..1),
        node(Inline::SoftBreak, 1..3),
        text("b", 3..4),
    ]);
    assert_eq!(flat.text, "a b");
    assert_eq!(
        flat.map,
        vec![(0, 0), (1, 1), (2, 3), (3, 4)],
        "the space maps back to the CRLF start, the next text maps forward"
    );
}

#[test]
fn nested_styles_merge_and_adjacent_runs_coalesce() {
    // Strong[Emphasis[Text "x", Text "y"]] — both children carry bold+italic
    // and coalesce into one run.
    let inlines = vec![node(
        Inline::Strong(vec![node(
            Inline::Emphasis(vec![text("x", 1..2), text("y", 3..4)]),
            0..3,
        )]),
        0..4,
    )];
    let flat = flatten_one(&inlines);
    assert_eq!(flat.text, "xy");
    assert_eq!(flat.runs.len(), 1, "same style coalesces");
    let style = &flat.runs[0].style;
    assert!(style.bold && style.italic);
    assert_eq!(style.role, FontRole::Body);
}

#[test]
fn placeholders_for_image_task_footnote() {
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
        node(Inline::TaskListMarker(true), 14..19),
        node(
            Inline::FootnoteRef {
                label: "1".into(),
                number: Some(1),
            },
            20..24,
        ),
    ];
    let flat = flatten_one(&inlines);
    assert_eq!(flat.text, "\u{FFFC}\u{FFFC}1");
    assert!(flat.runs.iter().find(|r| r.style.image).is_some());
    assert!(flat.runs.iter().find(|r| r.style.task).is_some());
    let footnote = flat.runs.iter().find(|r| r.style.footnote).unwrap();
    assert_eq!(footnote.style.font_size, 16.0 * 0.75);
    // An unresolved reference keeps its literal source form.
    let flat = flatten_one(&[node(
        Inline::FootnoteRef {
            label: "zz".into(),
            number: None,
        },
        0..6,
    )]);
    assert_eq!(flat.text, "[^zz]");
}

#[test]
fn tab_expands_to_four_spaces() {
    // "a\tb" — the tab byte flattens to four spaces; flat_of lands on the
    // tab's source byte.
    let flat = flatten_one(&[text("a\tb", 0..3)]);
    assert_eq!(flat.text, "a    b");
    assert_eq!(flat.map, vec![(0, 0), (1, 1), (5, 2), (6, 3)]);
    assert_eq!(flat.source_of(1), 1);
    assert_eq!(flat.flat_of(1), 1);
    assert_eq!(flat.flat_of(2), 5, "source after the tab snaps to its end");
}

#[test]
fn depth_cap_does_not_overflow() {
    // 200 nested Strong layers — recursion caps at 64 and still flattens.
    let mut inner = text("deep", 0..4);
    for i in 0..200 {
        inner = node(Inline::Strong(vec![inner]), 0..4 + i);
    }
    let flat = flatten_one(&[inner]);
    assert_eq!(flat.text, "deep");
}

#[test]
fn code_takes_code_role_and_size() {
    let flat = flatten_one(&[node(
        Inline::Code {
            text: "code".into(),
            content_span: 1..5,
        },
        0..6,
    )]);
    let run = &flat.runs[0].style;
    assert!(run.code);
    assert_eq!(run.role, FontRole::Code);
    assert_eq!(run.font_size, 14.0, "code size comes from the theme");
}
