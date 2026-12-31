//! The debounce primitive (spec appendix G-1): a re-triggerable window on a
//! caller-supplied millisecond timeline. Pure logic — no clock of its own —
//! so hosts and tests drive it with any monotone `now_ms`.

/// A (re)triggerable delay. `push` (re)starts the window; `due` reports and
/// clears it exactly once when the window has elapsed; `cancel` drops it.
pub struct Debouncer {
    due_at: Option<u64>,
    ms: u64,
}

impl Debouncer {
    /// A debouncer with a window of `ms` milliseconds, initially idle.
    pub fn new(ms: u64) -> Self {
        Debouncer { due_at: None, ms }
    }

    /// (Re)start the window from `now_ms`. Every event in a burst re-arms
    /// from its own instant, so a storm fires only after the storm quiets.
    pub fn push(&mut self, now_ms: u64) {
        self.due_at = Some(now_ms + self.ms);
    }

    /// True exactly when the window has elapsed — and then the pending
    /// state is cleared, so a due window fires once. An idle or unelapsed
    /// window is false and left untouched.
    pub fn due(&mut self, now_ms: u64) -> bool {
        match self.due_at {
            Some(due_at) if now_ms >= due_at => {
                self.due_at = None;
                true
            }
            _ => false,
        }
    }

    /// Drop a pending window without firing.
    pub fn cancel(&mut self) {
        self.due_at = None;
    }
}
