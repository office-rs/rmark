//! The filesystem watcher (spec appendix G-1, native-only): notify watches
//! the target's parent directory, events are filtered to the target file
//! name, every surviving event re-arms a debounce window, and a dedicated
//! polling thread invokes the host callback when the window fires.
//! `suppress_after_save` drops the event storm our own write triggers, so a
//! save never re-triggers its own watcher. On wasm this module does not
//! build — browsers expose no filesystem events.
//!
//! Timelines: every `now_ms` — here and in `Debouncer` / `AutoSave` — lives
//! on one timeline the caller picks. This watcher stamps events with
//! unix-epoch milliseconds, so hosts that measure "now" the same way line
//! up with `suppress_after_save`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::debounce::Debouncer;
use crate::FileError;

// `watch`/`unwatch` come from notify's `Watcher` trait; imported anonymously
// so the name stays free for this crate's own `Watcher` struct.
use notify::Watcher as _;

/// The kind of a file event, mapped from the notify stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsEventKind {
    /// Content written, or closed after a write.
    Changed,
    /// Removed, or renamed away.
    Removed,
    /// Renamed to this name, or moved in from elsewhere.
    Renamed,
}

/// The event-source seam: yields the file events of one poll cycle. The
/// notify-backed watcher implements it over the notify stream; tests fake
/// it to drive the debounce + suppression pipeline without a filesystem.
pub trait FsEvents: Send {
    /// Drain the events accumulated since the last poll.
    fn poll(&mut self) -> Vec<FsEventKind>;
}

/// The pure gate of the watch pipeline: a debounce window plus a
/// suppression window. Shared verbatim by the watcher's polling thread and
/// the tests (through the `FsEvents` fake).
struct EventGate {
    debouncer: Debouncer,
    /// Events stamped before this instant are dropped: the write storm our
    /// own save triggers must not re-arm the debouncer.
    suppress_until: Option<u64>,
}

impl EventGate {
    fn new(debounce_ms: u64) -> Self {
        EventGate {
            debouncer: Debouncer::new(debounce_ms),
            suppress_until: None,
        }
    }

    /// Feed one event. Every kind re-arms the same window; the kind rides
    /// along so a future policy (e.g. removals treated differently) has its
    /// seam.
    fn feed(&mut self, _kind: FsEventKind, now_ms: u64) {
        if self.suppress_until.is_some_and(|until| now_ms < until) {
            return;
        }
        self.debouncer.push(now_ms);
    }

    /// Drop events stamped in `[now_ms, now_ms + window_ms)` — the storm a
    /// save of our own triggers.
    fn suppress_after_save(&mut self, now_ms: u64, window_ms: u64) {
        self.suppress_until = Some(now_ms + window_ms);
    }

    /// Consume the debounce window, one-shot.
    fn due(&mut self, now_ms: u64) -> bool {
        self.debouncer.due(now_ms)
    }
}

/// One poll cycle of the watch pipeline: drain the source, feed every event
/// through the gate, report whether the debounce fired. The watcher's
/// polling thread and the tests run exactly this path.
fn pump(source: &mut dyn FsEvents, gate: &mut EventGate, now_ms: u64) -> bool {
    for kind in source.poll() {
        gate.feed(kind, now_ms);
    }
    gate.due(now_ms)
}

/// The notify stream as an `FsEvents` source: drain the channel, keep only
/// events whose paths name the watched file, map the kinds.
struct NotifySource {
    rx: std::sync::mpsc::Receiver<notify::Event>,
    target: OsString,
}

impl FsEvents for NotifySource {
    fn poll(&mut self) -> Vec<FsEventKind> {
        let mut kinds = Vec::new();
        while let Ok(event) = self.rx.try_recv() {
            if names_target(&event.paths, &self.target) {
                if let Some(kind) = kind_of(&event.kind) {
                    kinds.push(kind);
                }
            }
        }
        kinds
    }
}

/// Whether any of the event's paths names the watched file — by
/// `Path::file_name`, never by string splitting.
fn names_target(paths: &[PathBuf], target: &OsString) -> bool {
    paths.iter().any(|path| path.file_name() == Some(target))
}

