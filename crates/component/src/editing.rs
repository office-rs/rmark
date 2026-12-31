//! The editing pipeline (spec §5.12, appendices E-2/E-4/E-5/E-6/E-7/
//! E-10/E-11), behind the `editing` feature. Source is the truth: every
//! edit is a `TextEdit` against `rmark_doc::Source`'s text —
//! `replace_range` → rebuilt `Source` (fresh line index) → full reparse →
//! relayout in the current mode → scene dirty. The editor holds no text.

use crate::config::{Instant, Modifiers};
use crate::event::Key;
use crate::markdown_component::MarkdownComponent;
use crate::rendered_edit::{
    delete_visible, enter, focus_moved, home_end_visible, move_head, move_horizontally,
    move_vertically, snap_caret_visible, tab, visible_motion,
};
use rmark_doc::{LineEnding, Source};
use rmark_editor::{
    apply_edit, line_end, line_start, next_char, prev_char, GroupKind, History, TextEdit,
};

/// Blink period and undo coalescing window (appendix E-4/E-6), in ms.
const BLINK_MS: u64 = 500;
/// Viewport margin the caret is kept inside (appendix E-10), in px.
const SCROLL_MARGIN: f32 = 40.0;

/// Per-component editing state; exists exactly while the component is
/// editable (`set_editable(true)`).
pub(crate) struct EditState {
    pub(crate) history: History,
    /// The caret (selection head), a source byte offset on a char boundary.
    pub(crate) caret: usize,
    /// Keyboard-selection anchor: set by `select` / Shift motions, cleared
    /// whenever the selection collapses. Mouse drags use `drag_anchor`.
    pub(crate) anchor: Option<usize>,
    pub(crate) caret_visible: bool,
    /// Next blink flip in component-clock ms.
    pub(crate) next_blink_ms: u64,
    /// The active IME composition text (appendix E-5): displayed at the
    /// caret via `shape_preedit`, never applied to the source.
    pub(crate) preedit: Option<String>,
    /// Test seam for the merge window and the blink clock (E-6); production
    /// reads the real clock.
    pub(crate) clock_override: Option<u64>,
    /// Real-clock epoch for `now_ms`.
    epoch: Instant,
}

impl EditState {
    pub(crate) fn new() -> Self {
        EditState {
            history: History::new(),
            caret: 0,
            anchor: None,
            caret_visible: true,
            next_blink_ms: BLINK_MS,
            preedit: None,
            clock_override: None,
            epoch: Instant::now(),
        }
    }

    /// The component clock: the override when a test injected one, the real
    /// elapsed ms otherwise.
    pub(crate) fn now_ms(&self) -> u64 {
        match self.clock_override {
            Some(ms) => ms,
            None => self.epoch.elapsed().as_millis() as u64,
        }
    }
}

/// `pos` clamped into the text and snapped back onto a char boundary.
pub(crate) fn clamp_boundary(text: &str, pos: usize) -> usize {
    let mut p = pos.min(text.len());
    while p > 0 && !text.is_char_boundary(p) {
        p -= 1;
    }
    p
}

/// What [`reload_merge`](MarkdownComponent::reload_merge) did with the
/// external text (appendix G-2); the host decides what a `Conflict` means
/// (reload over the local work / save over the file / save as).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReloadOutcome {
    /// The component was clean: the external text replaced the source
    /// wholesale (a silent reload — history cleared, snapshot refreshed).
    Reloaded,
    /// The external text merged with the un-saved local edits as one undo
    /// group; the snapshot moved to the external text.
    Merged,
    /// The external changes collide with the local edits: source,
    /// revision, history and snapshot are all untouched.
    Conflict,
}

impl MarkdownComponent {
    // ----- editing surface (spec §5.12 / plan Task 2) -----

    /// Apply one `TextEdit` through the full pipeline (E-11). Errors
    /// (non-char-boundary / out-of-range) drop the edit and return false.
    pub fn apply(&mut self, edit: TextEdit) -> bool {
        self.apply_kind(edit, GroupKind::Other)
    }

