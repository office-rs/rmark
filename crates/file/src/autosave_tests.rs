//! `autosave_tests` — the brief's scenario (spec appendix G-1): save only
//! when the document is dirty, the debounce window has elapsed, and the
//! revision has not been saved yet; a repeated notification for the same
//! revision must not extend the window.

use super::*;

#[test]
fn autosave_only_when_dirty_and_revision_moved() {
    let mut auto = AutoSave::new(100);

    // Nothing notified yet: nothing is due, dirty or not.
    assert!(!auto.should_save(true, 1, 1_000));

    auto.notify(1, 0);
    // A not-dirty call must not consume the armed window...
    assert!(!auto.should_save(false, 1, 100));
    // ...so the dirty call at the same instant still fires.
    assert!(auto.should_save(true, 1, 100));

    auto.mark_saved(1);
    assert!(
        !auto.should_save(true, 1, 1_000),
        "the saved revision never re-fires"
    );

    // A new revision re-arms; a REPEAT notification must not extend the
    // window: due at 300 despite the repeat at 290 (a re-arm would push
    // due_at to 390 and this would fail).
    auto.notify(2, 200);
    auto.notify(2, 290);
    assert!(!auto.should_save(true, 2, 299));
    assert!(auto.should_save(true, 2, 300));
}
