//! Unit tests of `text_edit.rs`, kept out of the module file so the
//! ratchet's in-file test limit never applies.

use super::*;

#[test]
fn apply_returns_inverse_that_restores_text() {
    let mut s = String::from("a中b");
    let inv = apply_edit(&mut s, &TextEdit::insert(1, "x")).unwrap();
    assert_eq!(s, "ax中b");
    assert_eq!(inv, TextEdit::delete(1..2));
    apply_edit(&mut s, &inv).unwrap();
    assert_eq!(s, "a中b");
}

#[test]
fn replace_and_delete_inverses() {
    let mut s = String::from("abc");
    let inv = apply_edit(&mut s, &TextEdit::replace(0..3, "xy")).unwrap();
    assert_eq!(s, "xy");
    assert_eq!(inv, TextEdit::replace(0..2, "abc"));
    apply_edit(&mut s, &inv).unwrap();
    assert_eq!(s, "abc");

    let mut s = String::from("abc");
    let inv = apply_edit(&mut s, &TextEdit::delete(1..2)).unwrap();
    assert_eq!(s, "ac");
    assert_eq!(inv, TextEdit::insert(1, "b"));
    apply_edit(&mut s, &inv).unwrap();
    assert_eq!(s, "abc");
}

#[test]
fn non_boundary_and_out_of_range_are_errors() {
    // byte 1 sits inside the 3-byte '中' (0..3)
    let mut s = String::from("中b");
    assert_eq!(
        apply_edit(&mut s, &TextEdit::insert(1, "x")),
        Err(EditError::NotCharBoundary)
    );
    assert_eq!(
        apply_edit(&mut s, &TextEdit::delete(0..9)),
        Err(EditError::OutOfRange)
    );
    // both errors left the buffer untouched
    assert_eq!(s, "中b");
}