    pub(crate) fn apply_kind(&mut self, edit: TextEdit, kind: GroupKind) -> bool {
        // F-6: once editable, edits apply in every layout mode — the edit
        // state (set_editable) is the only gate.
        if !self.is_editable() {
            return false;
        }
        let mut text = self.doc.text().to_owned();
        let inverse = match apply_edit(&mut text, &edit) {
            Ok(inverse) => inverse,
            // A non-boundary / out-of-range edit is dropped: the bool
            // contract is the guard (the internal call sites construct
            // boundary-safe offsets; `apply` is the public, fallible form).
            Err(_) => return false,
        };
        match self.editing.as_mut() {
            Some(state) => {
                let caret_after = edit.new_range().end.min(text.len());
                let now = state.now_ms();
                state.history.record(inverse, kind, caret_after, now);
                state.preedit = None;
                state.anchor = None;
                state.caret = caret_after;
                reset_blink(state);
            }
            None => return false,
        }
        // The edit consumed the selection (E-11's pipeline: selection =
        // None; a stale selection would replace-reject the next edit).
        self.selection = None;
        self.rebuild_doc(text);
        self.update_layout();
        self.scroll_to_caret();
        self.fire_caret_change();
        self.fire_format_change();
        true
    }

    pub fn undo(&mut self) -> bool {
        let Some(edits) = self.cancel_composition_then_undo() else {
            return false;
        };
        self.apply_history_edits(edits, false)
    }

    pub fn redo(&mut self) -> bool {
        let Some(state) = &mut self.editing else {
            return false;
        };
        let Some(edits) = state.history.redo() else {
            return false;
        };
        self.apply_history_edits(edits, true)
    }

    pub fn can_undo(&self) -> bool {
        self.editing
            .as_ref()
            .is_some_and(|state| state.history.can_undo())
    }

    pub fn can_redo(&self) -> bool {
        self.editing
            .as_ref()
            .is_some_and(|state| state.history.can_redo())
    }

    /// The selection head (source byte offset).
    pub fn cursor(&self) -> usize {
        self.editing.as_ref().map_or(0, |state| state.caret)
    }

    /// Collapse the selection onto `pos` (snapped to a char boundary).
    pub fn set_cursor(&mut self, pos: usize) {
        let text = self.doc.text().to_owned();
        if let Some(state) = &mut self.editing {
            state.caret = clamp_boundary(&text, pos);
            state.anchor = None;
        } else {
            return;
        }
        self.set_selection(None);
        focus_moved(self);
        self.fire_caret_change();
    }

    /// Select from `anchor` to `head` (both source offsets, snapped).
    pub fn select(&mut self, anchor: usize, head: usize) {
        let text = self.doc.text().to_owned();
        let (a, h) = match self.editing.as_mut() {
            Some(state) => {
                let a = clamp_boundary(&text, anchor);
                state.anchor = Some(a);
                state.caret = clamp_boundary(&text, head);
                (a, state.caret)
            }
            None => return,
        };
        self.set_selection(Some(a.min(h)..a.max(h)));
        focus_moved(self);
        self.fire_caret_change();
    }

    /// Replace the source wholesale: clears history, marks clean, caret to
    /// zero (appendix E-6).
    pub fn reload(&mut self, text: &str) {
        self.load_source(text);
        self.fire_caret_change();
    }

