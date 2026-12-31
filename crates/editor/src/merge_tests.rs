//! Three-way line merge tests (Plan F, spec appendix G-2): the merge is
//! pinned byte-exactly — the one-line margin rule in both directions, the
//! displacement math for insertions above the external change, and CRLF
//! fidelity (no `\r` lost or doubled).

use std::ops::Range;

use crate::merge::{three_way, Conflict};
use crate::text_edit::{apply_edits, TextEdit};

/// Byte range of `text`'s line `n` (1-based), terminator included.
fn line_range(text: &str, line: usize) -> Range<usize> {
    let mut start = 0;
    for (index, l) in text.split_inclusive('\n').enumerate() {
        if index + 1 == line {
            return start..start + l.len();
        }
        start += l.len();
    }
    panic!("no line {line} in {text:?}");
}

/// Applies the merge's edits to `current` with the kernel's all-or-nothing
/// apply (the component does the same through `apply_group`).
fn merged(current: &str, edits: &[TextEdit]) -> String {
    let mut text = current.to_owned();
    apply_edits(&mut text, edits).expect("merged edits apply");
    text
}

#[test]
fn no_local_changes_is_a_plain_apply_of_incoming() {
    let saved = "one\ntwo\nthree\n";
    let incoming = "one\ntwo changed\nthree\n";

    let edits = three_way(saved, saved, incoming, 1).unwrap();
    // With no local changes the diff itself is the answer: one replace
    // block over line 2's exact bytes.
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].range, line_range(saved, 2));
    assert_eq!(edits[0].text, "two changed\n");
    assert_eq!(merged(saved, &edits), incoming);
}

#[test]
fn disjoint_changes_merge_both() {
    let saved: String = (1..=10).map(|i| format!("line {i}\n")).collect();
    // Local rewrites line 2, the external change rewrites line 8 — six
    // lines apart, far beyond the one-line margin.
    let mut current = saved.clone();
    current.replace_range(line_range(&saved, 2), "line 2 local\n");
    let mut incoming = saved.clone();
    incoming.replace_range(line_range(&saved, 8), "line 8 external\n");

    let edits = three_way(&saved, &current, &incoming, 1).unwrap();
    assert_eq!(
        merged(&current, &edits),
        "line 1\nline 2 local\nline 3\nline 4\nline 5\nline 6\nline 7\n\
         line 8 external\nline 9\nline 10\n",
    );
}

#[test]
fn adjacent_and_overlapping_changes_conflict() {
    let saved: String = (1..=12).map(|i| format!("row {i}\n")).collect();

    // The margin rule in both directions: local line 11 vs external line
    // 10 (external above local)…
    let mut current = saved.clone();
    current.replace_range(line_range(&saved, 11), "row 11 local\n");
    let mut incoming = saved.clone();
    incoming.replace_range(line_range(&saved, 10), "row 10 external\n");
    assert!(three_way(&saved, &current, &incoming, 1).is_err());

    // …and the mirrored case: local line 10 vs external line 11.
    let mut current = saved.clone();
    current.replace_range(line_range(&saved, 10), "row 10 local\n");
    let mut incoming = saved.clone();
    incoming.replace_range(line_range(&saved, 11), "row 11 external\n");
    assert!(three_way(&saved, &current, &incoming, 1).is_err());

    // The same line touched from both sides is an overlap conflict. The
    // struct reports the first colliding pair: the local interval carries
    // its one-line margin (that margin is what made the check fail), the
    // incoming interval points at the raw external lines, and the union
    // span is the saved range.
    let mut incoming = saved.clone();
    incoming.replace_range(line_range(&saved, 10), "row 10 external\n");
    let conflict: Conflict = three_way(&saved, &current, &incoming, 1).unwrap_err();
    assert_eq!(conflict.local_lines, 8..11, "line 10 widened by the margin");
    assert_eq!(conflict.incoming_lines, 9..10, "the raw external lines");
    assert_eq!(conflict.saved_lines, 8..11, "the union span");

    // A two-line gap still merges: the margin does not swallow the world.
    let mut current = saved.clone();
    current.replace_range(line_range(&saved, 10), "row 10 local\n");
    let mut incoming = saved.clone();
    incoming.replace_range(line_range(&saved, 12), "row 12 external\n");
    let edits = three_way(&saved, &current, &incoming, 1).unwrap();
    assert!(merged(&current, &edits).contains("row 12 external"));
}

