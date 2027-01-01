//! The xilem host's file session (Plan F task 8, appendix G-1): open /
//! save / save-as over `rmark_file::FileDoc`, the debounced autosave, the
//! filesystem watcher with save suppression, and the external-change
//! flow (`reload_merge` outcomes → silent reload / silent merge / the
//! three-way dialog).
//!
//! Threading model: the component is only reachable from the command
//! queue (drained at rebuild), so every component read/write that needs a
//! *result* goes through a shared slot — the command closure fills it
//! during rebuild, and the next rerun's [`pump`] collects it. The rerun
//! is guaranteed by the wake hub (`MarkdownWidgetAction::Wake`, sent via
//! the view's proxy from any thread). Every timestamp handed to the
//! `rmark-file` policies is unix-epoch milliseconds from one clock
//! ([`epoch_ms`]).

use std::future::Future;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use rmark_component::ReloadOutcome;
use rmark_doc::LineEnding;
use rmark_file::{AutoSave, FileDoc, FileError, Watcher};
use rmark_xilem_view::WakeHub;

use crate::push;
use crate::AppState;

/// Autosave debounce window (Ruling 4).
pub const AUTOSAVE_DEBOUNCE_MS: u64 = 800;
/// Watcher debounce window (the brief's `Watcher::new(path, 300, …)`).
pub const WATCHER_DEBOUNCE_MS: u64 = 300;
/// Watcher suppression window after every save (Ruling 3).
pub const SAVE_SUPPRESS_WINDOW_MS: u64 = 500;
/// The heartbeat's poll cadence (Ruling 5).
pub const HEARTBEAT_PERIOD_MS: u64 = 500;

/// One clock for every `rmark-file` timestamp (Ruling 3): unix-epoch ms.
pub fn epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Local `HH:MM` for the status stamps.
fn hhmm() -> String {
    chrono::Local::now().format("%H:%M").to_string()
}

/// `FileError` text for status lines.
fn error_text(e: FileError) -> String {
    match e {
        FileError::Io(msg) => msg,
        FileError::NotUtf8 => "文件不是 UTF-8".to_string(),
    }
}

/// `…\name.md` — the status bar's abbreviated path (Ruling 6).
pub fn abbreviate(path: &Path) -> String {
    match path.file_name() {
        Some(name) => format!("…{}{}", std::path::MAIN_SEPARATOR, name.to_string_lossy()),
        None => path.display().to_string(),
    }
}

/// The status bar's selection character count. The host's `source` mirror
/// holds the OPEN-time text while the component's selection offsets move
/// with the edited text — any range that no longer slices the mirror
/// cleanly (out of bounds, or straddling a multi-byte char, the live
/// acceptance crash) counts as zero instead of panicking.
pub fn selection_len(source: &str, sel: Option<Range<usize>>) -> usize {
    sel.filter(|range| {
        range.end <= source.len()
            && source.is_char_boundary(range.start)
            && source.is_char_boundary(range.end)
    })
    .map(|range| source[range].chars().count())
    .unwrap_or(0)
}

/// A dialog result still in flight: the worker thread parks the outcome
/// and wakes the loop; `pump` collects it on the next rerun. With
/// `T = Option<P>` (the picker's own cancelled-vs-picked answer), an EMPTY
/// slot means still running, `Some(None)` = cancelled, `Some(Some(p))` =
/// picked.
pub(crate) type DialogSlot<T> = Arc<Mutex<Option<T>>>;

/// Run `future` on a worker thread and park its result in a slot (fix
/// round 3): the UI thread must never enter a modal dialog loop — a modal
/// IFileDialog/TaskDialog on the dispatching thread wedges the whole event
/// loop until user input. rfd's async dialogs run their own thread; the
/// worker just awaits the future and reports through [`WakeHub`].
pub(crate) fn spawn_dialog<T: Send + 'static>(
    wake: &WakeHub,
    future: impl Future<Output = T> + Send + 'static,
) -> DialogSlot<T> {
    let slot: DialogSlot<T> = Arc::new(Mutex::new(None));
    #[cfg(not(test))]
    {
        // Production: the dialog future runs on a worker thread (the UI
        // thread must never enter a modal loop) and reports through the
        // wake hub.
        let worker_slot = Arc::clone(&slot);
        let wake = wake.clone();
        std::thread::spawn(move || {
            let result = pollster::block_on(future);
            *worker_slot.lock().unwrap() = Some(result);
            wake.wake();
        });
    }
    #[cfg(test)]
    {
        // Headless tests must not spawn real TaskDialogs/file pickers; the
        // slot simply stays unfilled — the "dialog up, unanswered" state
        // is exactly what the host-flow tests assert.
        let _ = (&future, &wake);
    }
    slot
}