    /// Merge externally changed text into the document (appendix G-2).
    /// A clean component reloads silently (`Reloaded` — history cleared,
    /// the snapshot refreshed by `load_source`). A dirty one runs the
    /// three-way line merge against the saved snapshot with a one-line
    /// margin: disjoint external changes apply as ONE `GroupKind::Other`
    /// undo group with the caret and selection offsets kept (clamped onto
    /// the shifted text) and the snapshot moves to `new_text` → `Merged`
    /// — still dirty, and one undo restores the pre-merge local state.
    /// Any collision → `Conflict` with everything untouched.
    pub fn reload_merge(&mut self, new_text: &str) -> ReloadOutcome {
        if !self.is_dirty() {
            self.reload(new_text);
            return ReloadOutcome::Reloaded;
        }
        let saved = self.saved_text().to_owned();
        let current = self.doc.text().to_owned();
        let edits = match rmark_editor::three_way(&saved, &current, new_text, 1) {
            Ok(edits) => edits,
            Err(_) => return ReloadOutcome::Conflict,
        };
        // One undo group with the caret / selection kept: the anchor is
        // the selection bound that is not the caret, so `apply_group`
        // restores the very same selection, clamped onto the shifted
        // text. A dirty component always has edit state, so the only
        // failure left is a rejected application — refused, untouched.
        let caret = self.cursor();
        let anchor = self.selection.as_ref().map(|sel| {
            if sel.start == caret {
                sel.end
            } else {
                sel.start
            }
        });
        if !self.apply_group(edits, GroupKind::Other, caret, anchor) {
            return ReloadOutcome::Conflict;
        }
        self.saved_text = new_text.to_owned();
        ReloadOutcome::Merged
    }

    /// Flip the caret when the blink is due; returns whether it flipped
    /// (the host only repaints on `true`).
    pub fn tick_blink(&mut self) -> bool {
        let Some(state) = &mut self.editing else {
            return false;
        };
        let now = state.now_ms();
        if now < state.next_blink_ms {
            return false;
        }
        state.caret_visible = !state.caret_visible;
        state.next_blink_ms += BLINK_MS;
        self.needs_scene = true;
        self.scene_needs_paint = true;
        true
    }

    /// The caret rectangle in viewport coordinates, independent of blink /
    /// focus (geometry only — chrome decides visibility). Offsets the
    /// layout does not render (a trailing terminator's virtual line, a
    /// caret on a terminator byte) resolve from the nearest laid byte.
    pub fn caret_rect(&self) -> Option<rmark_layout::Rect> {
        let cursor = self.cursor();
        if let Some(rect) = self.rect_of(cursor) {
            return Some(rect);
        }
        let text = self.doc.text();
        if cursor > text.len() {
            return None;
        }
        let mut probe = cursor;
        while probe > 0 && (self.rect_of(probe).is_none() || !text.is_char_boundary(probe)) {
            probe -= 1;
        }
        let rect = self.rect_of(probe)?;
        if text[probe..cursor].contains('\n') {
            // The caret begins a virtual line below the last laid row: its
            // x sits at that row's content left edge (the layout never
            // renders the trailing empty line, digest-pinned).
            let left = self
                .rect_of(rmark_editor::line_start(text, probe))
                .unwrap_or(rect);
            Some(rmark_layout::Rect::new(
                left.x0,
                rect.y1,
                left.x0 + 2.0,
                rect.y1 + rect.height(),
            ))
        } else {
            // Same row (a caret on a terminator byte): the slot just past
            // the laid text.
            Some(rmark_layout::Rect::new(
                rect.x1,
                rect.y0,
                rect.x1 + 2.0,
                rect.y1,
            ))
        }
    }

    /// Test seam: override the component clock (merge window + blink).
    /// Injecting the override (None → Some) re-anchors the blink so a test
    /// starts from a coherent schedule; later jumps just advance the clock.
    /// Production never calls this.
    pub fn set_clock_override(&mut self, ms: Option<u64>) {
        let Some(state) = &mut self.editing else {
            return;
        };
        let fresh = state.clock_override.is_none() && ms.is_some();
        state.clock_override = ms;
        if fresh {
            state.next_blink_ms = state.now_ms() + BLINK_MS;
        }
    }

    // ----- pipeline internals -----

