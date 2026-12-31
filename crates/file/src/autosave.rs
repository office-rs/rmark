//! The autosave policy (spec appendix G-1): the debounce window plus "the
//! revision must have moved". Pure logic on a caller-supplied millisecond
//! timeline; the host decides when a save is actually written.

use crate::debounce::Debouncer;

/// Decides when an autosave fires. `notify` re-arms the window for each new
/// revision (a repeat notification for the same revision must not extend
/// it); `should_save` is true only when the document is dirty, the window
/// has elapsed, and the revision has not been saved yet.
pub struct AutoSave {
    debounce: Debouncer,
    /// The revision `notify` saw last — a repeat does not re-arm.
    notified_revision: u64,
    /// The revision `mark_saved` recorded last.
    saved_revision: u64,
}

impl AutoSave {
    /// An autosave policy with a `debounce_ms` quiet window, nothing saved.
    pub fn new(debounce_ms: u64) -> Self {
        AutoSave {
            debounce: Debouncer::new(debounce_ms),
            notified_revision: 0,
            saved_revision: 0,
        }
    }

    /// The document moved to `revision` at `now_ms`. Only the first
    /// notification of a revision re-arms the window; typing bursts that
    /// keep producing the same revision number cannot extend the wait.
    pub fn notify(&mut self, revision: u64, now_ms: u64) {
        if revision != self.notified_revision {
            self.notified_revision = revision;
            self.debounce.push(now_ms);
        }
    }

    /// True only when the document is dirty, the debounce window has
    /// elapsed, and `revision` has not been saved yet. A false return never
    /// consumes the armed window: a not-dirty poll must not cost the later
    /// dirty one its fire.
    pub fn should_save(&mut self, is_dirty: bool, revision: u64, now_ms: u64) -> bool {
        if !is_dirty || revision == self.saved_revision {
            return false;
        }
        self.debounce.due(now_ms)
    }

    /// Record that `revision` is on disk.
    pub fn mark_saved(&mut self, revision: u64) {
        self.saved_revision = revision;
    }
}
