//! `rmark-file` — byte-faithful file IO and the file-event policy of Plan F
//! (spec appendix G-1). Layer 7: it reads and writes the user's bytes and
//! hosts the debounce / autosave / reload / watch decisions; the hosts own
//! the dialogs, the editor component and the event loop.
//!
//! The contract everywhere: **IO never normalizes**. `read` strips the BOM
//! (remembering it in `FileDoc.bom`) and keeps every other byte — line
//! endings, whitespace, tabs, the presence or absence of a final newline —
//! exactly as the user wrote it. `write` restores the BOM per `doc.bom` and
//! writes the text byte-for-byte; it never converts line endings (the
//! editor's insertion rules own that policy). On wasm this crate exposes
//! only its types and pure policy modules — the browser SDK's `./file`
//! entry owns real file IO there, and browsers have no file watching.

mod autosave;
mod debounce;
mod io;
mod policy;

#[cfg(not(target_arch = "wasm32"))]
mod watcher;

pub use autosave::AutoSave;
pub use debounce::Debouncer;
pub use io::{FileDoc, FileError};
pub use policy::{decide_reload, ReloadDecision};

#[cfg(not(target_arch = "wasm32"))]
pub use io::{read, write, write_to};
#[cfg(not(target_arch = "wasm32"))]
pub use watcher::{FsEventKind, FsEvents, Watcher};

#[cfg(test)]
#[path = "debounce_tests.rs"]
mod debounce_tests;

#[cfg(test)]
#[path = "autosave_tests.rs"]
mod autosave_tests;

#[cfg(test)]
#[path = "policy_tests.rs"]
mod policy_tests;

#[cfg(test)]
#[path = "io_tests.rs"]
mod io_tests;