/// Collect a dialog slot: `Some(value)` = the dialog finished (the value
/// is the worker's own answer, cancelled included), `None` = still running
/// or nothing in flight (a running slot goes back into app state).
pub(crate) fn collect_dialog<T>(slot: &mut Option<DialogSlot<T>>) -> Option<T> {
    let current = slot.take()?;
    let taken = current
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    if taken.is_none() {
        *slot = Some(current); // still running
    }
    taken
}

/// A save whose result is still in flight: the command closure wrote the
/// component's text to disk and parked the outcome in `slot`; `finish_save`
/// collects it on the next rerun. `adopt` promotes a save-as to the new
/// session on success.
pub(crate) struct PendingSave {
    slot: Arc<Mutex<Option<Result<String, String>>>>,
    revision: u64,
    auto: bool,
    adopt: Option<SaveAsTarget>,
}

/// The new session a save-as adopts on success.
pub(crate) struct SaveAsTarget {
    path: PathBuf,
    bom: bool,
}

/// The three-way dialog's answer (Ruling 2).
pub(crate) enum ConflictChoice {
    Reload,
    Keep,
    SaveAs,
}

/// The `reload_merge` outcome slot: the outcome, whether the merge-basis
/// guard forced it (snapshot drift), and the post-merge text (feeds the
/// host's source mirror). The command closure fills it at rebuild time;
/// the next `pump` collects it.
pub(crate) type MergeOutcomeSlot = Arc<Mutex<Option<(ReloadOutcome, bool, Option<String>)>>>;

// ----- flows the toolbar drives -----

/// 打开: async dialog (worker thread — the UI thread never enters a modal
/// loop) → on collection, `rmark_file::read` → load command + fresh
/// session and watcher. The read's BOM/EOL live in the session's
/// `FileDoc`; the text the component receives has the BOM already
/// stripped.
pub fn do_open(app: &mut AppState) {
    // One pick at a time; ignore re-clicks while a dialog is up.
    if app.pending_pick.is_some() {
        return;
    }
    let future = rfd::AsyncFileDialog::new()
        .add_filter("Markdown", &["md", "markdown"])
        .pick_file();
    app.pending_pick = Some(spawn_dialog(&app.wake, async move {
        future.await.map(|handle| handle.path().to_path_buf())
    }));
}

/// The collected 打开 answer: finish the open on the UI thread.
fn finish_open(app: &mut AppState, path: PathBuf) {
    match rmark_file::read(&path) {
        Ok(doc) => {
            app.in_load = true;
            let text = doc.text.clone();
            // The loaded bytes are the merge basis until the next
            // save/merge (fix round 5).
            app.expected_snapshot = Some(text.clone());
            push(app, move |c| c.load_source(&text));
            install_watcher(app, &path);
            app.image_base = Some(crate::host::document_io::image_base_for(&path));
            app.last_written = None;
            app.file = Some(doc);
            app.status = "已打开".to_string();
        }
        Err(e) => {
            app.status = format!("打开失败: {}", error_text(e));
        }
    }
}

/// 保存: write the component's current text to the session path; without
/// a session this is save-as (Ruling 7).
pub fn do_save(app: &mut AppState) {
    let target = app.file.as_ref().map(|doc| (doc.path.clone(), doc.bom));
    if let Some((path, bom)) = target {
        start_write(app, path, bom, false, None);
    } else {
        do_save_as(app);
    }
}

/// 另存为: async dialog (worker thread) → on collection, write the
/// component's text to the picked path (BOM carried over from the loaded
/// file) → adopt the new session on success.
pub fn do_save_as(app: &mut AppState) {
    // One save-as dialog at a time.
    if app.pending_save_as.is_some() {
        return;
    }
    let default_name = app
        .file
        .as_ref()
        .and_then(|doc| doc.path.file_name())
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "untitled.md".to_string());
    let future = rfd::AsyncFileDialog::new()
        .add_filter("Markdown", &["md", "markdown"])
        .set_file_name(&default_name)
        .save_file();
    app.pending_save_as = Some(spawn_dialog(&app.wake, async move {
        future.await.map(|handle| handle.path().to_path_buf())
    }));
}

