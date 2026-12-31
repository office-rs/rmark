//! `policy_tests` — the reload decision (spec appendix G-1): a clean
//! document reloads silently, a dirty one asks the host. `OverwriteOnSave`
//! is a host-side choice after the dialog; `decide_reload` never returns it
//! — pinned by these two assertions being exhaustive over the inputs.

use super::*;

#[test]
fn decide_reload() {
    // The test's own name shadows the imported fn; qualify it.
    assert_eq!(crate::decide_reload(false), ReloadDecision::Reload);
    assert_eq!(crate::decide_reload(true), ReloadDecision::Ask);
}
