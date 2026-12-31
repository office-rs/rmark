//! The reload decision (spec appendix G-1): what a host should do when the
//! watcher reports the file changed on disk. Pure policy — the host owns
//! the dialog and everything after it.

/// What a host should do about an external change. `OverwriteOnSave` is a
/// host-side choice after its dialog ("keep my edits", overwrite on the
/// next save); `decide_reload` never returns it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReloadDecision {
    /// The document is clean — reload silently.
    Reload,
    /// The document is dirty — ask the host's user.
    Ask,
    /// Keep the local edits and overwrite on the next save (host choice).
    OverwriteOnSave,
}

/// Clean → reload without asking; dirty → hand the decision to the host.
pub fn decide_reload(is_dirty: bool) -> ReloadDecision {
    if is_dirty {
        ReloadDecision::Ask
    } else {
        ReloadDecision::Reload
    }
}
