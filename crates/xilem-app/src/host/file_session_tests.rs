//! Unit tests for the host's pure file-session decisions: the selection
//! character count (fix round 3 — the live slice panic) and the autosave
//! fire gate (fix round 4 — the live 13:59 write with the toggle off,
//! which annihilated an incoming disjoint external edit).

use super::{autosave_should_write, selection_len, AutosaveGate};
use rmark_file::AutoSave;
use std::ops::Range;

/// `中文doc` — '文' spans bytes 3..6: byte 4 is mid-char.
const CJK: &str = "中文doc";

#[test]
fn valid_range_counts_chars() {
    assert_eq!(selection_len(CJK, Some(0..3)), 1);
    assert_eq!(selection_len(CJK, Some(0..9)), 5); // 中文doc — the whole string
    assert_eq!(selection_len(CJK, Some(6..9)), 3); // doc
    assert_eq!(selection_len("abc", Some(1..3)), 2);
}

#[test]
fn none_is_zero() {
    assert_eq!(selection_len(CJK, None), 0);
}

#[test]
fn out_of_bounds_range_is_zero_not_panic() {
    assert_eq!(selection_len("abc", Some(0..10)), 0);
    assert_eq!(selection_len("", Some(0..1)), 0);
}

#[test]
fn mid_char_boundary_is_zero_not_panic() {
    // The live crash: byte 4 sits inside '文' (3..6).
    assert_eq!(selection_len(CJK, Some(0..4)), 0);
    assert_eq!(selection_len(CJK, Some(4..9)), 0);
    // A range STARTING mid-char is equally refused.
    assert_eq!(selection_len(CJK, Some(5..6)), 0);
}

#[test]
fn stale_mirror_ranges_never_panic() {
    // Simulate the live flow: the mirror is the open-time text; the
    // selection comes from a longer edited text with shifted offsets.
    let mirror = "# 标题\n\n正文";
    let live_ranges: Vec<Option<Range<usize>>> = vec![
        Some(0..3),
        Some(1..7),
        Some(7..700),
        Some(2..11),
        Some(11..11),
        None,
    ];
    for range in live_ranges {
        let _ = selection_len(mirror, range);
    }
}

// ----- the autosave fire gate (fix round 4) -----

/// A gate with everything in the "may fire" state; tests flip one field.
fn open_gate() -> AutosaveGate {
    AutosaveGate {
        auto_save_on: true,
        has_file: true,
        write_in_flight: false,
        external_flow_active: false,
    }
}

#[test]
fn toggle_off_never_writes_even_when_the_policy_is_due() {
    // The 13:59 regression: the paste armed the policy, the toggle was
    // off, and an unrelated rerun (the watcher's own wake) polled it and
    // wrote pre-merge bytes over the incoming external edit.
    let mut autosave = AutoSave::new(800);
    autosave.notify(2, 0);
    let gate = AutosaveGate {
        auto_save_on: false,
        ..open_gate()
    };
    assert!(!autosave_should_write(&gate, &mut autosave, true, 2, 5_000));
}

#[test]
fn enabled_autosave_respects_the_debounce_window() {
    let mut autosave = AutoSave::new(800);
    autosave.notify(2, 100);
    let gate = open_gate();
    assert!(!autosave_should_write(&gate, &mut autosave, true, 2, 800));
    assert!(autosave_should_write(&gate, &mut autosave, true, 2, 901));
}

#[test]
fn write_in_flight_blocks_a_second_fire() {
    let mut autosave = AutoSave::new(800);
    autosave.notify(2, 100);
    let gate = AutosaveGate {
        write_in_flight: true,
        ..open_gate()
    };
    assert!(!autosave_should_write(&gate, &mut autosave, true, 2, 5_000));
}

#[test]
fn no_session_blocks_the_write() {
    let mut autosave = AutoSave::new(800);
    autosave.notify(2, 100);
    let gate = AutosaveGate {
        has_file: false,
        ..open_gate()
    };
    assert!(!autosave_should_write(&gate, &mut autosave, true, 2, 5_000));
}

#[test]
fn unsettled_external_flow_blocks_the_write() {
    // While a merge outcome or conflict choice is pending, a due write
    // would persist pre-merge bytes; the merge collects first, re-arms
    // the policy from the merged revision, and only then may it fire.
    let mut autosave = AutoSave::new(800);
    autosave.notify(2, 100);
    let gate = AutosaveGate {
        external_flow_active: true,
        ..open_gate()
    };
    assert!(!autosave_should_write(&gate, &mut autosave, true, 2, 5_000));
}

#[test]
fn clean_document_never_fires() {
    let mut autosave = AutoSave::new(800);
    autosave.notify(2, 100);
    let gate = open_gate();
    assert!(!autosave_should_write(
        &gate,
        &mut autosave,
        false,
        2,
        5_000
    ));
}

// ----- the headless host pipeline (fix round 5 regression) -----

