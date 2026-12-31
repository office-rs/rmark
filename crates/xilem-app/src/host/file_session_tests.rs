//! Unit tests for the host's selection character count: the live
//! acceptance crash (fix round 3) was a slice panic — the component's
//! selection offsets move with the edited text while the host mirror
//! holds the open-time text, and a stale offset landed inside a
//! multi-byte char.

use super::selection_len;
use std::ops::Range;

/// `中文doc` — '文' spans bytes 3..6: byte 4 is mid-char.
const CJK: &str = "中文doc";

#[test]
fn valid_range_counts_chars() {
    assert_eq!(selection_len(CJK, Some(0..3)), 1);
    assert_eq!(selection_len(CJK, Some(0..9)), 5); // 中文doc — the whole string
    assert_eq!(selection_len(CJK, Some(6..9)), 3); // doc
    assert_eq!(selection_len("abc", Some(1..3)), 2);
}

#[test]
fn none_is_zero() {
    assert_eq!(selection_len(CJK, None), 0);
}

#[test]
fn out_of_bounds_range_is_zero_not_panic() {
    assert_eq!(selection_len("abc", Some(0..10)), 0);
    assert_eq!(selection_len("", Some(0..1)), 0);
}

#[test]
fn mid_char_boundary_is_zero_not_panic() {
    // The live crash: byte 4 sits inside '文' (3..6).
    assert_eq!(selection_len(CJK, Some(0..4)), 0);
    assert_eq!(selection_len(CJK, Some(4..9)), 0);
    // A range STARTING mid-char is equally refused.
    assert_eq!(selection_len(CJK, Some(5..6)), 0);
}

#[test]
fn stale_mirror_ranges_never_panic() {
    // Simulate the live flow: the mirror is the open-time text; the
    // selection comes from a longer edited text with shifted offsets.
    let mirror = "# 标题\n\n正文";
    let live_ranges: Vec<Option<Range<usize>>> = vec![
        Some(0..3),
        Some(1..7),
        Some(7..700),
        Some(2..11),
        Some(11..11),
        None,
    ];
    for range in live_ranges {
        let _ = selection_len(mirror, range);
    }
}