#[test]
fn line_shift_maps_byte_offsets() {
    let saved = "a\nb\nc\nd\n";
    // Local inserts three lines above everything…
    let current = "x1\nx2\nx3\na\nb\nc\nd\n";
    // …and the external change replaces a line below the insertion.
    let incoming = "a\nb\nc\nD\n";

    let edits = three_way(&saved, &current, &incoming, 1).unwrap();
    // Saved line 4 ("d\n") is bytes 6..8; the three inserted lines shift
    // it by exactly 9 bytes ("x1\nx2\nx3\n").
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].range, 15..17);
    assert_eq!(edits[0].text, "D\n");
    assert_eq!(merged(&current, &edits), "x1\nx2\nx3\na\nb\nc\nD\n");
}

#[test]
fn mid_line_local_typing_vs_whole_line_external_rewrites_conflicts() {
    // The live round-5 loss: the local edit is an in-line commit ("ADJ"
    // typed into line 1 or line 2), the incoming rewrites BOTH of those
    // lines wholesale. The typed bytes live inside lines the incoming
    // replaces — the whole-line replace consumes them, so this must
    // refuse, never merge.
    let saved = "# baseLOCALD line\r\nsecond line here\r\nthird line\r\nDISJOINT external four";
    let incoming =
        "# base line\r\nsecond line here ADJACENT-EDIT\r\nthird line\r\nDISJOINT external four";
    let currents = [
        "ADJ# baseLOCALD line\r\nsecond line here\r\nthird line\r\nDISJOINT external four",
        "# baseLOCALD lineADJ\r\nsecond line here\r\nthird line\r\nDISJOINT external four",
        "# baseLOCALD line\r\nADJsecond line here\r\nthird line\r\nDISJOINT external four",
        "# baseLOCALD line\r\nsecond line hereADJ\r\nthird line\r\nDISJOINT external four",
    ];
    for current in currents {
        let outcome = three_way(saved, current, incoming, 1);
        assert!(outcome.is_err(), "must conflict for {current:?}");
    }
}

#[test]
fn deletion_and_insertion_from_incoming_apply() {
    let saved = "a\nb\nc\nd\ne\nf\n";
    // Local rewrote line 1 and lengthened it by 4 bytes; both incoming
    // blocks must land 4 bytes lower in the current text.
    let current = "alpha\nb\nc\nd\ne\nf\n";

    // The external side deletes line 4 outright.
    let incoming = "a\nb\nc\ne\nf\n";
    let edits = three_way(&saved, &current, &incoming, 1).unwrap();
    assert_eq!(edits.len(), 1);
    // Saved line 4 ("d\n") is bytes 6..8, shifted +4 by the local edit.
    assert_eq!(edits[0].range, 10..12);
    assert_eq!(edits[0].text, "");
    assert_eq!(merged(&current, &edits), "alpha\nb\nc\ne\nf\n");

    // …and appends a line after the last one.
    let incoming = "a\nb\nc\nd\ne\nf\nnew\n";
    let edits = three_way(&saved, &current, &incoming, 1).unwrap();
    assert_eq!(edits.len(), 1);
    // The append point is the text end: saved's end (12) shifted +4.
    assert_eq!(edits[0].range, 16..16);
    assert_eq!(edits[0].text, "new\n");
    assert_eq!(merged(&current, &edits), "alpha\nb\nc\nd\ne\nf\nnew\n");
}

#[test]
fn crlf_text_merges_by_lines() {
    let saved = "alpha\r\nbeta\r\ngamma\r\n";
    // Local rewrote line 1, the external change rewrote line 3 — two lines
    // apart, so the merge applies. `from_lines` keeps every terminator in
    // its line, so the joined payload carries the CRLFs verbatim.
    let current = "alpha local\r\nbeta\r\ngamma\r\n";
    let incoming = "alpha\r\nbeta\r\ngamma external\r\n";

    let edits = three_way(&saved, &current, &incoming, 1).unwrap();
    let text = merged(&current, &edits);
    assert_eq!(text, "alpha local\r\nbeta\r\ngamma external\r\n");
    // No `\r` lost or duplicated anywhere.
    assert_eq!(text.matches("\r\n").count(), 3);
    assert!(!text.contains("\r\r"));
    assert!(!text.contains("\n\r"));
}
