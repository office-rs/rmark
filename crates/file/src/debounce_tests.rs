//! `debounce_tests` — the exact scenarios of the brief (spec appendix G-1):
//! the window re-arms from every push, `due` fires once, `cancel` clears.

use super::*;

#[test]
fn debouncer_extends_on_push_and_fires_once() {
    let mut d = Debouncer::new(100);
    d.push(0);
    assert!(!d.due(99));
    assert!(d.due(100), "the window fires exactly at due_at");
    assert!(!d.due(150), "and only once");

    // A second push during the window re-arms from that later instant.
    d.push(0);
    d.push(50);
    assert!(!d.due(120), "re-armed from 50, not from 0");
    assert!(d.due(150));

    // cancel clears a pending window without firing.
    d.push(0);
    d.cancel();
    assert!(!d.due(1_000));
}
