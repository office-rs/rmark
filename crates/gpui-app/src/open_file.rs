//! File dialogs and small host utilities (Plan F task 8): the same rfd
//! dialog stack as the xilem host — open / save-as pickers, the three-way
//! external-change dialog, plus the epoch-ms clock, the `HH:MM` stamp and
//! the abbreviated status-bar path. (The two hosts share no code; these
//! are deliberate parallels.)

use rfd::MessageDialogResult;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Autosave debounce window (Ruling 4).
pub(crate) const AUTOSAVE_DEBOUNCE_MS: u64 = 800;
/// Watcher debounce window (the brief's `Watcher::new(path, 300, …)`).
pub(crate) const WATCHER_DEBOUNCE_MS: u64 = 300;
/// Watcher suppression window after every save (Ruling 3).
pub(crate) const SAVE_SUPPRESS_WINDOW_MS: u64 = 500;
/// The gpui heartbeat cadence (Ruling 5).
pub(crate) const HEARTBEAT_PERIOD_MS: u64 = 500;

/// One clock for every `rmark-file` timestamp (Ruling 3): unix-epoch ms.
pub(crate) fn epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Local `HH:MM` for the status stamps.
pub(crate) fn hhmm() -> String {
    chrono::Local::now().format("%H:%M").to_string()
}

/// `FileError` text for status lines.
pub(crate) fn error_text(e: rmark_file::FileError) -> String {
    match e {
        rmark_file::FileError::Io(msg) => msg,
        rmark_file::FileError::NotUtf8 => "文件不是 UTF-8".to_string(),
    }
}

/// `…\name.md` — the status bar's abbreviated path (Ruling 6).
pub(crate) fn abbreviate(path: &Path) -> String {
    match path.file_name() {
        Some(name) => format!("…{}{}", std::path::MAIN_SEPARATOR, name.to_string_lossy()),
        None => path.display().to_string(),
    }
}

/// Prompt for one `.md`/`.markdown` file (blocking, UI thread only).
pub(crate) fn pick_markdown() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Markdown", &["md", "markdown"])
        .pick_file()
}

/// Prompt for a save destination (blocking, UI thread only).
pub(crate) fn pick_save_path(default_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Markdown", &["md", "markdown"])
        .set_file_name(default_name)
        .save_file()
}

/// Prompt for the PDF export destination (blocking, UI thread only;
/// Plan G task 6).
pub(crate) fn pick_pdf_path(default_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("PDF", &["pdf"])
        .set_file_name(default_name)
        .save_file()
}

/// The three-way dialog's answer (Ruling 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConflictChoice {
    Reload,
    Keep,
    SaveAs,
}

/// The three-way external-change dialog (Ruling 2): rfd's
/// `YesNoCancelCustom` with the three custom labels (the workspace rfd
/// enables `common-controls-v6`, so Windows renders a real TaskDialog
/// with them). Cancel (Esc) defaults to keeping the local edits — the
/// choice that loses nothing. Blocks the UI thread: call it from an
/// event handler only, never from the watcher's poll thread.
pub(crate) fn conflict_dialog() -> ConflictChoice {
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
    match result {
        MessageDialogResult::Custom(label) if label == "重新加载" => ConflictChoice::Reload,
        MessageDialogResult::Custom(label) if label == "另存为…" => ConflictChoice::SaveAs,
        // "Keep my edits", Cancel (Esc), and closing the dialog all keep
        // the local state.
        _ => ConflictChoice::Keep,
    }
}
