//! Unit tests for the host's pure file-session decisions: the selection
//! character count (fix round 3 — the live slice panic) and the autosave
//! fire gate (fix round 4 — the live 13:59 write with the toggle off,
//! which annihilated an incoming disjoint external edit).

use super::{autosave_should_write, selection_len, AutosaveGate};
use rmark_file::AutoSave;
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

// ----- the autosave fire gate (fix round 4) -----

/// A gate with everything in the "may fire" state; tests flip one field.
fn open_gate() -> AutosaveGate {
    AutosaveGate {
        auto_save_on: true,
        has_file: true,
        write_in_flight: false,
        external_flow_active: false,
    }
}

#[test]
fn toggle_off_never_writes_even_when_the_policy_is_due() {
    // The 13:59 regression: the paste armed the policy, the toggle was
    // off, and an unrelated rerun (the watcher's own wake) polled it and
    // wrote pre-merge bytes over the incoming external edit.
    let mut autosave = AutoSave::new(800);
    autosave.notify(2, 0);
    let gate = AutosaveGate {
        auto_save_on: false,
        ..open_gate()
    };
    assert!(!autosave_should_write(&gate, &mut autosave, true, 2, 5_000));
}

#[test]
fn enabled_autosave_respects_the_debounce_window() {
    let mut autosave = AutoSave::new(800);
    autosave.notify(2, 100);
    let gate = open_gate();
    assert!(!autosave_should_write(&gate, &mut autosave, true, 2, 800));
    assert!(autosave_should_write(&gate, &mut autosave, true, 2, 901));
}

#[test]
fn write_in_flight_blocks_a_second_fire() {
    let mut autosave = AutoSave::new(800);
    autosave.notify(2, 100);
    let gate = AutosaveGate {
        write_in_flight: true,
        ..open_gate()
    };
    assert!(!autosave_should_write(&gate, &mut autosave, true, 2, 5_000));
}

#[test]
fn no_session_blocks_the_write() {
    let mut autosave = AutoSave::new(800);
    autosave.notify(2, 100);
    let gate = AutosaveGate {
        has_file: false,
        ..open_gate()
    };
    assert!(!autosave_should_write(&gate, &mut autosave, true, 2, 5_000));
}

#[test]
fn unsettled_external_flow_blocks_the_write() {
    // While a merge outcome or conflict choice is pending, a due write
    // would persist pre-merge bytes; the merge collects first, re-arms
    // the policy from the merged revision, and only then may it fire.
    let mut autosave = AutoSave::new(800);
    autosave.notify(2, 100);
    let gate = AutosaveGate {
        external_flow_active: true,
        ..open_gate()
    };
    assert!(!autosave_should_write(&gate, &mut autosave, true, 2, 5_000));
}

#[test]
fn clean_document_never_fires() {
    let mut autosave = AutoSave::new(800);
    autosave.notify(2, 100);
    let gate = open_gate();
    assert!(!autosave_should_write(
        &gate,
        &mut autosave,
        false,
        2,
        5_000
    ));
}
