//! The gpui host's file session (Plan F task 8, appendix G-1) — the
//! method half of `Shell` split out to keep both files under the ratchet
//! limit. The session: open / save / save-as over `rmark_file::FileDoc`,
//! the debounced autosave, the watcher with save suppression, and the
//! external-change flow (`reload_merge` outcomes → silent reload /
//! silent merge / the three-way dialog). This is a child module of
//! `shell` precisely so it can touch `Shell`'s private fields; the
//! dialogs and small helpers live in `open_file.rs`.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use gpui::{App, ClickEvent, Context, Entity, Window};
use gpui_kit::base::Disableable;
use gpui_kit::component::button::Button;
use rmark_component::ReloadOutcome;
use rmark_doc::LineEnding;
use rmark_file::{FileDoc, Watcher};

use crate::open_file::{
    conflict_dialog, epoch_ms, error_text, hhmm, pick_pdf_path, ConflictChoice,
    SAVE_SUPPRESS_WINDOW_MS, WATCHER_DEBOUNCE_MS,
};

use super::Shell;

impl Shell {
    /// The 导出 PDF toolbar button (Plan G task 6): lives here with the
    /// other file-workflow buttons so shell.rs stays under the ratchet
    /// limit. Disabled while a dialog/job is in flight.
    pub(crate) fn export_button(shell: &Entity<Self>, pending: bool) -> Button {
        let shell = shell.clone();
        Button::new("btn-export-pdf")
            .label("导出 PDF")
            .compact()
            .disabled(pending)
            .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                shell.update(cx, |shell, cx| shell.do_export_pdf(cx));
            })
    }

    /// 导出 PDF: blocking save dialog (this host's dialog idiom) → the
    /// component's text + document image urls snapshot on the main
    /// thread → the heavy work (layout, shaping, encode, write) runs on
    /// a `std::thread` (acceptance ⑤) that reports through an async
    /// channel a foreground task drains — the watcher's wake idiom.
    /// Cancel is a no-op.
    pub(crate) fn do_export_pdf(&mut self, cx: &mut Context<Self>) {
        if self.pending_export {
            return;
        }
        let stem = crate::export_pdf::title_for(self.file_doc.as_ref().map(|d| d.path.as_path()));
        let Some(target) = pick_pdf_path(&format!("{stem}.pdf")) else {
            return;
        };
        let text = self.editor.read(cx).component.source().text().to_owned();
        let urls = crate::export_pdf::collect_image_urls(self.editor.read(cx).component.document());
        let opts = crate::export_pdf::default_options(self.dark, &stem);
        let engine = Arc::clone(&self.export_engine);
        let image_base = self.image_base.clone();
        self.pending_export = true;
        self.status = "导出中…".to_string();
        cx.notify();
        let (tx, rx) = async_channel::unbounded::<Result<String, String>>();
        std::thread::Builder::new()
            .name("rmark-pdf-export".into())
            .spawn(move || {
                let result = crate::export_pdf::run_job(
                    &engine,
                    &text,
                    image_base.as_deref(),
                    &urls,
                    &opts,
                    &target,
                );
                let _ = tx.try_send(result);
            })
            .expect("export thread spawns");
        cx.spawn(async move |shell, cx| {
            if let Ok(result) = rx.recv().await {
                let _ = shell.update(cx, |shell, cx| {
                    shell.pending_export = false;
                    shell.status = match result {
                        Ok(message) => message,
                        Err(message) => format!("导出失败: {message}"),
                    };
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// 打开: dialog → `rmark_file::read` → load + fresh session and
    /// watcher. The read's BOM/EOL live in the session's `FileDoc`; the
    /// text the component receives has the BOM already stripped.
    pub(crate) fn do_open(&mut self, cx: &mut Context<Self>) {
        let Some(path) = crate::open_file::pick_markdown() else {
            return;
        };
        match rmark_file::read(&path) {
            Ok(doc) => {
                // The base goes in before the load: images request against
                // the new directory from the first render (appendix D-6).
                let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
                self.handle.set_image_base(base.clone(), cx);
                // The export resolves urls against the same base.
                self.image_base = Some(base);
                self.handle.load_source(&doc.text, cx);
                self.install_watcher(&path, cx);
                // The loaded bytes are the merge basis until the next
                // save/merge (fix round 5).
                self.expected_snapshot = Some(doc.text.clone());
                self.source = doc.text.clone();
                self.file_path = Some(path.clone());
                self.file_doc = Some(doc);
                self.last_written = None;
                self.status = "已打开".to_string();
            }
            Err(e) => {
                self.status = format!("打开失败: {}", error_text(e));
            }
        }
        cx.notify();
    }

    /// 保存: write the component's current text to the session path;
    /// without a session this is save-as (Ruling 7).
    pub(crate) fn do_save(&mut self, cx: &mut Context<Self>) {
        let target = self
            .file_doc
            .as_ref()
            .map(|doc| (doc.path.clone(), doc.bom));
        if let Some((path, bom)) = target {
            self.write_to_path(path, bom, false, false, cx);
        } else {
            self.do_save_as(cx);
        }
    }

    /// 另存为: dialog → write the component's text to the picked path
    /// (BOM carried over from the loaded file) → adopt the new session.
    pub(crate) fn do_save_as(&mut self, cx: &mut Context<Self>) {
        let default_name = self
            .file_doc
            .as_ref()
            .and_then(|doc| doc.path.file_name())
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "untitled.md".to_string());
        let Some(path) = crate::open_file::pick_save_path(&default_name) else {
            return;
        };
        let bom = self.file_doc.as_ref().map(|doc| doc.bom).unwrap_or(false);
        self.write_to_path(path, bom, false, true, cx);
    }

    /// The one write path (save, save-as, autosave): component text →
    /// `write_to` → save point closed → watcher suppressed (Ruling 3).
    /// `adopt` promotes a save-as to the new session on success.
    fn write_to_path(
        &mut self,
        path: PathBuf,
        bom: bool,
        auto: bool,
        adopt: bool,
        cx: &mut Context<Self>,
    ) {
        let revision = self.editor.read(cx).component.revision();
        let text = self.editor.read(cx).component.source().text().to_owned();
        if let Err(e) = rmark_file::write_to(&path, &text, bom) {
            self.status = format!("保存失败: {}", error_text(e));
            cx.notify();
            return;
        }
        // This write's own event storm must not re-enter the external
        // flow: drop what the watcher sees for the suppression window.
        if let Some(watcher) = &mut self.watcher {
            watcher.suppress_after_save(epoch_ms(), SAVE_SUPPRESS_WINDOW_MS);
        }
        self.last_written = Some(text.clone());
        // The written bytes are the new merge BASIS (fix round 5).
        self.expected_snapshot = Some(text.clone());
        self.handle.mark_saved(cx);
        self.autosave.mark_saved(revision);
        let stamp = hhmm();
        self.status = if auto {
            format!("已自动保存 {stamp}")
        } else {
            format!("已保存 {stamp}")
        };
        self.saved_at = Some(stamp);
        if adopt {
            let eol = match rmark_doc::dominant_eol(&text) {
                "\r\n" => LineEnding::Crlf,
                _ => LineEnding::Lf,
            };
            let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
            self.handle.set_image_base(base.clone(), cx);
            // The export resolves urls against the same base.
            self.image_base = Some(base);
            self.install_watcher(&path, cx);
            self.file_path = Some(path.clone());
            self.file_doc = Some(FileDoc {
                path,
                bom,
                eol,
                text,
            });
        }
        cx.notify();
    }

    /// The autosave expiry, driven by the heartbeat task: the `AutoSave`
    /// policy gates on dirty + window elapsed + revision unsaved. A
    /// waiting external change blocks the tick (fix round 4, the xilem
    /// host's 13:59 loss): the merge must land before any autosave
    /// overwrites the file, or the echo rule swallows the incoming edit.
    pub(crate) fn autosave_tick(&mut self, cx: &mut Context<Self>) {
        if !self.auto_save_on || self.external_pending.load(Ordering::Relaxed) {
            return;
        }
        let Some(doc) = self
            .file_doc
            .as_ref()
            .map(|doc| (doc.path.clone(), doc.bom))
        else {
            return;
        };
        let (path, bom) = doc;
        let dirty = self.editor.read(cx).component.is_dirty();
        let revision = self.editor.read(cx).component.revision();
        if !self.autosave.should_save(dirty, revision, epoch_ms()) {
            return;
        }
        self.write_to_path(path, bom, true, false, cx);
    }

    /// (Re)install the watcher for `path`; the old watcher (if any)
    /// drops, which stops its poll thread and unwatches. The callback
    /// runs on the watcher's poll thread and stays trivial: set a flag,
    /// try-send into the channel a foreground task drains. The task ends
    /// by itself when this watcher is replaced (its sender drops).
    fn install_watcher(&mut self, path: &Path, cx: &mut Context<Self>) {
        let pending = Arc::clone(&self.external_pending);
        let (tx, rx) = async_channel::unbounded::<()>();
        match Watcher::new(
            path,
            WATCHER_DEBOUNCE_MS,
            Box::new(move || {
                pending.store(true, Ordering::Relaxed);
                let _ = tx.try_send(());
            }),
        ) {
            Ok(watcher) => {
                // A replacement ends the old watcher's drain task; its
                // last failed `try_send` (if any) could leave the flag
                // stuck true until the next file event — and the stuck
                // flag blocks the autosave gate. The new watcher owns
                // the flag from here (final review).
                self.external_pending.store(false, Ordering::Relaxed);
                self.watcher = Some(watcher);
            }
            Err(e) => {
                self.status = format!("监听失败: {}", error_text(e));
                return;
            }
        }
        // One drain task per watcher; `Context::spawn` hands us the
        // shell's weak handle. A closed channel (watcher replaced or the
        // app exiting) ends the loop.
        cx.spawn(async move |shell, cx| {
            while rx.recv().await.is_ok() {
                if shell
                    .update(cx, |shell, cx| shell.on_external_change(cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    /// Watcher → main thread: read the file and hand it to
    /// `reload_merge` — the component's outcome (not the host's dirty
    /// mirror) decides the flow (Ruling 1). The merge BASIS is guarded
    /// (fix round 5): the component's snapshot must equal the text the
    /// host last loaded/wrote/merged-in (`expected_snapshot`); a drifted
    /// snapshot diffs the incoming against the wrong base and can
    /// wholesale-apply it over local work — the live round-5 loss. A
    /// drifted merge is forced to the dialog: the safe side of the
    /// cardinal constraint.
    pub(crate) fn on_external_change(&mut self, cx: &mut Context<Self>) {
        if !self.external_pending.swap(false, Ordering::Relaxed) {
            return;
        }
        let Some(path) = self.file_doc.as_ref().map(|doc| doc.path.clone()) else {
            return;
        };
        let Ok(fresh) = rmark_file::read(&path) else {
            // Deleted mid-read or momentarily locked: leave the document
            // alone; a later watcher event re-runs the flow.
            return;
        };
        // One stale trigger may survive the suppression window (Ruling
        // 3): identical bytes are our own save's echo, not an edit.
        if self.last_written.as_ref() == Some(&fresh.text) {
            return;
        }
        let drifted =
            self.expected_snapshot.as_deref() != Some(self.editor.read(cx).component.saved_text());
        let outcome = self.editor.update(cx, |view, cx| {
            let outcome = if drifted {
                ReloadOutcome::Conflict
            } else {
                view.component.reload_merge(&fresh.text)
            };
            cx.notify();
            outcome
        });
        match outcome {
            // Clean component: the external text replaced the source.
            ReloadOutcome::Reloaded => {
                self.expected_snapshot = Some(fresh.text.clone());
                self.source = fresh.text;
                self.status = "外部修改：已重载".to_string();
            }
            // Disjoint changes merged as one undo group; still dirty —
            // the autosave keeps its window and will persist the merge.
            // The merge BASIS moved to the incoming text.
            ReloadOutcome::Merged => {
                self.expected_snapshot = Some(fresh.text.clone());
                self.source = self.editor.read(cx).component.source().text().to_owned();
                self.status = "外部修改：已合并".to_string();
            }
            // Overlapping/adjacent collisions — and drifted snapshots
            // (fix round 5): the component is untouched, the user
            // decides. Blocks the UI thread by design: we are on the main
            // thread, never on the watcher's.
            ReloadOutcome::Conflict => {
                if drifted {
                    self.status = "外部修改：快照不一致，需选择".to_string();
                }
                self.conflict_flow(fresh, cx);
            }
        }
        cx.notify();
    }

    /// The three-way dialog and its outcomes (Ruling 2).
    fn conflict_flow(&mut self, doc: FileDoc, cx: &mut Context<Self>) {
        match conflict_dialog() {
            ConflictChoice::Reload => {
                self.editor.update(cx, |view, cx| {
                    view.component.reload(&doc.text);
                    cx.notify();
                });
                // The reloaded bytes are the new merge basis (fix round 5).
                self.expected_snapshot = Some(doc.text.clone());
                self.source = doc.text;
                self.last_written = None;
                self.status = "外部修改：已重载".to_string();
            }
            // OverwriteOnSave semantics: nothing happens now; the next
            // save (manual or autosave) writes the local text over the
            // file.
            ConflictChoice::Keep => {
                self.status = "外部修改：已保留".to_string();
            }
            ConflictChoice::SaveAs => self.do_save_as(cx),
        }
    }
}
