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

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use rmark_component::ReloadOutcome;
use rmark_doc::LineEnding;
use rmark_file::{FileDoc, FileError, Watcher};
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
enum ConflictChoice {
    Reload,
    Keep,
    SaveAs,
}

/// The `reload_merge` outcome slot: the outcome plus the post-merge text
/// (feeds the host's source mirror). The command closure fills it at
/// rebuild time; the next `pump` collects it.
pub(crate) type MergeOutcomeSlot = Arc<Mutex<Option<(ReloadOutcome, Option<String>)>>>;

// ----- flows the toolbar drives -----

/// 打开: dialog → `rmark_file::read` → load command + fresh session and
/// watcher. The read's BOM/EOL live in the session's `FileDoc`; the text
/// the component receives has the BOM already stripped.
pub fn do_open(app: &mut AppState) {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("Markdown", &["md", "markdown"])
        .pick_file()
    else {
        return;
    };
    match rmark_file::read(&path) {
        Ok(doc) => {
            app.in_load = true;
            let text = doc.text.clone();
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
    let target = app
        .file
        .as_ref()
        .map(|doc| (doc.path.clone(), doc.bom));
    if let Some((path, bom)) = target {
        start_write(app, path, bom, false, None);
    } else {
        do_save_as(app);
    }
}

/// 另存为: dialog → write the component's text to the picked path (BOM
/// carried over from the loaded file) → adopt the new session on success.
pub fn do_save_as(app: &mut AppState) {
    let default_name = app
        .file
        .as_ref()
        .and_then(|doc| doc.path.file_name())
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "untitled.md".to_string());
    let Some(path) = rfd::FileDialog::new()
        .add_filter("Markdown", &["md", "markdown"])
        .set_file_name(&default_name)
        .save_file()
    else {
        return;
    };
    let bom = app.file.as_ref().map(|doc| doc.bom).unwrap_or(false);
    let adopt = SaveAsTarget {
        path: path.clone(),
        bom,
    };
    start_write(app, path, bom, false, Some(adopt));
}

// ----- the pump: every rerun passes through here -----

/// Advance every file-session concern at the top of `app_logic`. Cheap
/// when idle: an armed check, slot peeks, one atomic swap. Order matters:
/// a finished write is collected BEFORE an external event is read, so the
/// echo check compares against the bytes we just wrote.
pub fn pump(app: &mut AppState) {
    rearm_autosave(app);
    tick_autosave(app);
    if let Some(save) = app.pending_save.take() {
        if !finish_save(app, save) {
            return; // slot re-armed; wait for the closure's rerun
        }
    }
    if app.external_pending.swap(false, Ordering::Relaxed) {
        if app.pending_save.is_some() {
            // A write is still in flight (this pump started one): re-read
            // only after it lands, or the echo check would miss it.
            app.external_pending.store(true, Ordering::Relaxed);
        } else {
            start_external_change(app);
        }
    }
    collect_external_change(app);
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

/// The autosave expiry: the `AutoSave` policy gates on dirty + window
/// elapsed + revision unsaved; the write itself is a command closure (the
/// component owns the text).
fn tick_autosave(app: &mut AppState) {
    if app.pending_save.is_some() || app.file.is_none() {
        return;
    }
    let dirty = app.revision != app.saved_revision;
    if !app.autosave.should_save(dirty, app.revision, epoch_ms()) {
        return;
    }
    let doc = app.file.as_ref().expect("armed implies a session");
    let path = doc.path.clone();
    let bom = doc.bom;
    start_write(app, path, bom, true, None);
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
            // echo, not an external edit (Ruling 3).
            app.last_written = Some(text);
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
    // A dialog is already up for a previous external change; keep the
    // flag set so the flow reruns after the user chose.
    if app.await_merge {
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
    push(app, move |c| {
        let outcome = c.reload_merge(&text);
        // A merge's post-state text feeds the host mirror; a reload's is
        // the external text itself.
        let merged = (outcome == ReloadOutcome::Merged).then(|| c.source().text().to_owned());
        *closure_slot.lock().unwrap() = Some((outcome, merged));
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
    let Some((outcome, merged)) = outcome else {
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
            app.source = doc.text;
            app.status = "外部修改：已重载".to_string();
        }
        // Disjoint changes merged as one undo group; still dirty — the
        // autosave keeps its window and will persist the merge.
        ReloadOutcome::Merged => {
            if let Some(text) = merged {
                app.source = text;
            }
            app.status = "外部修改：已合并".to_string();
        }
        // Overlapping/adjacent collisions: the component is untouched —
        // the user decides (Ruling 2). Blocks the UI thread by design:
        // we are on the event handler, never on the watcher thread.
        ReloadOutcome::Conflict => conflict_dialog(app, doc),
    }
}

/// The three-way dialog (Ruling 2): rfd's `YesNoCancelCustom` with the
/// three custom labels (workspace rfd enables `common-controls-v6`, so
/// Windows renders a real TaskDialog with them). Cancel (Esc) defaults to
/// keeping the local edits — the choice that loses nothing.
fn conflict_dialog(app: &mut AppState, doc: FileDoc) {
    let result = rfd::MessageDialog::new()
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
    let choice = match result {
        rfd::MessageDialogResult::Custom(label) if label == "重新加载" => {
            ConflictChoice::Reload
        }
        rfd::MessageDialogResult::Custom(label) if label == "另存为…" => {
            ConflictChoice::SaveAs
        }
        // “保留我的修改”、Cancel（Esc）、关闭对话框——都是保留本地。
        _ => ConflictChoice::Keep,
    };
    match choice {
        ConflictChoice::Reload => {
            app.in_load = true;
            let text = doc.text.clone();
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