/// The collected 另存为 answer: finish the save-as on the UI thread.
fn finish_save_as(app: &mut AppState, path: PathBuf) {
    let bom = app.file.as_ref().map(|doc| doc.bom).unwrap_or(false);
    let adopt = SaveAsTarget {
        path: path.clone(),
        bom,
    };
    start_write(app, path, bom, false, Some(adopt));
}

// ----- the pump: every rerun passes through here -----

/// Advance every file-session concern at the top of `app_logic`. Cheap
/// when idle: an armed check, slot peeks, one atomic swap. Order matters
/// (fix round 4): a finished write is collected FIRST (the echo check
/// compares against `last_written`), external changes merge NEXT, and the
/// autosave fires LAST — an autosave racing the merge overwrites the
/// incoming edit, and the echo rule would then swallow it as our own
/// write (the live 13:59 loss).
pub fn pump(app: &mut AppState) {
    rearm_autosave(app);
    if let Some(save) = app.pending_save.take() {
        if !finish_save(app, save) {
            return; // slot re-armed; wait for the closure's rerun
        }
    }
    // Cancelled pickers (`Some(None)`) just clear their slot.
    if let Some(Some(path)) = collect_dialog(&mut app.pending_pick) {
        finish_open(app, path);
    }
    if let Some(Some(path)) = collect_dialog(&mut app.pending_save_as) {
        finish_save_as(app, path);
    }
    // A failed save scheduled a recheck (its suppression window had no
    // storm behind it): once the window elapses, re-run the external
    // check — an external change the gate dropped inside the window
    // reaches the flow, and the echo check makes the no-change case free.
    if let Some(recheck_at) = app.save_recheck_after {
        if epoch_ms() >= recheck_at {
            app.save_recheck_after = None;
            app.external_pending.store(true, Ordering::Relaxed);
        }
    }
    if app.external_pending.swap(false, Ordering::Relaxed) {
        if app.pending_save.is_some() {
            // A write is still in flight: re-read only after it lands, or
            // the echo check would miss it.
            app.external_pending.store(true, Ordering::Relaxed);
        } else {
            start_external_change(app);
        }
    }
    collect_external_change(app);
    collect_conflict_choice(app);
    // The autosave runs LAST: any merge above re-armed the policy from
    // the merged revision, so a due write persists the merged text —
    // never the pre-merge bytes. With the toolbar toggle off this
    // returns at once: the gate is the toggle itself, not just the
    // heartbeat's armed mirror.
    tick_autosave(app);
}

/// Mirror the autosave-arm flag for the heartbeat thread: armed exactly
/// when a save could fire (dirty + session + toggle on) and none is in
/// flight.
fn rearm_autosave(app: &AppState) {
    let armed = app.auto_save_on
        && app.file.is_some()
        && app.pending_save.is_none()
        && app.revision != app.saved_revision;
    app.autosave_armed.store(armed, Ordering::Relaxed);
}

/// The autosave expiry (fix round 4): the write itself is a command
/// closure (the component owns the text), gated by
/// [`autosave_should_write`].
fn tick_autosave(app: &mut AppState) {
    let dirty = app.revision != app.saved_revision;
    if !autosave_should_write(
        &AutosaveGate {
            auto_save_on: app.auto_save_on,
            has_file: app.file.is_some(),
            write_in_flight: app.pending_save.is_some(),
            external_flow_active: app.await_merge || app.pending_conflict.is_some(),
        },
        &mut app.autosave,
        dirty,
        app.revision,
        epoch_ms(),
    ) {
        return;
    }
    let doc = app.file.as_ref().expect("the gate implies a session");
    let path = doc.path.clone();
    let bom = doc.bom;
    start_write(app, path, bom, true, None);
}

/// The autosave gate's snapshot of the host state (pure for tests).
struct AutosaveGate {
    /// The toolbar toggle: arming the policy (`notify` on edits/merges)
    /// never substitutes for it (the live 13:59 loss — the tick fired
    /// with the toggle off because only the heartbeat's wake was gated).
    auto_save_on: bool,
    has_file: bool,
    write_in_flight: bool,
    /// A merge outcome or conflict choice still pending: a due write
    /// would persist pre-merge bytes.
    external_flow_active: bool,
}

