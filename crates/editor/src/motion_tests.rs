//! Unit tests of `motion.rs`, kept out of the module file so the ratchet's
//! in-file test limit never applies.

use super::*;

#[test]
fn char_motion_is_char_not_byte() {
    // 'a' = 0..1, '😀' = 1..5, '中' = 5..8
    let s = "a😀中";
    assert_eq!(next_char(s, 1), 5);
    assert_eq!(prev_char(s, 5), 1);
    // a non-boundary offset snaps to the boundary instead of stepping
    assert_eq!(next_char(s, 3), 5);
    assert_eq!(prev_char(s, 3), 1);
    assert_eq!(next_char(s, 5), 8);
    assert_eq!(prev_char(s, 1), 0);
    // clamped at the ends
    assert_eq!(next_char(s, 8), 8);
    assert_eq!(prev_char(s, 0), 0);
}

#[test]
fn word_motion_on_ascii_and_cjk() {
    let s = "foo bar 中"; // foo 0..3, bar 4..7, 中 8..11
    assert_eq!(next_word_start(s, 0), 4);
    assert_eq!(next_word_start(s, 4), 8);
    assert_eq!(next_word_start(s, 8), 11); // one CJK char per stop
    assert_eq!(next_word_start(s, 3), 4); // standing on whitespace
    assert_eq!(prev_word_start(s, 4), 0);
    assert_eq!(prev_word_start(s, 8), 4);
    assert_eq!(prev_word_start(s, 11), 8); // CJK: one char per stop
    assert_eq!(prev_word_start(s, 3), 0);
    assert_eq!(prev_word_start(s, 0), 0);
    assert_eq!(next_word_start(s, 11), 11);
}

#[test]
fn line_bounds_handle_lf_and_crlf() {
    let s = "ab\r\ncd\n";
    assert_eq!(line_end(s, 0), 2);
    assert_eq!(line_start(s, 4), 4);
    assert_eq!(line_end(s, 4), 6);
    assert_eq!(line_start(s, 5), 4);
    // sitting on a terminator itself
    assert_eq!(line_end(s, 2), 2); // on the \r
    assert_eq!(line_end(s, 3), 3); // on the \n
    assert_eq!(line_start(s, 0), 0);
    assert_eq!(line_start(s, 3), 0); // on the \n: still the first line
    assert_eq!(line_end(s, 6), 6);
}

#[test]
fn word_range_at_picks_ascii_word_cjk_char_or_space_run() {
    let s = "ab 中  cd"; // ab 0..2, space 2..3, 中 3..6, spaces 6..8, cd 8..10
    assert_eq!(word_range_at(s, 1), 0..2); // ASCII word
    assert_eq!(word_range_at(s, 3), 3..6); // CJK single char
    assert_eq!(word_range_at(s, 7), 6..8); // whitespace run
    assert_eq!(word_range_at(s, 8), 8..10); // another ASCII word
    assert_eq!(word_range_at("", 0), 0..0);
}

#[test]
fn next_prev_visible_walk_boundaries() {
    // "**bold** x": visible "bold" 2..6 and " x" 8..10 — every char
    // boundary inside plus both range ends.
    let b = [2usize, 3, 4, 5, 6, 8, 9, 10];
    assert_eq!(next_visible(&b, 0), Some(2));
    assert_eq!(next_visible(&b, 5), Some(6));
    assert_eq!(next_visible(&b, 7), Some(8));
    assert_eq!(next_visible(&b, 10), None, "the last boundary has no next");
    assert_eq!(prev_visible(&b, 10), Some(9));
    assert_eq!(prev_visible(&b, 6), Some(5));
    assert_eq!(prev_visible(&b, 7), Some(6));
    assert_eq!(prev_visible(&b, 2), None, "the first boundary has no prev");
    // an empty boundary table steps nowhere
    assert_eq!(next_visible(&[], 3), None);
    assert_eq!(prev_visible(&[], 3), None);
}

#[test]
fn nearest_visible_snaps_forward_then_back() {
    let b = [2usize, 5, 9];
    assert_eq!(nearest_visible(&b, 0, true), 2, "forward preferred");
    assert_eq!(nearest_visible(&b, 3, true), 5);
    assert_eq!(nearest_visible(&b, 3, false), 2);
    assert_eq!(nearest_visible(&b, 10, true), 9, "nothing forward: back");
    assert_eq!(nearest_visible(&b, 0, false), 2, "nothing back: forward");
}

#[test]
fn nearest_visible_empty_returns_pos() {
    assert_eq!(nearest_visible(&[], 7, true), 7);
    assert_eq!(nearest_visible(&[], 7, false), 7);
}
