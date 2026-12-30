//! The pull→push IME bridge (appendix E-7, ported from rword's
//! ime_bridge.rs): gpui's `EntityInputHandler` is the
//! NSTextInputClient-shaped PULL model; the kernel is PUSH
//! (`ViewEvent::ImePreedit` / `ImeCommit`, `ImePreedit{""}` cancelling and
//! the kernel rendering the preedit itself). [`ImeBridge`] answers pull
//! queries from a COMPOSITION-ONLY shadow store; every mutation returns
//! the `ViewEvent`s to push — the trait impl on the view is a thin
//! delegate.

use rmark_component::ViewEvent;
use rmark_gpui_view::ime::{ImeBridge, UnmarkOutcome};

#[test]
fn replace_and_mark_maps_to_preedit() {
    let mut ime = ImeBridge::new();
    let events = ime.replace_and_mark(None, "你");
    assert_eq!(
        events,
        vec![ViewEvent::ImePreedit {
            text: "你".to_string(),
            cursor: None,
        }]
    );
    assert!(ime.is_composing());
    assert_eq!(ime.marked_range(), Some(0..1));
}

#[test]
fn mark_update_replaces_text() {
    let mut ime = ImeBridge::new();
    ime.replace_and_mark(None, "ni");
    let events = ime.replace_and_mark(None, "nihao");
    assert_eq!(
        events,
        vec![ViewEvent::ImePreedit {
            text: "nihao".to_string(),
            cursor: None,
        }]
    );
    assert_eq!(ime.text_length_utf16(), 5);
}

#[test]
fn replace_text_maps_to_commit() {
    let mut ime = ImeBridge::new();
    ime.replace_and_mark(None, "nihao");
    // MS Pinyin's Space commit is replace_text(final) WITHOUT a preceding
    // replace_and_mark of the conversion — the bridge must SYNC the
    // preedit to the final string first, or the pinyin gets committed
    // instead of the conversion.
    let events = ime.replace_text(None, "你好");
    assert_eq!(
        events,
        vec![
            ViewEvent::ImePreedit {
                text: "你好".to_string(),
                cursor: None,
            },
            ViewEvent::ImeCommit {
                text: "你好".to_string(),
            },
        ]
    );
    assert!(!ime.is_composing(), "commit clears the composition");
}

#[test]
fn plain_char_commit_is_single_event() {
    // No active composition: one ImeCommit, no preedit churn (rword
    // review C1 — the input-handler channel owns plain keys).
    let mut ime = ImeBridge::new();
    let events = ime.replace_text(None, "b");
    assert_eq!(
        events,
        vec![ViewEvent::ImeCommit {
            text: "b".to_string(),
        }]
    );
    assert!(!ime.is_composing());
}

#[test]
fn unmark_commits_marked_text() {
    // TSF's confirm-as-is commit flavor: the final string is already
    // MARKED, then the IME only calls unmark_text — per TSF semantics
    // that CONFIRMS the marked text (true cancels arrive as an empty
    // replacement first, which clears the store before unmark).
    let mut ime = ImeBridge::new();
    ime.replace_and_mark(None, "你好");
    assert_eq!(ime.marked_text(), "你好");
    assert_eq!(ime.unmark(), UnmarkOutcome::CommitMarked);
    assert!(!ime.is_composing());
    // Unmark with nothing composing is a no-op.
    assert_eq!(ime.unmark(), UnmarkOutcome::Idle);
}

#[test]
fn empty_replacement_cancels() {
    let mut ime = ImeBridge::new();
    ime.replace_and_mark(None, "ni");
    let events = ime.replace_text(None, "");
    assert_eq!(
        events,
        vec![ViewEvent::ImePreedit {
            text: String::new(),
            cursor: None,
        }]
    );
    assert!(!ime.is_composing());
    // Cancelling with nothing composing emits nothing.
    assert!(ime.cancel().is_empty());
}

#[test]
fn empty_commit_text_is_cancel_not_empty_commit() {
    let mut ime = ImeBridge::new();
    ime.replace_and_mark(None, "ni");
    let events = ime.replace_text(None, "");
    assert_eq!(events.len(), 1);
    assert!(matches!(events[0], ViewEvent::ImePreedit { .. }));
}

#[test]
fn utf16_round_trip() {
    let mut ime = ImeBridge::new();
    // 你 (1 utf16 unit) + 好 (1) + 👋 (surrogate pair, 2) = 4 units.
    ime.replace_and_mark(None, "你好👋");
    assert_eq!(ime.text_length_utf16(), 4);
    assert_eq!(ime.text_for_range(1..4), Some("好👋".to_string()));
    assert_eq!(ime.text_for_range(0..1), Some("你".to_string()));
    // Out-of-range slices answer None rather than panicking.
    assert_eq!(ime.text_for_range(3..7), None);
    assert_eq!(ime.text_for_range(3..2), None);
    // Slicing inside the surrogate pair answers None.
    assert_eq!(ime.text_for_range(2..3), None);
    // Caret sits at the end of the composition.
    assert_eq!(ime.caret_utf16(), 4);
}