/// The autosave fire decision, pure for tests (fix round 4): the gate
/// first, then the policy's dirty/debounce/revision checks.
fn autosave_should_write(
    gate: &AutosaveGate,
    autosave: &mut AutoSave,
    dirty: bool,
    revision: u64,
    now_ms: u64,
) -> bool {
    if !gate.auto_save_on || !gate.has_file || gate.write_in_flight || gate.external_flow_active {
        return false;
    }
    autosave.should_save(dirty, revision, now_ms)
}

/// Push the write command (component text → disk) and park the slot.
/// `adopt` promotes the session when this is a save-as.
fn start_write(
    app: &mut AppState,
    path: PathBuf,
    bom: bool,
    auto: bool,
    adopt: Option<SaveAsTarget>,
) {
    let slot: Arc<Mutex<Option<Result<String, String>>>> = Arc::new(Mutex::new(None));
    let revision = app.revision;
    let closure_slot = Arc::clone(&slot);
    push(app, move |c| {
        let text = c.source().text().to_owned();
        let result = rmark_file::write_to(&path, &text, bom)
            .map(|()| text)
            .map_err(error_text);
        *closure_slot.lock().unwrap() = Some(result);
    });
    // This write's own event storm must not re-enter the external flow
    // (Ruling 3): drop what the watcher sees for the suppression window.
    // The window opens before the outcome is known — a FAILED save has no
    // storm, so `finish_save`'s Err branch schedules a recheck that
    // recovers any external change the gate dropped meanwhile.
    let now = epoch_ms();
    if let Some(watcher) = &mut app.watcher {
        watcher.suppress_after_save(now, SAVE_SUPPRESS_WINDOW_MS);
    }
    app.pending_save = Some(PendingSave {
        slot,
        revision,
        auto,
        adopt,
    });
    // The closure runs at this rerun's rebuild; the next pump collects.
    app.wake.wake();
}

/// Collect a finished write. False = the slot was somehow not filled yet
/// (defensive: the save stays pending).
fn finish_save(app: &mut AppState, save: PendingSave) -> bool {
    let result = save
        .slot
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    match result {
        Some(Ok(text)) => {
            // Remember our own bytes: a stale watcher trigger that survives
            // the suppression window carrying exactly this text is our own
            // echo, not an external edit (Ruling 3). The written bytes are
            // also the new merge BASIS (fix round 5): the component's
            // `mark_saved` snapshot must equal them, and the host tracks
            // that expectation for the drift guard.
            app.last_written = Some(text.clone());
            app.expected_snapshot = Some(text);
            push(app, |c| c.mark_saved());
            app.saved_revision = save.revision;
            app.autosave.mark_saved(save.revision);
            let stamp = hhmm();
            app.status = if save.auto {
                format!("已自动保存 {stamp}")
            } else {
                format!("已保存 {stamp}")
            };
            app.saved_at = Some(stamp);
            if let Some(target) = save.adopt {
                adopt_session(app, target);
            }
            true
        }
        Some(Err(e)) => {
            app.status = format!("保存失败: {e}");
            // This save wrote nothing, so the suppression window opened in
            // `start_write` has no storm behind it — but an external change
            // dropped inside the window must not be lost (the user's next
            // save would overwrite it): re-run the external check once the
            // window elapses. The echo check makes the no-change case free
            // (`last_written` is untouched by a failed save).
            app.save_recheck_after = Some(epoch_ms() + SAVE_SUPPRESS_WINDOW_MS);
            true
        }
        None => {
            app.pending_save = Some(save);
            false
        }
    }
}

/// A successful save-as becomes the session: new `FileDoc`, a watcher on
/// the new path, the save point closed.
fn adopt_session(app: &mut AppState, target: SaveAsTarget) {
    let text = app.last_written.clone().unwrap_or_default();
    let eol = match rmark_doc::dominant_eol(&text) {
        "\r\n" => LineEnding::Crlf,
        _ => LineEnding::Lf,
    };
    install_watcher(app, &target.path);
    app.image_base = Some(crate::host::document_io::image_base_for(&target.path));
    app.file = Some(FileDoc {
        path: target.path,
        bom: target.bom,
        eol,
        text,
    });
}

// ----- external changes -----