    /// Rebuild the document from edited text: fresh `Source` (line index),
    /// full reparse, revision bump, dirty everywhere, host callbacks.
    pub(crate) fn rebuild_doc(&mut self, text: String) {
        let revision = self.revision + 1;
        let source = Source::with_revision(text, revision);
        self.doc = rmark_parser::parse(source, &self.config.parse_options.clone());
        self.revision = revision;
        self.needs_layout = true;
        self.needs_scene = true;
        self.scene_needs_paint = true;
        if let Some(cb) = &self.on_change {
            cb(self.doc.source());
        }
        let outline = self.outline();
        if let Some(cb) = &self.on_outline_change {
            cb(&outline);
        }
    }

    /// Apply an undo/redo group's edits (no history recording — the group
    /// just crossed stacks), then the usual follow-ups.
    fn apply_history_edits(&mut self, edits: Vec<TextEdit>, redo: bool) -> bool {
        let mut text = self.doc.text().to_owned();
        let mut inverses = Vec::with_capacity(edits.len());
        // Undo lands at the earliest restored byte; redo at the latest
        // applied end.
        let mut caret: Option<std::ops::Range<usize>> = None;
        for edit in &edits {
            match apply_edit(&mut text, edit) {
                Ok(inverse) => {
                    inverses.push(inverse);
                    caret = Some(match caret {
                        None => edit.new_range(),
                        Some(existing) => {
                            existing.start.min(edit.new_range().start)
                                ..existing.end.max(edit.new_range().end)
                        }
                    });
                }
                Err(err) => {
                    debug_assert!(false, "history edit no longer applies: {err:?}");
                    return false;
                }
            }
        }
        match self.editing.as_mut() {
            Some(state) => {
                if redo {
                    state.history.redo_done(inverses);
                } else {
                    state.history.undo_done(inverses);
                }
                state.caret = match caret {
                    // undo: start of the restored region; redo: its end
                    Some(range) => {
                        if redo {
                            range.end
                        } else {
                            range.start
                        }
                    }
                    None => 0,
                };
                state.anchor = None;
                reset_blink(state);
            }
            None => return false,
        }
        self.selection = None;
        self.rebuild_doc(text);
        self.update_layout();
        self.scroll_to_caret();
        self.fire_caret_change();
        self.fire_format_change();
        true
    }

    /// Undo with E-7's composition rule: an active preedit is cancelled
    /// (its text was never applied) and the last committed group is undone.
    fn cancel_composition_then_undo(&mut self) -> Option<Vec<TextEdit>> {
        let state = self.editing.as_mut()?;
        if state.preedit.take().is_some() {
            self.needs_scene = true;
            self.scene_needs_paint = true;
        }
        state.history.undo()
    }

    /// Keep the caret visible after an edit / caret motion (E-10): clamp
    /// scroll so the caret rectangle sits inside a 40 px margin. The
    /// follow intentionally skips the content-end clamp: a caret on the
    /// virtual trailing line scrolls one row past the laid content (the
    /// layout never renders that row, so `estimate_total_height` falls
    /// short of it).
    pub(crate) fn scroll_to_caret(&mut self) {
        let Some(rect) = self.caret_rect() else {
            return;
        };
        let viewport_height = self.config.viewport_height;
        let target = if rect.y0 < SCROLL_MARGIN {
            Some(self.scroll.1 + rect.y0 - SCROLL_MARGIN)
        } else if rect.y1 > viewport_height - SCROLL_MARGIN {
            Some(self.scroll.1 + rect.y1 - viewport_height + SCROLL_MARGIN)
        } else {
            None
        };
        if let Some(y) = target {
            self.scroll.1 = y.max(0.0);
            self.needs_scene = true;
            self.scene_needs_paint = true;
        }
    }

    /// Report the caret rectangle to the host (blink never fires it).
    pub(crate) fn fire_caret_change(&mut self) {
        let rect = self.caret_rect();
        if let Some(cb) = &self.on_caret_change {
            cb(rect);
        }
    }

