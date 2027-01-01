//! rmark native demo host — pure xilem.
//!
//! The viewer lives in a `MarkdownWidget` (rmark-xilem-view) embedded via
//! the `markdown()` view. This host owns only UI policy: the toolbar, the
//! outline sidebar, the status bar and file dialogs. All component
//! interaction goes through the command queue — toolbar buttons push
//! closures that run against the component at the next view rebuild, and
//! component callbacks arrive as view handlers. There is no winit layer
//! and no shared `Arc<Mutex<…>>` app state; background threads (file
//! watcher, autosave heartbeat) reach the loop only through the wake hub
//! (`host::file_session`, appendix G-1).

// The host is a GUI app: never allocate a console window on Windows, in debug
// builds too, so double-clicking the exe does not spawn a terminal.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use rmark_component::{LinkTarget, MarkdownComponent, MarkdownConfig, Progressive, ReloadOutcome};
use rmark_file::AutoSave;
use rmark_xilem_view::{markdown_with_config, MarkdownCommand, MarkdownCommandQueue, WakeHub};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use xilem::masonry::peniko::Color;
use xilem::view::{flex_col, flex_row, FlexExt};
use xilem::{EventLoop, WidgetView, WindowOptions, Xilem};

mod host;
mod open_url;
mod outline;
mod preflight;
mod status_bar;
mod toolbar;

use host::{export_pdf, file_session};

/// Combined application state. Plain data — every mutation flows through
/// xilem (button handlers, markdown view handlers), so no locks are
/// needed beyond the shared command queue and the wake hub.
struct AppState {
    /// Host→widget command channel. Toolbar buttons and sidebar rows push
    /// closures; the markdown view drains them into the widget on every
    /// rebuild.
    commands: MarkdownCommandQueue,
    /// The file session: path, BOM flag, dominant EOL, loaded text
    /// (appendix G-1). None = untitled scratch (the sample).
    file: Option<rmark_file::FileDoc>,
    /// Autosave policy (800 ms debounce; timestamps are epoch ms).
    autosave: AutoSave,
    /// Toolbar toggle: autosave armed at all (Ruling 4).
    auto_save_on: bool,
    /// Watch on the session file; replaced on every open / save-as.
    watcher: Option<rmark_file::Watcher>,
    /// Wake hub: the view fills it at build; watcher + heartbeat threads
    /// call `wake()` to rerun the app logic from their threads.
    wake: WakeHub,
    /// Watcher fires, coalesced (the watcher thread sets it, `pump`
    /// consumes it).
    external_pending: Arc<AtomicBool>,
    /// A FAILED save's suppression window has no storm behind it — but an
    /// external change the gate dropped inside the window must still reach
    /// the flow. `finish_save`'s Err branch schedules this timestamp;
    /// `pump` re-arms `external_pending` once `now >= save_recheck_after`
    /// (the echo check makes the no-change case free).
    save_recheck_after: Option<u64>,
    /// Heartbeat mirror of "a save could fire" (see `rearm_autosave`).
    autosave_armed: Arc<AtomicBool>,
    /// A load is in flight: the next Changed report is an open/reload,
    /// not an edit — it closes the save point instead of arming autosave.
    in_load: bool,
    /// A write (save/autosave/save-as) awaiting its result slot.
    pending_save: Option<file_session::PendingSave>,
    /// The 打开 dialog running on its worker thread (fix round 3: the UI
    /// thread never enters a modal loop). Empty slot = running, inner
    /// `None` = cancelled, inner `Some(path)` = picked.
    pending_pick: Option<file_session::DialogSlot<Option<PathBuf>>>,
    /// Same for 另存为's destination picker.
    pending_save_as: Option<file_session::DialogSlot<Option<PathBuf>>>,
    /// Same for the external-change conflict dialog's choice.
    pending_conflict: Option<file_session::DialogSlot<file_session::ConflictChoice>>,
    /// The externally read document behind the in-flight `reload_merge`.
    external_doc: Option<rmark_file::FileDoc>,
    /// The merge BASIS the host believes the component's snapshot holds:
    /// set at open, on a successful save, when a merge moves the snapshot
    /// to the incoming text, and on a conflict reload (fix round 5). A
    /// component snapshot that differs at merge time has drifted — the
    /// merge is forced to the dialog instead of risking the wholesale
    /// application of the incoming over local work.
    expected_snapshot: Option<String>,
    /// The `reload_merge` outcome slot + wait marker (filled by the
    /// command closure at rebuild; collected by `pump`).
    merge_outcome: Option<file_session::MergeOutcomeSlot>,
    await_merge: bool,
    /// The bytes this host last wrote: a surviving watcher trigger with
    /// identical content is our own echo, not an external edit.
    last_written: Option<String>,
    /// `HH:MM` of the last save, for the status bar stamp.
    saved_at: Option<String>,
    /// Mirror of the loaded text (for the selection character count).
    source: String,
    /// Heading outline mirror (on_outline_change).
    outline: Vec<rmark_component::OutlineItem>,
    /// Source revision mirror (on_change).
    revision: u64,
    /// Selection character count mirror (on_selection_change).
    selection_len: usize,
    /// Mode mirror for the toolbar label (set at open/mode toggle).
    mode: rmark_component::Mode,
    /// Editing toggle mirror (Plan D; on = source mode, text accepted).
    editable: bool,
    /// Formatting under the caret / selection (on_format_change mirror;
    /// drives the toolbar's pressed states — Plan E task 10).
    format: rmark_component::FormatState,
    /// Pending link/image URL entry row (None = row hidden).
    url_prompt: Option<toolbar::UrlPrompt>,
    /// The revision the host last marked saved (dirty = revision != this).
    saved_revision: u64,
    /// Dark theme toggle for the toolbar label.
    dark: bool,
    /// Status line text (layout-complete progress, errors, autosave and
    /// external-change stamps — Ruling 6).
    status: String,
    /// Image base directory for the view (the opened file's parent).
    image_base: Option<PathBuf>,
    /// The host-owned PDF export engine (Plan G task 6): fonts registered
    /// once at startup; the export job locks it on its own thread. Kept
    /// separate from the component's font/image world.
    export_engine: Arc<Mutex<rmark_export::ExportEngine>>,
    /// The 导出 PDF picker running on its worker thread (same slot shape
    /// as the open/save-as dialogs).
    pending_export_pick: Option<file_session::DialogSlot<Option<PathBuf>>>,
    /// The export job in flight: the thread parks the outcome; pump
    /// collects it on the next rerun.
    pending_export: Option<file_session::DialogSlot<Result<String, String>>>,
    /// Toolbar mirror: an export dialog or job is in flight (the 导出 PDF
    /// button disables on it).
    exporting: bool,
}