/// notify → `FsEventKind`: any write / data change / close-after-write is a
/// change; a removal or a rename-away is a removal; a rename-to or a plain
/// create (a move-in) is a rename. Opens, reads and other noise map to
/// nothing.
fn kind_of(kind: &notify::EventKind) -> Option<FsEventKind> {
    use notify::event::{AccessKind, AccessMode, ModifyKind, RenameMode};
    match kind {
        // A rename within the directory arrives as a From/To pair; a move
        // in from outside the watched directory arrives as a plain Create.
        notify::EventKind::Modify(ModifyKind::Name(RenameMode::From)) => Some(FsEventKind::Removed),
        notify::EventKind::Modify(ModifyKind::Name(RenameMode::To | RenameMode::Both)) => {
            Some(FsEventKind::Renamed)
        }
        // Any other modify — data write, metadata, `Any`/`Other` — is a
        // content change; close-after-write confirms one.
        notify::EventKind::Modify(_) => Some(FsEventKind::Changed),
        notify::EventKind::Access(AccessKind::Close(AccessMode::Write)) => {
            Some(FsEventKind::Changed)
        }
        notify::EventKind::Create(_) => Some(FsEventKind::Renamed),
        notify::EventKind::Remove(_) => Some(FsEventKind::Removed),
        _ => None,
    }
}

/// A watch on one file. Native only; on wasm this crate carries no watcher.
pub struct Watcher {
    gate: Arc<Mutex<EventGate>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// Keeps the notify watch alive for the watcher's whole life; dropping
    /// it unwatches the directory.
    _watcher: notify::RecommendedWatcher,
}

impl Watcher {
    /// Watch `path` for external changes. The parent directory is watched
    /// (notify's most portable mode) and events are filtered to `path`'s
    /// file name; every matching event re-arms a `debounce_ms` window, and
    /// `on_change` is invoked from the polling thread when it fires.
    pub fn new(
        path: &Path,
        debounce_ms: u64,
        on_change: Box<dyn Fn() + Send>,
    ) -> Result<Self, FileError> {
        let target: OsString = path
            .file_name()
            .ok_or_else(|| {
                FileError::Io(format!("watch path has no file name: {}", path.display()))
            })?
            .to_owned();
        let dir = match path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
            _ => PathBuf::from("."),
        };

        let (tx, rx) = std::sync::mpsc::channel();
        let mut watcher = notify::recommended_watcher(move |result| {
            if let Ok(event) = result {
                // A send fails only after the receiver is gone — shutdown.
                let _ = tx.send(event);
            }
        })
        .map_err(|e| FileError::Io(e.to_string()))?;
        watcher
            .watch(&dir, notify::RecursiveMode::NonRecursive)
            .map_err(|e| FileError::Io(e.to_string()))?;

        let gate = Arc::new(Mutex::new(EventGate::new(debounce_ms)));
        let stop = Arc::new(AtomicBool::new(false));

        let thread_gate = Arc::clone(&gate);
        let thread_stop = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("rmark-file-watcher".into())
            .spawn(move || {
                let mut source = NotifySource { rx, target };
                while !thread_stop.load(Ordering::Relaxed) {
                    let now = epoch_ms();
                    // The callback runs outside the lock so a host that
                    // calls `suppress_after_save` from inside it cannot
                    // deadlock.
                    let fired = {
                        let mut gate = thread_gate.lock().unwrap_or_else(PoisonError::into_inner);
                        pump(&mut source, &mut gate, now)
                    };
                    if fired {
                        on_change();
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
            })
            .map_err(|e| FileError::Io(e.to_string()))?;

        Ok(Watcher {
            gate,
            stop,
            thread: Some(thread),
            _watcher: watcher,
        })
    }

    /// Drop, until `now_ms + window_ms`, every event the pipeline sees: the
    /// storm this host's own save triggers must not re-trigger the watcher.
    /// `now_ms` is on the same timeline the events are stamped with — this
    /// watcher uses unix-epoch milliseconds.
    pub fn suppress_after_save(&mut self, now_ms: u64, window_ms: u64) {
        let mut gate = self.gate.lock().unwrap_or_else(PoisonError::into_inner);
        gate.suppress_after_save(now_ms, window_ms);
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Unix-epoch milliseconds: the timeline this watcher stamps events (and
/// suppression windows) with.
fn epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
#[path = "watcher_tests.rs"]
mod watcher_tests;