    /// The editing chrome for `update_scene` (appendix E-4/E-5): the caret
    /// shows while focused and not composing; an active preedit shapes as
    /// one line at the caret. Both rectangles are viewport coordinates.
    pub(crate) fn editing_chrome(
        &mut self,
    ) -> (
        Option<rmark_layout::Rect>,
        Option<rmark_renderer::PreeditChrome>,
    ) {
        let (caret_visible, preedit) = match self.editing.as_ref() {
            Some(state) => (state.caret_visible, state.preedit.clone()),
            None => return (None, None),
        };
        let at = self.caret_rect();
        let caret = if self.focused && caret_visible && preedit.is_none() {
            at
        } else {
            None
        };
        let preedit_chrome = preedit.and_then(|text| {
            let theme = self.config.theme.clone();
            self.engine
                .shape_preedit(&text, &theme)
                .and_then(|line| at.map(|at| rmark_renderer::PreeditChrome { at, line }))
        });
        (caret, preedit_chrome)
    }

    /// The options for the next layout pass: LivePreview carries the
    /// editing focus (the selection, else the caret) so the focused block
    /// lays as source lines; every other mode passes the config options
    /// untouched (focus is ignored there by contract). The editing-off
    /// variant lives in `markdown_component.rs`.
    pub(crate) fn layout_opts(&self) -> rmark_layout::LayoutOptions {
        let mut opts = self.config.layout.clone();
        if self.config.mode == rmark_layout::Mode::LivePreview && self.editing.is_some() {
            let mut focus = self.selection().unwrap_or_else(|| {
                let caret = self.cursor();
                caret..caret
            });
            // The doc-end caret (task-5 deferral): pin the block-picking
            // focus start onto the last block when the caret sits past it
            // over trailing bytes; the caret itself is untouched.
            crate::rendered_edit::clamp_focus_start(&self.doc, &mut focus);
            opts.focus = Some(focus);
        }
        opts
    }
}

/// An edit / caret landing makes the caret visible and restarts the blink.
pub(crate) fn reset_blink(state: &mut EditState) {
    state.caret_visible = true;
    state.next_blink_ms = state.now_ms() + BLINK_MS;
}

// ----- keyboard -----

