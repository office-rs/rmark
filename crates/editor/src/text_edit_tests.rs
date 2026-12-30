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
fn apply_edits_back_to_front_and_inverse_in_order() {
    // Both orders of the same edit set produce the same text and the same
    // inverse list (ascending by original range.start).
    for given in [
        [TextEdit::insert(3, "d"), TextEdit::insert(0, "x")],
        [TextEdit::insert(0, "x"), TextEdit::insert(3, "d")],
    ] {
        let mut s = String::from("abc");
        let inverses = apply_edits(&mut s, &given).unwrap();
        assert_eq!(s, "xabcd");
        assert_eq!(
            inverses,
            vec![TextEdit::delete(0..1), TextEdit::delete(3..4)]
        );
        // the inverses, applied left to right, restore "abc"
        for e in &inverses {
            apply_edit(&mut s, e).unwrap();
        }
        assert_eq!(s, "abc");
    }
}

#[test]
fn apply_edits_is_all_or_nothing() {
    let mut s = String::from("abc");
    // one legal edit plus one past-the-end edit: nothing is applied
    let edits = [TextEdit::insert(0, "x"), TextEdit::delete(1..9)];
    assert_eq!(apply_edits(&mut s, &edits), Err(EditError::OutOfRange));
    assert_eq!(s, "abc");
    // overlapping ranges are rejected too, text untouched
    let edits = [TextEdit::replace(0..2, "x"), TextEdit::delete(1..3)];
    assert_eq!(apply_edits(&mut s, &edits), Err(EditError::Overlapping));
    assert_eq!(s, "abc");
    // an empty edit list applies nothing
    assert_eq!(apply_edits(&mut s, &[]), Ok(vec![]));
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