/// Built-in starter document so the window is never empty.
const SAMPLE: &str = "# rmark xilem 示例\n\n\
    这是一个 markdown 参考宿主：工具条切换 **编辑 / 只读**（编辑仅在源码模式接受键盘文本）。\n\n\
    ## 列表\n\n- 第一项\n- 第二项\n  - 嵌套项\n- [ ] 任务项\n\n\
    ## 代码\n\n```rust\nfn main() {\n    println!(\"Hello rmark\");\n}\n```\n\n\
    ## 表格\n\n| 名称 | 数值 |\n|---|---|\n| A | 1 |\n| B | 2 |\n\n\
    ## 链接\n\n[外部链接](https://example.com) 与 [跳到代码](#代码)。\n";

fn push(app: &mut AppState, f: impl Fn(&mut MarkdownComponent) + Send + Sync + 'static) {
    app.commands
        .lock()
        .unwrap()
        .push(MarkdownCommand::component(f));
}

fn app_logic(app: &mut AppState) -> impl WidgetView<AppState> + use<> {
    // File session first: autosave expiry, watcher events, slot collects.
    // Its status writes flow straight into the views built below. The
    // export flow collects its own slots right after (Plan G task 6).
    file_session::pump(app);
    export_pdf::pump(app);

    // The markdown widget, with the component callback surface mapped to
    // host state. Any handled callback returns Action(()), rerunning this
    // logic (status bar refresh + command-queue drain).
    let markdown_view = markdown_with_config(
        app.commands.clone(),
        MarkdownConfig {
            // Reference host: the progressive tail keeps the first paint
            // instant on large documents.
            progressive: Progressive::Idle,
            ..MarkdownConfig::default()
        },
    )
    .on_change(|app: &mut AppState, revision| {
        app.revision = revision;
        let external = app.merge_outcome.as_ref().and_then(|slot| {
            slot.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .as_ref()
                .map(|(outcome, _, _)| *outcome)
        });
        match external {
            // The external-change flow's own Changed report: the slot is
            // filled before this runs (the closure completed at rebuild).
            // A reload closes the save point; a merge stays dirty and may
            // autosave like any edit.
            Some(ReloadOutcome::Reloaded) => app.saved_revision = revision,
            // A conflict fires no Changed report at all (the component is
            // untouched); this arm only ever sees Merged.
            Some(_) => {
                app.autosave.notify(revision, file_session::epoch_ms());
            }
            None if app.in_load => {
                app.in_load = false;
                app.saved_revision = revision;
            }
            None => app.autosave.notify(revision, file_session::epoch_ms()),
        }
    })
    .on_outline_change(|app: &mut AppState, outline| app.outline = outline)
    .on_selection_change(|app: &mut AppState, sel| {
        // The mirror holds open-time text; a stale range can be out of
        // bounds or straddle a multi-byte char (the live acceptance crash)
        // — `selection_len` refuses any range that no longer slices.
        app.selection_len = file_session::selection_len(&app.source, sel);
    })
    .on_format_change(|app: &mut AppState, format| app.format = format)
    .on_link_click(|_app: &mut AppState, target| {
        // Anchors and footnotes scroll inside the component and never
        // surface here; only external urls reach the host.
        if let LinkTarget::Url(url) = target {
            open_url::open_url(&url);
        }
    })
    .on_layout_complete(|app: &mut AppState| app.status = "就绪".to_string())
    .image_base(app.image_base.clone().unwrap_or_default())
    .wake_hub(app.wake.clone())
    .flex(1.0);

    flex_col((
        toolbar::toolbar(app),
        flex_row((outline::outline_sidebar(app), markdown_view)),
        status_bar::status_bar(app),
    ))
}