/// Watcher fires are coalesced into one flag; this is the handler. Reads
/// the file and asks the component to `reload_merge` it — the component's
/// outcome (not the host's dirty mirror) decides the flow (Ruling 1).
fn start_external_change(app: &mut AppState) {
    // A merge outcome is pending, or the conflict dialog is still up on
    // its worker thread: keep the flag set so the flow reruns after the
    // current one settles.
    if app.await_merge || app.pending_conflict.is_some() {
        app.external_pending.store(true, Ordering::Relaxed);
        return;
    }
    let Some(doc) = app.file.as_ref().map(|doc| doc.path.clone()) else {
        return;
    };
    let fresh = match rmark_file::read(&doc) {
        Ok(fresh) => fresh,
        Err(_) => {
            // Deleted mid-read or momentarily locked: leave the document
            // alone; a later watcher event re-runs the flow.
            return;
        }
    };
    // One stale trigger may survive the suppression window (Ruling 3):
    // identical bytes are our own save's echo, not an external edit.
    if Some(&fresh.text) == app.last_written.as_ref() {
        return;
    }
    let slot: MergeOutcomeSlot = Arc::new(Mutex::new(None));
    app.in_load = false;
    let closure_slot = Arc::clone(&slot);
    let text = fresh.text.clone();
    // The merge BASIS (fix round 5): the component's snapshot must equal
    // the text the host last loaded/wrote/merged-in — the disk basis it
    // tracks in `expected_snapshot`. A snapshot that drifted (moved
    // without the host's knowledge) diffs the incoming against the wrong
    // base and can wholesale-apply it over local work — the live round-5
    // loss. A drifted merge is forced to the dialog: the safe side of the
    // cardinal constraint (三方合并不丢用户数据).
    let expected = app.expected_snapshot.clone();
    push(app, move |c| {
        let drifted = expected.as_deref() != Some(c.saved_text());
        let outcome = if drifted {
            ReloadOutcome::Conflict
        } else {
            c.reload_merge(&text)
        };
        // A merge's post-state text feeds the host mirror; a reload's is
        // the external text itself.
        let merged = (outcome == ReloadOutcome::Merged).then(|| c.source().text().to_owned());
        *closure_slot.lock().unwrap() = Some((outcome, drifted, merged));
    });
    app.external_doc = Some(fresh);
    app.merge_outcome = Some(slot);
    app.await_merge = true;
    // Reloaded / Merged rerun via their own Changed reports; Conflict
    // (nothing fires) needs this wake to reach the dialog.
    app.wake.wake();
}

/// Collect the `reload_merge` outcome and act on it.
fn collect_external_change(app: &mut AppState) {
    if !app.await_merge {
        return;
    }
    let outcome = app.merge_outcome.as_ref().and_then(|slot| {
        slot.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    });
    let Some((outcome, drifted, merged)) = outcome else {
        return; // the closure has not run yet
    };
    app.await_merge = false;
    app.merge_outcome = None;
    let Some(doc) = app.external_doc.take() else {
        return;
    };
    match outcome {
        // Clean component: the external text replaced the source silently.
        ReloadOutcome::Reloaded => {
            app.expected_snapshot = Some(doc.text.clone());
            app.source = doc.text;
            app.status = "外部修改：已重载".to_string();
        }
        // Disjoint changes merged as one undo group; still dirty — the
        // autosave keeps its window and will persist the merge. The merge
        // BASIS moved to the incoming text: the host's expectation tracks
        // it.
        ReloadOutcome::Merged => {
            app.expected_snapshot = Some(doc.text.clone());
            if let Some(text) = merged {
                app.source = text;
            }
            app.status = "外部修改：已合并".to_string();
        }
        // Overlapping/adjacent collisions — and drifted snapshots (fix
        // round 5): the component is untouched, the user decides. The
        // dialog runs on a worker thread (fix round 3: never a modal loop
        // on the UI thread); the doc stays parked in `external_doc` until
        // the choice lands — the choice's arms need it (reload text,
        // save-as basis).
        ReloadOutcome::Conflict => {
            app.external_doc = Some(doc);
            if drifted {
                app.status = "外部修改：快照不一致，需选择".to_string();
            }
            spawn_conflict_dialog(app);
        }
    }
}