use crate::AppState;
use rmark_component::{MarkdownComponent, MarkdownConfig, TextEdit};
use rmark_doc::LineEnding;
use rmark_file::FileDoc;
use rmark_xilem_view::{command_queue, MarkdownCommand};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The exact live round-5 strings (CRLF, no final newline).
const D0: &str = "# baseLOCALD line
second line here
third line
DISJOINT external four";
const D1: &str = "# base line
second line here ADJACENT-EDIT
third line
DISJOINT external four";

fn scratch_app(doc: FileDoc) -> AppState {
    AppState {
        commands: command_queue(),
        file: Some(doc),
        autosave: AutoSave::new(super::AUTOSAVE_DEBOUNCE_MS),
        auto_save_on: false,
        watcher: None,
        wake: rmark_xilem_view::WakeHub::new(),
        external_pending: Arc::new(AtomicBool::new(false)),
        save_recheck_after: None,
        autosave_armed: Arc::new(AtomicBool::new(false)),
        in_load: false,
        pending_save: None,
        pending_pick: None,
        pending_save_as: None,
        pending_conflict: None,
        external_doc: None,
        expected_snapshot: None,
        merge_outcome: None,
        await_merge: false,
        last_written: None,
        saved_at: None,
        source: String::new(),
        outline: Vec::new(),
        revision: 0,
        selection_len: 0,
        mode: rmark_component::Mode::Source,
        editable: true,
        format: rmark_component::FormatState::default(),
        url_prompt: None,
        saved_revision: 0,
        dark: false,
        status: String::new(),
        image_base: None,
        export_engine: Arc::new(std::sync::Mutex::new(rmark_export::ExportEngine::new())),
        pending_export_pick: None,
        pending_export: None,
        exporting: false,
    }
}

/// One loop iteration: pump (the app_logic top) then the rebuild's
/// command drain against a real component — the host's exact sequencing.
fn run_one(app: &mut AppState, component: &mut MarkdownComponent) {
    super::pump(app);
    for command in app.commands.lock().unwrap().drain(..) {
        if let MarkdownCommand::Component(f) = command {
            f(component);
        }
    }
}

/// A local edit through the component pipeline, with the host mirror the
/// Changed handler would carry.
fn type_text(app: &mut AppState, component: &mut MarkdownComponent, text: &str) {
    component.apply(TextEdit::insert(0, text.to_string()));
    app.revision = component.revision();
    app.autosave.notify(app.revision, super::epoch_ms());
}

fn open_session(app: &mut AppState, component: &mut MarkdownComponent, path: PathBuf, text: &str) {
    component.load_source(text);
    app.file = Some(FileDoc {
        path,
        bom: false,
        eol: LineEnding::Crlf,
        text: text.to_string(),
    });
    app.expected_snapshot = Some(text.to_string());
    app.source = text.to_string();
    app.revision = component.revision();
    app.saved_revision = component.revision();
}

fn external_write(app: &mut AppState, path: &PathBuf, text: &str) {
    std::fs::write(path, text).unwrap();
    app.external_pending.store(true, Ordering::Relaxed);
}