fn main() -> Result<(), xilem::winit::error::EventLoopError> {
    // Startup GPU preflight (appendix D-9): reject WARP/software adapters
    // with a native dialog instead of a vello access violation.
    if let Err(msg) = preflight::preflight_gpu() {
        rfd::MessageDialog::new()
            .set_title("rmark-xilem-app")
            .set_level(rfd::MessageLevel::Error)
            .set_description(&msg)
            .show();
        std::process::exit(1);
    }

    let commands = rmark_xilem_view::command_queue();
    // Load the built-in sample through the queue (drained at the first
    // rebuild); `in_load` is born true so that load closes the save point.
    commands
        .lock()
        .unwrap()
        .push(MarkdownCommand::component(|c| c.load_source(SAMPLE)));
    let wake = WakeHub::new();
    let autosave_armed = Arc::new(AtomicBool::new(false));
    // The autosave heartbeat (Ruling 5): polls the armed flag and wakes
    // the loop through the view's proxy — see host::file_session.
    file_session::spawn_heartbeat(Arc::clone(&autosave_armed), wake.clone());
    let app_state = AppState {
        commands,
        file: None,
        autosave: AutoSave::new(file_session::AUTOSAVE_DEBOUNCE_MS),
        auto_save_on: false,
        watcher: None,
        wake,
        external_pending: Arc::new(AtomicBool::new(false)),
        save_recheck_after: None,
        autosave_armed,
        in_load: true,
        pending_save: None,
        pending_pick: None,
        pending_save_as: None,
        pending_conflict: None,
        external_doc: None,
        // The startup sample's load is the initial merge basis.
        expected_snapshot: Some(SAMPLE.to_string()),
        merge_outcome: None,
        await_merge: false,
        last_written: None,
        saved_at: None,
        source: SAMPLE.to_string(),
        outline: Vec::new(),
        revision: 0,
        selection_len: 0,
        mode: rmark_component::Mode::Rendered,
        editable: false,
        format: rmark_component::FormatState::default(),
        url_prompt: None,
        saved_revision: 0,
        dark: false,
        status: "启动中".to_string(),
        image_base: None,
        // Fonts register once here; a total failure leaves the engine
        // empty and the export reports NoFonts at export time.
        export_engine: Arc::new(Mutex::new(export_pdf::make_engine())),
        pending_export_pick: None,
        pending_export: None,
        exporting: false,
    };

    let window_options = WindowOptions::new("rmark");
    Xilem::new_simple(app_state, app_logic, window_options)
        .with_default_base_color(Color::from_rgba8(0xF3, 0xF3, 0xF3, 0xFF))
        .run_in(EventLoop::with_user_event())
}
