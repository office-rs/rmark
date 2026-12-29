//! Unit tests of `source.rs`, kept out of the module file so the ratchet's
//! in-file test limit never applies.

use super::*;

#[test]
fn empty_source_has_one_line() {
    let s = Source::new("");
    assert_eq!(s.line_count(), 1);
    assert_eq!(s.line_range(0), Some(0..0));
    assert_eq!(s.line_of(0), 0);
}

#[test]
fn line_ranges_lf() {
    let s = Source::new("a\nbb\nccc");
    assert_eq!(s.line_count(), 3);
    assert_eq!(s.line_range(0), Some(0..1));
    assert_eq!(s.line_range(2), Some(5..8));
    assert_eq!(s.line_terminator_len(2), 0);
}

#[test]
fn line_ranges_crlf_and_mixed() {
    // CRLF-dominant fixture (2 CRLF, 0 lone LF) so the dominant assertion is
    // meaningful; the mixed/tie case lives in dominant_is_lf_on_tie_or_none.
    let s = Source::new("a\r\nb\r\n");
    assert_eq!(s.line_range(0), Some(0..1));
    assert_eq!(s.line_terminator_len(0), 2);
    assert_eq!(s.line_range(1), Some(3..4));
    assert_eq!(s.line_of(2), 1);
    assert_eq!(s.dominant_line_ending(), LineEnding::Crlf);
}

#[test]
fn line_of_clamps_beyond_end() {
    let s = Source::new("ab\ncd");
    assert_eq!(s.line_of(999), 1);
}

#[test]
fn dominant_is_lf_on_tie_or_none() {
    assert_eq!(Source::new("a\r\nb\nc").dominant_line_ending(), LineEnding::Lf);
    assert_eq!(Source::new("").dominant_line_ending(), LineEnding::Lf);
}

#[test]
fn text_is_never_normalized() {
    let s = Source::new("a\r\nb\t c ");
    assert_eq!(s.text(), "a\r\nb\t c ");
    assert_eq!(s.revision(), 1);
}
