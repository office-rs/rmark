//! Unit tests of `prefix.rs`, kept out of the module file so the ratchet's
//! in-file test limit never applies.

use super::*;
use std::ops::Range;

#[test]
fn parses_indent_marker_task_quote_heading() {
    // a task item: the marker covers the whole "- [x] " prefix
    let p = line_prefix("- [x] item", 0..10);
    assert_eq!(p.indent, 0..0);
    let (range, marker) = p.marker.unwrap();
    assert_eq!(range, 0..6);
    assert_eq!(marker, MarkerText::Task(true, '-'));
    assert_eq!(p.content_start, 6);

    // indent + ordered marker: "1." plus its trailing space
    let p = line_prefix("  1. a", 0..6);
    assert_eq!(p.indent, 0..2);
    let (range, marker) = p.marker.unwrap();
    assert_eq!(range, 2..5);
    assert_eq!(marker, MarkerText::Ordered(1, '.'));
    assert_eq!(p.content_start, 5);

    // quote chain: each `>` takes one following space, ranges cover `> `
    let p = line_prefix("> > q", 0..5);
    assert_eq!(p.indent, 0..0);
    assert!(p.marker.is_none());
    assert_eq!(p.quote_marks, vec![0..2, 2..4]);
    assert!(p.heading.is_none());
    assert_eq!(p.content_start, 4);

    // ATX heading: the `#`-run plus trailing spaces up to the content
    let p = line_prefix("### h", 0..5);
    assert_eq!(p.heading, Some(0..4));
    assert_eq!(p.content_start, 4);

    // a marker may precede a quote mark
    let p = line_prefix("- > x", 0..5);
    let (range, marker) = p.marker.unwrap();
    assert_eq!(range, 0..2);
    assert_eq!(marker, MarkerText::Bullet('-'));
    assert_eq!(p.quote_marks, vec![2..4]);
    assert_eq!(p.content_start, 4);

    // unchecked box, other bullet char
    let p = line_prefix("* [ ] t", 0..7);
    let (range, marker) = p.marker.unwrap();
    assert_eq!(range, 0..6);
    assert_eq!(marker, MarkerText::Task(false, '*'));
    assert_eq!(p.content_start, 6);

    // ranges are absolute into `text`, not line-relative
    let p = line_prefix("abc\n- x", 4..7);
    assert_eq!(p.indent, 4..4);
    let (range, marker) = p.marker.unwrap();
    assert_eq!(range, 4..6);
    assert_eq!(marker, MarkerText::Bullet('-'));
    assert_eq!(p.quote_marks, Vec::<Range<usize>>::new());
    assert_eq!(p.content_start, 6);
}

#[test]
fn plain_and_blank_lines() {
    // plain text: nothing consumed, content starts at the line start
    let p = line_prefix("text", 0..4);
    assert_eq!(p.indent, 0..0);
    assert!(p.marker.is_none());
    assert!(p.quote_marks.is_empty());
    assert!(p.heading.is_none());
    assert_eq!(p.content_start, 0);

    // whitespace-only line: the whitespace IS the indent
    let p = line_prefix("   ", 0..3);
    assert_eq!(p.indent, 0..3);
    assert!(p.marker.is_none());
    assert_eq!(p.content_start, 3);

    // an empty line range: zero-length indent at the line start
    let p = line_prefix("abc", 1..1);
    assert_eq!(p.indent, 1..1);
    assert_eq!(p.content_start, 1);

    // a sub-range that cuts a marker short: the space beyond `line.end`
    // belongs to no one, so the bare token is the marker
    let p = line_prefix("- x", 0..1);
    let (range, marker) = p.marker.unwrap();
    assert_eq!(range, 0..1);
    assert_eq!(marker, MarkerText::Bullet('-'));
    assert_eq!(p.content_start, 1);
}

#[test]
fn marker_width_and_eol() {
    assert_eq!(marker_width(&MarkerText::Bullet('*')), 2);
    assert_eq!(marker_width(&MarkerText::Ordered(1, '.')), 3);
    assert_eq!(marker_width(&MarkerText::Ordered(12, ')')), 4);
    // the full task prefix "- [x] " — the content-start column is what
    // continuation indent and width-delta math need
    assert_eq!(marker_width(&MarkerText::Task(true, '-')), 6);
    assert_eq!(marker_width(&MarkerText::Task(false, '+')), 6);

    // CRLF wins when it strictly outnumbers lone LF
    assert_eq!(dominant_eol("a\r\nb"), "\r\n");
    assert_eq!(dominant_eol("a\nb"), "\n");
    assert_eq!(dominant_eol(""), "\n");
}