/// The three-way dialog (Ruling 2): rfd's `YesNoCancelCustom` with the
/// three custom labels (workspace rfd enables `common-controls-v6`, so
/// Windows renders a real TaskDialog with them), shown through rfd's
/// async API on a worker thread. Cancel (Esc) defaults to keeping the
/// local edits — the choice that loses nothing.
fn spawn_conflict_dialog(app: &mut AppState) {
    let future = rfd::AsyncMessageDialog::new()
        .set_title("外部修改")
        .set_level(rfd::MessageLevel::Warning)
        .set_description(
            "文件已被外部程序修改，且与本地未保存的修改冲突。\n\n\
             重新加载：放弃本地修改，载入文件内容。\n\
             保留我的修改：继续在本地编辑，保存时覆盖文件。\n\
             另存为…：把本地修改写入一个新文件。",
        )
        .set_buttons(rfd::MessageButtons::YesNoCancelCustom(
            "重新加载".to_string(),
            "保留我的修改".to_string(),
            "另存为…".to_string(),
        ))
        .show();
    app.pending_conflict = Some(spawn_dialog(&app.wake, async move {
        // "Keep my edits", Cancel (Esc), and closing the dialog all keep
        // the local state.
        match future.await {
            rfd::MessageDialogResult::Custom(label) if label == "重新加载" => {
                ConflictChoice::Reload
            }
            rfd::MessageDialogResult::Custom(label) if label == "另存为…" => {
                ConflictChoice::SaveAs
            }
            _ => ConflictChoice::Keep,
        }
    }));
}

/// The collected conflict choice: apply it on the UI thread.
fn apply_conflict_choice(app: &mut AppState, choice: ConflictChoice) {
    let Some(doc) = app.external_doc.take() else {
        return;
    };
    match choice {
        ConflictChoice::Reload => {
            app.in_load = true;
            let text = doc.text.clone();
            // The reloaded bytes are the new merge basis (fix round 5).
            app.expected_snapshot = Some(text.clone());
            push(app, move |c| c.reload(&text));
            app.source = doc.text;
            app.last_written = None;
            app.status = "外部修改：已重载".to_string();
        }
        // OverwriteOnSave semantics: nothing happens now; the next save
        // (manual or autosave) writes the local text over the file.
        ConflictChoice::Keep => {
            app.status = "外部修改：已保留".to_string();
        }
        ConflictChoice::SaveAs => do_save_as(app),
    }
}

/// The conflict dialog's worker thread answered: apply the choice. Until
/// it lands, `external_doc` stays parked (and a second dialog is not
/// spawned — `spawn_conflict_dialog` runs once per conflict).
fn collect_conflict_choice(app: &mut AppState) {
    if let Some(choice) = collect_dialog(&mut app.pending_conflict) {
        apply_conflict_choice(app, choice);
    }
}

// ----- watcher + heartbeat plumbing -----

/// (Re)install the watcher for `path`; the old watcher (if any) drops,
/// which stops its poll thread and unwatches. The callback runs on the
/// watcher's poll thread and stays trivial: set a flag, wake the loop.
pub fn install_watcher(app: &mut AppState, path: &Path) {
    let pending = Arc::clone(&app.external_pending);
    let wake = app.wake.clone();
    match Watcher::new(
        path,
        WATCHER_DEBOUNCE_MS,
        Box::new(move || {
            pending.store(true, Ordering::Relaxed);
            wake.wake();
        }),
    ) {
        Ok(watcher) => app.watcher = Some(watcher),
        Err(e) => app.status = format!("监听失败: {}", error_text(e)),
    }
}

/// The autosave heartbeat (Ruling 5): a plain thread that polls the armed
/// flag every 500 ms and wakes the loop through the view's proxy (the
/// pin's `EventLoopProxy` route — `ViewCtx::proxy` → winit user event →
/// app logic rerun). The loop stays idle when nothing is pending.
pub fn spawn_heartbeat(armed: Arc<AtomicBool>, wake: WakeHub) {
    std::thread::Builder::new()
        .name("rmark-autosave-heartbeat".into())
        .spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_millis(HEARTBEAT_PERIOD_MS));
            if armed.load(Ordering::Relaxed) {
                // A dead loop just keeps this cheap thread sleeping; the
                // process exits kill it.
                wake.wake();
            }
        })
        .expect("heartbeat thread spawns");
}

#[cfg(test)]
#[path = "file_session_tests.rs"]
mod file_session_tests;