/// The editable key dispatch. Returns false for keys the read-only path
/// still owns (PageUp / PageDown scrolling). Text keys during composition
/// are swallowed (E-7: the IME channel owns text while composing).
pub(crate) fn edit_key_down(component: &mut MarkdownComponent, key: Key, m: Modifiers) -> bool {
    // Ctrl+A keeps its select-all meaning while editing.
    if key == Key::A && m.ctrl {
        component.select_all();
        let len = component.source().len();
        if let Some(state) = &mut component.editing {
            state.anchor = Some(0);
            state.caret = len;
        }
        component.fire_caret_change();
        return true;
    }
    let composing = component
        .editing
        .as_ref()
        .is_some_and(|state| state.preedit.is_some());
    // Rendered / LivePreview run the task-6 visible-offset semantics;
    // Source keeps Plan D byte-for-byte (the plan's "Source unchanged"
    // constraint binds over the brief's "all modes unified" Enter note:
    // Source Enter still inserts ONE line ending).
    let rendered = component.mode() != rmark_layout::Mode::Source;
    match key {
        Key::Char(_) if composing => true,
        Key::Backspace | Key::Delete if composing => true,
        Key::Char(ch) if !m.ctrl && !m.alt => {
            // Input snapping: an invisible caret lands on the nearest
            // visible offset before the edit computes its range.
            snap_caret_visible(component);
            let caret = component.cursor();
            let (edit, kind) = match component.selection.clone() {
                // Replacing a selection is its own undo group (E-6).
                Some(sel) => (TextEdit::replace(sel, ch.to_string()), GroupKind::Replace),
                None => (TextEdit::insert(caret, ch.to_string()), GroupKind::Typing),
            };
            component.apply_kind(edit, kind);
            true
        }
        // Modified character keys are host shortcuts: never type.
        Key::Char(_) => true,
        Key::Enter => {
            if rendered {
                enter(component, m.shift);
                return true;
            }
            let ending = match component.source().dominant_line_ending() {
                LineEnding::Crlf => "\r\n",
                LineEnding::Lf => "\n",
            };
            insert_with_kind(component, ending, GroupKind::Typing);
            true
        }
        Key::Backspace => {
            if rendered {
                delete_visible(component, false);
                return true;
            }
            let caret = component.cursor();
            let edit = match component.selection.clone() {
                Some(sel) => TextEdit::delete(sel),
                None => {
                    let text = component.doc.text().to_owned();
                    let prev = prev_char(&text, caret);
                    TextEdit::delete(prev..caret)
                }
            };
            let kind = if component.selection.is_some() {
                GroupKind::Replace
            } else {
                GroupKind::Deleting
            };
            component.apply_kind(edit, kind);
            true
        }
        Key::Delete => {
            if rendered {
                delete_visible(component, true);
                return true;
            }
            let caret = component.cursor();
            let edit = match component.selection.clone() {
                Some(sel) => TextEdit::delete(sel),
                None => {
                    let text = component.doc.text().to_owned();
                    let next = next_char(&text, caret);
                    TextEdit::delete(caret..next)
                }
            };
            let kind = if component.selection.is_some() {
                GroupKind::Replace
            } else {
                GroupKind::Deleting
            };
            component.apply_kind(edit, kind);
            true
        }
        Key::Tab => {
            if rendered {
                tab(component, m.shift);
                return true;
            }
            let text = component.doc.text().to_owned();
            let indent = indent_style(&text, component.source(), component.cursor());
            insert_with_kind(component, &indent, GroupKind::Typing);
            true
        }
        Key::Escape => {
            if let Some(state) = &mut component.editing {
                state.preedit = None;
                state.anchor = None;
            }
            component.set_selection(None);
            component.needs_scene = true;
            component.scene_needs_paint = true;
            true
        }
        Key::Left => {
            if rendered {
                visible_motion(component, m, false);
            } else {
                move_horizontally(component, m, false);
            }
            true
        }
        Key::Right => {
            if rendered {
                visible_motion(component, m, true);
            } else {
                move_horizontally(component, m, true);
            }
            true
        }
        Key::Up => {
            move_vertically(component, m, false);
            true
        }
        Key::Down => {
            move_vertically(component, m, true);
            true
        }
        Key::Home => {
            if rendered {
                home_end_visible(component, false, m.shift);
                return true;
            }
            let text = component.doc.text().to_owned();
            move_head(component, m.shift, line_start(&text, component.cursor()));
            true
        }
        Key::End => {
            if rendered {
                home_end_visible(component, true, m.shift);
                return true;
            }
            let text = component.doc.text().to_owned();
            move_head(component, m.shift, line_end(&text, component.cursor()));
            true
        }
        // The read-only scroll path keeps handling these.
        Key::PageUp | Key::PageDown | Key::A => false,
    }
}

/// Insert (or selection-replace) `text` with the typing kind; a selection
/// turns the edit into its own Replace group (E-6).
pub(crate) fn insert_with_kind(component: &mut MarkdownComponent, text: &str, kind: GroupKind) {
    let caret = component.cursor();
    let (edit, kind) = match component.selection.clone() {
        Some(sel) => (TextEdit::replace(sel, text.to_owned()), GroupKind::Replace),
        None => (TextEdit::insert(caret, text.to_owned()), kind),
    };
    component.apply_kind(edit, kind);
}

/// The current line's indent style: a tab anywhere in the line's leading
/// whitespace means tabs, otherwise four spaces.
pub(crate) fn indent_style(text: &str, source: &Source, caret: usize) -> String {
    let line = source.line_of(caret);
    let style = source
        .line_range(line)
        .and_then(|range| {
            text[range]
                .chars()
                .take_while(|ch| ch.is_whitespace())
                .find(|&ch| ch == '\t')
        })
        .map_or("    ", |_| "\t");
    style.to_owned()
}

