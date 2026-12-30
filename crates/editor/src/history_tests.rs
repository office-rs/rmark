//! Unit tests of `history.rs`, kept out of the module file so the ratchet's
//! in-file test limit never applies.

use super::*;

#[test]
fn typing_merges_within_window_and_splits_after() {
    let mut h = History::new();
    // type 'a' (inverse deletes 1 byte at 0, caret 1), then 'b' 100 ms later:
    // the second keystroke joins the open group.
    assert!(!h.record(TextEdit::delete(0..1), GroupKind::Typing, 1, 0));
    assert!(h.record(TextEdit::delete(1..2), GroupKind::Typing, 2, 100));
    // 600 ms after the last keystroke the window has closed: new group.
    assert!(!h.record(TextEdit::delete(2..3), GroupKind::Typing, 3, 700));
    // LIFO undo: the late keystroke first, then the merged pair.
    let mut s = String::from("abc");
    let edits = h.undo().unwrap();
    assert_eq!(edits, vec![TextEdit::delete(2..3)]);
    for e in &edits {
        apply_edit(&mut s, e).unwrap();
    }
    assert_eq!(s, "ab");
    let edits = h.undo().unwrap();
    // newest record first, so left-to-right application is range-valid
    assert_eq!(edits, vec![TextEdit::delete(1..2), TextEdit::delete(0..1)]);
    for e in &edits {
        apply_edit(&mut s, e).unwrap();
    }
    assert_eq!(s, "");
    assert!(!h.can_undo());
}

#[test]
fn backspace_merges_adjacent_deletes_only() {
    let mut h = History::new();
    // two backspaces on "abc": deletes 2..3 then 1..2, caret walks 3→2→1
    assert!(!h.record(TextEdit::insert(2, "c"), GroupKind::Deleting, 2, 0));
    assert!(h.record(TextEdit::insert(1, "b"), GroupKind::Deleting, 1, 50));
    // a keystroke between deletes starts a new group
    assert!(!h.record(TextEdit::delete(1..2), GroupKind::Typing, 2, 60));
    let mut s = String::from("ab"); // after "abc" → backspace×2 → "a" → type 'b'
    let edits = h.undo().unwrap();
    assert_eq!(edits, vec![TextEdit::delete(1..2)]); // only the typed 'b'
    for e in &edits {
        apply_edit(&mut s, e).unwrap();
    }
    assert_eq!(s, "a");
    let edits = h.undo().unwrap();
    assert_eq!(
        edits,
        vec![TextEdit::insert(1, "b"), TextEdit::insert(2, "c")]
    );
    for e in &edits {
        apply_edit(&mut s, e).unwrap();
    }
    assert_eq!(s, "abc");
}

#[test]
fn non_adjacent_backspace_does_not_merge() {
    let mut h = History::new();
    // backspace at caret 3, then jump the caret to 0 and backspace there:
    // the spans are not adjacent, so a new group opens.
    assert!(!h.record(TextEdit::insert(2, "c"), GroupKind::Deleting, 2, 0));
    assert!(!h.record(TextEdit::insert(0, "a"), GroupKind::Deleting, 1, 10));
    assert_eq!(h.undo().unwrap().len(), 1);
    assert_eq!(h.undo().unwrap().len(), 1);
    assert!(h.undo().is_none());
}

#[test]
fn replace_paste_ime_always_open_new_group() {
    let mut h = History::new();
    // all at the same offset, same millisecond: never merged
    assert!(!h.record(TextEdit::replace(0..1, "o1"), GroupKind::Replace, 1, 0));
    assert!(!h.record(TextEdit::replace(0..1, "o2"), GroupKind::Replace, 1, 0));
    assert!(!h.record(TextEdit::delete(0..5), GroupKind::Paste, 1, 0));
    assert!(!h.record(TextEdit::delete(0..3), GroupKind::ImeCommit, 1, 0));
    assert!(!h.record(TextEdit::delete(0..2), GroupKind::Other, 1, 0));
    for _ in 0..5 {
        assert_eq!(h.undo().unwrap().len(), 1);
    }
    assert!(h.undo().is_none());
}