fn temp_doc(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rmark-fs5-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

/// The live round-5 shape: a dirty local edit, then an incoming that
/// rewrites the very lines the edit touched — the kernel conflicts it,
/// the host must surface the DIALOG and preserve the local bytes, never
/// merge the incoming wholesale.
#[test]
fn dirty_plus_adjacent_incoming_reaches_the_dialog_and_keeps_local() {
    let path = temp_doc("adjacent.md");
    std::fs::write(&path, D0).unwrap();
    let mut app = scratch_app(FileDoc {
        path: path.clone(),
        bom: false,
        eol: LineEnding::Crlf,
        text: D0.to_string(),
    });
    let mut component = MarkdownComponent::new_native(MarkdownConfig::default());
    component.set_editable(true);
    open_session(&mut app, &mut component, path.clone(), D0);

    type_text(&mut app, &mut component, "ADJ");
    assert!(component.is_dirty(), "the local edit marks dirty");

    external_write(&mut app, &path, D1);
    run_one(&mut app, &mut component); // the merge is pushed (conflicts)
    run_one(&mut app, &mut component); // collected

    assert!(
        app.pending_conflict.is_some(),
        "an adjacent incoming reaches the dialog"
    );
    assert!(
        component.source().text().contains("ADJ"),
        "the local bytes survive: {:?}",
        component.source().text()
    );
    assert!(component.is_dirty(), "a conflict leaves dirty untouched");
    assert_eq!(component.saved_text(), D0, "the snapshot is untouched");

    // The 保留 arm: local wins, nothing is written until the user saves —
    // and that save overwrites the incoming (OverwriteOnSave).
    super::apply_conflict_choice(&mut app, super::ConflictChoice::Keep);
    assert_eq!(app.status, "外部修改：已保留");
    assert!(component.source().text().contains("ADJ"));
    super::do_save(&mut app);
    run_one(&mut app, &mut component);
    run_one(&mut app, &mut component);
    let disk = std::fs::read_to_string(&path).unwrap();
    assert_eq!(disk, component.source().text(), "the save overwrites");
    assert!(disk.contains("ADJ"), "the local bytes land on disk");
    assert!(!component.is_dirty(), "the save closes the save point");
}

/// The drift guard (fix round 5): whatever moved the component's snapshot
/// to the typed text in the live session, a snapshot that no longer
/// equals the host's tracked merge basis must never auto-merge or
/// silently reload the incoming — the dialog decides instead.
#[test]
fn drifted_snapshot_never_silently_takes_the_incoming() {
    let path = temp_doc("drift.md");
    std::fs::write(&path, D0).unwrap();
    let mut app = scratch_app(FileDoc {
        path: path.clone(),
        bom: false,
        eol: LineEnding::Crlf,
        text: D0.to_string(),
    });
    let mut component = MarkdownComponent::new_native(MarkdownConfig::default());
    component.set_editable(true);
    open_session(&mut app, &mut component, path.clone(), D0);

    type_text(&mut app, &mut component, "ADJ");
    // The unexplained mover of the live session: the component's snapshot
    // jumps to the typed text (host expectation stays at D0). From here a
    // naive reload_merge would see no local diff and wholesale-apply (or
    // silently reload) the incoming.
    component.mark_saved();
    assert!(!component.is_dirty());

    external_write(&mut app, &path, D1);
    run_one(&mut app, &mut component);
    run_one(&mut app, &mut component);

    assert!(
        app.pending_conflict.is_some(),
        "a drifted snapshot forces the dialog"
    );
    assert_eq!(app.status, "外部修改：快照不一致，需选择");
    assert!(
        component.source().text().contains("ADJ"),
        "the local bytes survive the drift: {:?}",
        component.source().text()
    );
    assert_eq!(component.saved_text(), format!("ADJ{D0}"), "untouched");
    let disk = std::fs::read_to_string(&path).unwrap();
    assert_eq!(disk, D1, "the drift itself writes nothing");
}

/// The failed-save recheck (final review): a FAILED save opens the
/// suppression window with no storm behind it, so an external change the
/// gate dropped inside the window never sets `external_pending` — without
/// the recheck it would be lost and the user's next save would overwrite
/// it. The recheck must re-run the external flow once the window elapses;
/// the echo check makes the no-change case free.
#[test]
fn failed_save_recheck_runs_the_external_flow_after_the_window() {
    let path = temp_doc("failed_save.md");
    std::fs::write(&path, D0).unwrap();
    let mut app = scratch_app(FileDoc {
        path: path.clone(),
        bom: false,
        eol: LineEnding::Crlf,
        text: D0.to_string(),
    });
    let mut component = MarkdownComponent::new_native(MarkdownConfig::default());
    component.set_editable(true);
    open_session(&mut app, &mut component, path.clone(), D0);
    type_text(&mut app, &mut component, "ADJ");

    // A failed write, exactly the shape `start_write` leaves when the
    // closure's `write_to` errors: a pre-filled Err slot (no bytes went
    // out, no event storm follows, `last_written` stays untouched).
    app.pending_save = Some(super::PendingSave {
        slot: Arc::new(std::sync::Mutex::new(Some(Err("disk full".to_string())))),
        revision: app.revision,
        auto: true,
        adopt: None,
    });
    run_one(&mut app, &mut component); // the failure is collected
    assert_eq!(app.status, "保存失败: disk full");
    assert!(
        app.save_recheck_after.is_some(),
        "a failed save schedules the suppression-window recheck"
    );
    assert!(app.last_written.is_none(), "a failed save wrote nothing");

    // The external change lands INSIDE the window: the watcher's gate
    // drops its event (the bug shape), so `external_pending` stays false
    // — the file on disk carries the incoming text all the same. (Bare
    // `fs::write`, not the `external_write` helper: no flag is set —
    // that is exactly what the suppression window does to the event.)
    std::fs::write(&path, D1).unwrap();
    assert!(!app.external_pending.load(Ordering::Relaxed));

    // The window elapses (modeled: the recheck instant is already past) —
    // the next pump must recover the dropped event into the flow. The
    // local edit is disjoint from the incoming, so it MERGES.
    app.save_recheck_after = Some(super::epoch_ms() - 1);
    run_one(&mut app, &mut component); // the recheck arms + pushes the merge
    run_one(&mut app, &mut component); // the merge outcome is collected

    assert!(
        component.source().text().contains("DISJOINT external four")
            && component.source().text().contains("ADJ"),
        "the dropped external edit reaches the merge: {:?}",
        component.source().text()
    );
    assert!(app.save_recheck_after.is_none(), "the recheck is one-shot");
}
