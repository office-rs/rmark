//! `watcher_tests` — the watch pipeline through the `FsEvents` fake seam
//! (suppression + debounce, no real filesystem), the notify kind mapping,
//! and the file-name filter. The one real-FS test is `#[ignore]`d and
//! hand-run only: `cargo test -p rmark-file -- --ignored`.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use super::*;

/// A source of scripted event batches: each `poll` hands out the next
/// batch, then nothing — the same seam the notify-backed source fills.
struct FakeSource {
    batches: Vec<Vec<FsEventKind>>,
}

impl FsEvents for FakeSource {
    fn poll(&mut self) -> Vec<FsEventKind> {
        if self.batches.is_empty() {
            Vec::new()
        } else {
            self.batches.remove(0)
        }
    }
}

#[test]
fn a_write_storm_debounces_to_a_single_fire() {
    let mut gate = EventGate::new(100);
    let mut source = FakeSource {
        batches: vec![
            vec![FsEventKind::Changed],
            vec![FsEventKind::Changed, FsEventKind::Changed],
        ],
    };
    // Writes at t=0 and t=50 keep re-arming from the latest instant.
    assert!(!pump(&mut source, &mut gate, 0), "armed, not yet due");
    assert!(!pump(&mut source, &mut gate, 50), "re-armed from 50");
    assert!(!pump(&mut source, &mut gate, 100));
    assert!(!pump(&mut source, &mut gate, 149));
    assert!(
        pump(&mut source, &mut gate, 150),
        "fires once after the burst quiets"
    );
    assert!(
        !pump(&mut source, &mut gate, 300),
        "and never again on its own"
    );
}

#[test]
fn events_inside_the_suppression_window_do_not_retrigger() {
    let mut gate = EventGate::new(100);
    let mut source = FakeSource {
        batches: vec![
            vec![FsEventKind::Changed, FsEventKind::Changed], // the save storm
            vec![],                                           // a quiet poll
            vec![FsEventKind::Changed],                       // an external change
        ],
    };
    // Our own save at t=0 opens a 200 ms window; the storm it triggers
    // arrives at t=10 inside it and must arm nothing.
    gate.suppress_after_save(0, 200);
    assert!(
        !pump(&mut source, &mut gate, 10),
        "the save storm is dropped"
    );
    assert!(
        !pump(&mut source, &mut gate, 150),
        "a quiet poll while suppressed: nothing was armed by the storm"
    );
    // An external change after the window closes goes through the normal
    // debounce and fires once.
    assert!(
        !pump(&mut source, &mut gate, 300),
        "the external change arms the window"
    );
    assert!(
        pump(&mut source, &mut gate, 400),
        "and it fires after the debounce"
    );
}

#[test]
fn the_source_keeps_only_events_naming_the_watched_file() {
    let target = OsString::from("watched.md");
    assert!(!names_target(
        &[PathBuf::from("D:/notes/other.md")],
        &target
    ));
    assert!(names_target(
        &[PathBuf::from("D:/notes/watched.md")],
        &target
    ));
    // An event may carry several paths: any match delivers.
    assert!(names_target(
        &[
            PathBuf::from("D:/notes/other.md"),
            PathBuf::from("D:/notes/watched.md")
        ],
        &target
    ));
    // A directory event has no file name and never matches.
    assert!(!names_target(&[PathBuf::from("D:/notes")], &target));
}

#[test]
fn notify_kinds_map_to_fs_event_kinds() {
    use notify::event::{
        AccessKind, AccessMode, CreateKind, DataChange, ModifyKind, RemoveKind, RenameMode,
    };
    use notify::EventKind;

    let event = |kind: EventKind| notify::Event {
        kind,
        paths: vec![PathBuf::from("watched.md")],
        attrs: notify::event::EventAttributes::default(),
    };

    // Any modify/write/close-write is a change.
    assert_eq!(
        kind_of(&event(EventKind::Modify(ModifyKind::Data(DataChange::Any))).kind),
        Some(FsEventKind::Changed)
    );
    assert_eq!(
        kind_of(&event(EventKind::Access(AccessKind::Close(AccessMode::Write))).kind),
        Some(FsEventKind::Changed)
    );
    // Remove and rename-away are removals.
    assert_eq!(
        kind_of(&event(EventKind::Remove(RemoveKind::Any)).kind),
        Some(FsEventKind::Removed)
    );
    assert_eq!(
        kind_of(&event(EventKind::Modify(ModifyKind::Name(RenameMode::From))).kind),
        Some(FsEventKind::Removed)
    );
    // Rename-to and a plain create (a move-in) are renames.
    assert_eq!(
        kind_of(&event(EventKind::Modify(ModifyKind::Name(RenameMode::To))).kind),
        Some(FsEventKind::Renamed)
    );
    assert_eq!(
        kind_of(&event(EventKind::Create(CreateKind::File)).kind),
        Some(FsEventKind::Renamed)
    );
    // Opens and reads carry no file-policy meaning.
    assert_eq!(
        kind_of(&event(EventKind::Access(AccessKind::Open(AccessMode::Any))).kind),
        None
    );
}

#[test]
#[ignore = "real filesystem + notify timing; hand-run: cargo test -p rmark-file -- --ignored"]
fn a_real_external_write_fires_once_and_suppression_holds() {
    let dir = std::env::temp_dir().join(format!("rmark-file-watch-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("watched.md");
    std::fs::write(&path, "first\n").unwrap();

    let fired = std::sync::Arc::new(AtomicUsize::new(0));
    let counter = std::sync::Arc::clone(&fired);
    let mut watcher = Watcher::new(
        &path,
        50,
        Box::new(move || {
            counter.fetch_add(1, Ordering::Relaxed);
        }),
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(300)); // let the watch arm

    std::fs::write(&path, "second\n").unwrap();
    std::thread::sleep(Duration::from_millis(1_000));
    let after_change = fired.load(Ordering::Relaxed);
    assert!(after_change >= 1, "the external write must fire on_change");

    // A save's suppression window swallows the storm our own write causes.
    watcher.suppress_after_save(epoch_ms(), 10_000);
    std::fs::write(&path, "third\n").unwrap();
    std::thread::sleep(Duration::from_millis(1_000));
    assert_eq!(
        fired.load(Ordering::Relaxed),
        after_change,
        "writes inside the suppression window must not fire again"
    );

    drop(watcher);
    let _ = std::fs::remove_dir_all(&dir);
}