// ----- IME / paste / focus (appendix E-7) -----

/// Composition update: held as chrome only; the source is untouched. An
/// empty update cancels the composition.
pub(crate) fn ime_preedit(component: &mut MarkdownComponent, text: &str) {
    match component.editing.as_mut() {
        Some(state) => {
            state.preedit = (!text.is_empty()).then(|| text.to_owned());
        }
        None => return,
    }
    component.needs_scene = true;
    component.scene_needs_paint = true;
}

/// IME commit: replaces the selection or inserts at the caret, exactly
/// once, as its own undo group. An empty commit just clears the preedit.
pub(crate) fn ime_commit(component: &mut MarkdownComponent, text: &str) {
    if text.is_empty() {
        ime_preedit(component, "");
        return;
    }
    if component.editing.is_none() {
        return;
    }
    if component.selection.is_none() {
        snap_caret_visible(component);
    }
    let edit = match component.selection.clone() {
        Some(sel) => TextEdit::replace(sel, text.to_owned()),
        None => TextEdit::insert(component.cursor(), text.to_owned()),
    };
    component.apply_kind(edit, GroupKind::ImeCommit);
}

/// Paste (appendix E-8 + G-4): prefer the HTML flavor when it converts to
/// markdown that is non-empty and differs from the plain text (the escape
/// noise of an equal conversion buys nothing); normalize the chosen
/// string's line endings to the document's dominant style; insert as its
/// own group. Without the `html-paste` feature the html flavor is ignored
/// and the plain text pastes as before. An active composition cancels
/// first (Plan D behavior — any applied edit drops the preedit).
pub(crate) fn paste(component: &mut MarkdownComponent, text: &str, html: Option<&str>) {
    if component.editing.is_none() {
        return;
    }
    #[cfg(feature = "html-paste")]
    let chosen: String = match html.map(rmark_html::to_markdown) {
        Some(markdown) if !markdown.is_empty() && markdown != text => markdown,
        _ => text.to_owned(),
    };
    #[cfg(not(feature = "html-paste"))]
    let chosen = {
        let _ = html;
        text.to_owned()
    };
    if component.selection.is_none() {
        snap_caret_visible(component);
    }
    let normalized = match component.source().dominant_line_ending() {
        LineEnding::Crlf => chosen.replace("\r\n", "\n").replace('\n', "\r\n"),
        LineEnding::Lf => chosen.replace("\r\n", "\n").replace('\r', "\n"),
    };
    insert_with_kind(component, &normalized, GroupKind::Paste);
}

/// Mouse-driven selection changes must move the editing caret too (the
/// head is the caret; a stale `EditState.caret` would type at the previous
/// position). `anchor = None` collapses.
pub(crate) fn sync_caret(component: &mut MarkdownComponent, anchor: Option<usize>, head: usize) {
    let Some(state) = &mut component.editing else {
        return;
    };
    let text = component.doc.text().to_owned();
    state.caret = clamp_boundary(&text, head);
    state.anchor = anchor.map(|a| clamp_boundary(&text, a));
    focus_moved(component);
}

pub(crate) fn focus_gained(component: &mut MarkdownComponent) {
    if let Some(state) = &mut component.editing {
        state.caret_visible = true;
        state.next_blink_ms = state.now_ms() + BLINK_MS;
    }
}

/// Focus loss (rword's strong commit): hide the caret and force-commit an
/// active composition so no text is lost.
pub(crate) fn focus_lost(component: &mut MarkdownComponent) {
    let preedit = component
        .editing
        .as_ref()
        .and_then(|state| state.preedit.clone());
    if let Some(state) = &mut component.editing {
        state.caret_visible = false;
    }
    if let Some(text) = preedit {
        ime_commit(component, &text);
    }
}