#[test]
fn undo_redo_roundtrip_restores_bytes() {
    let mut h = History::new();
    let mut s = String::from("hello");
    // three separate groups: paste, paste (never merges with paste), replace
    let inv = apply_edit(&mut s, &TextEdit::insert(5, " wo")).unwrap();
    h.record(inv, GroupKind::Paste, 8, 0);
    let inv = apply_edit(&mut s, &TextEdit::insert(8, "rld")).unwrap();
    h.record(inv, GroupKind::Paste, 11, 1000);
    let inv = apply_edit(&mut s, &TextEdit::replace(0..5, "Hello")).unwrap();
    h.record(inv, GroupKind::Replace, 5, 2000);
    assert_eq!(s, "Hello world");
    assert!(h.can_undo());
    assert!(!h.can_redo());

    // undo all three, handing back each group's redo edits like the
    // component does
    let edits = h.undo().unwrap();
    assert!(h.can_redo());
    let redo_edits: Vec<TextEdit> = edits
        .iter()
        .map(|e| apply_edit(&mut s, e).unwrap())
        .collect();
    assert_eq!(s, "hello world");
    h.undo_done(redo_edits);

    let edits = h.undo().unwrap();
    let redo_edits: Vec<TextEdit> = edits
        .iter()
        .map(|e| apply_edit(&mut s, e).unwrap())
        .collect();
    assert_eq!(s, "hello wo");
    h.undo_done(redo_edits);

    let edits = h.undo().unwrap();
    let redo_edits: Vec<TextEdit> = edits
        .iter()
        .map(|e| apply_edit(&mut s, e).unwrap())
        .collect();
    assert_eq!(s, "hello");
    h.undo_done(redo_edits);
    assert!(!h.can_undo());
    assert!(h.can_redo());

    // redo all three
    let edits = h.redo().unwrap();
    let redo_inverses: Vec<TextEdit> = edits
        .iter()
        .map(|e| apply_edit(&mut s, e).unwrap())
        .collect();
    assert_eq!(s, "hello wo");
    h.redo_done(redo_inverses);

    let edits = h.redo().unwrap();
    let redo_inverses: Vec<TextEdit> = edits
        .iter()
        .map(|e| apply_edit(&mut s, e).unwrap())
        .collect();
    assert_eq!(s, "hello world");
    h.redo_done(redo_inverses);

    let edits = h.redo().unwrap();
    let redo_inverses: Vec<TextEdit> = edits
        .iter()
        .map(|e| apply_edit(&mut s, e).unwrap())
        .collect();
    assert_eq!(s, "Hello world");
    h.redo_done(redo_inverses);
    assert!(h.can_undo());
    assert!(!h.can_redo());
}

#[test]
fn record_group_is_one_undo_unit_and_never_merges() {
    let mut h = History::new();
    // Two whole-group records inside the merge window: each is its own undo
    // unit — record_group never merges, not even with the same kind.
    h.record_group(
        vec![TextEdit::replace(0..1, "X")],
        GroupKind::Transform,
        1,
        0,
    );
    h.record_group(vec![TextEdit::insert(5, "!")], GroupKind::Transform, 6, 100);
    // A typing record right after must not join the transform group either.
    h.record(TextEdit::delete(6..7), GroupKind::Typing, 7, 150);
    // LIFO undo: exactly one unit per undo — the typing record, then each
    // whole transform group.
    assert_eq!(h.undo().unwrap(), vec![TextEdit::delete(6..7)]);
    assert_eq!(h.undo().unwrap(), vec![TextEdit::insert(5, "!")]);
    assert_eq!(h.undo().unwrap(), vec![TextEdit::replace(0..1, "X")]);
    assert!(h.undo().is_none());
}

#[test]
fn record_group_ignores_empty_inverse_lists() {
    // a no-op transform (empty apply_edits result) must not push a wedge
    // group: undo() never pops a group whose inverse is empty, so an empty
    // record_group would hide every older unit below it forever
    let mut h = History::new();
    h.record(TextEdit::delete(0..1), GroupKind::Typing, 1, 0);
    h.record_group(vec![], GroupKind::Transform, 1, 10);
    // history is unchanged: the typing group is still the one to undo
    assert!(h.can_undo());
    assert_eq!(h.undo().unwrap(), vec![TextEdit::delete(0..1)]);
    assert!(!h.can_undo());
    // and on a fresh history an empty record_group must not make undo
    // possible at all
    let mut h = History::new();
    h.record_group(vec![], GroupKind::Transform, 0, 0);
    assert!(!h.can_undo());
    assert!(h.undo().is_none());
}

#[test]
fn new_edit_after_undo_drops_redo() {
    let mut h = History::new();
    h.record(TextEdit::delete(0..1), GroupKind::Typing, 1, 0);
    h.record(TextEdit::delete(1..2), GroupKind::Replace, 1, 10);
    h.undo();
    assert!(h.can_redo());
    h.record(TextEdit::delete(0..1), GroupKind::Typing, 1, 20);
    assert!(!h.can_redo());
    assert!(h.can_undo()); // the fresh record's open group counts
}
