//! The editing pipeline (spec §5.12, appendices E-2/E-4/E-5/E-6/E-7/
//! E-10/E-11), behind the `editing` feature. Source is the truth: every
//! edit is a `TextEdit` against `rmark_doc::Source`'s text —
//! `replace_range` → rebuilt `Source` (fresh line index) → full reparse →
//! relayout in the current mode → scene dirty. The editor holds no text.

use crate::config::{Instant, Modifiers};
use crate::event::Key;
use crate::markdown_component::MarkdownComponent;
use rmark_doc::{LineEnding, Source};
use rmark_editor::{
    apply_edit, line_end, line_start, next_char, next_word_start, prev_char, prev_word_start,
    GroupKind, History, TextEdit,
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
        self.fire_caret_change();
    }

    /// Replace the source wholesale: clears history, marks clean, caret to
    /// zero (appendix E-6).
    pub fn reload(&mut self, text: &str) {
        self.load_source(text);
        self.fire_caret_change();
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
            opts.focus = Some(self.selection().unwrap_or_else(|| {
                let caret = self.cursor();
                caret..caret
            }));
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
    match key {
        Key::Char(_) if composing => true,
        Key::Backspace | Key::Delete if composing => true,
        Key::Char(ch) if !m.ctrl && !m.alt => {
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
            let ending = match component.source().dominant_line_ending() {
                LineEnding::Crlf => "\r\n",
                LineEnding::Lf => "\n",
            };
            insert_with_kind(component, ending, GroupKind::Typing);
            true
        }
        Key::Backspace => {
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
            move_horizontally(component, m, false);
            true
        }
        Key::Right => {
            move_horizontally(component, m, true);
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
            let text = component.doc.text().to_owned();
            move_head(component, m.shift, line_start(&text, component.cursor()));
            true
        }
        Key::End => {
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
fn insert_with_kind(component: &mut MarkdownComponent, text: &str, kind: GroupKind) {
    let caret = component.cursor();
    let (edit, kind) = match component.selection.clone() {
        Some(sel) => (TextEdit::replace(sel, text.to_owned()), GroupKind::Replace),
        None => (TextEdit::insert(caret, text.to_owned()), kind),
    };
    component.apply_kind(edit, kind);
}

/// The current line's indent style: a tab anywhere in the line's leading
/// whitespace means tabs, otherwise four spaces.
fn indent_style(text: &str, source: &Source, caret: usize) -> String {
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

/// Caret motion shared by the arrow keys: with Shift the anchor holds and
/// the head moves; without it the selection collapses (onto its edge when
/// one exists).
fn move_head(component: &mut MarkdownComponent, shift: bool, head: usize) {
    let text = component.doc.text().to_owned();
    let head = clamp_boundary(&text, head);
    let (anchor, caret) = match component.editing.as_mut() {
        Some(state) => {
            if shift {
                let anchor = *state.anchor.get_or_insert(state.caret);
                state.caret = head;
                (Some(anchor), head)
            } else {
                state.caret = head;
                state.anchor = None;
                (None, head)
            }
        }
        // The key dispatch only runs while editing.
        None => return,
    };
    component.set_selection(anchor.map(|a| a.min(caret)..a.max(caret)));
    component.fire_caret_change();
}

fn move_horizontally(component: &mut MarkdownComponent, m: Modifiers, forward: bool) {
    let text = component.doc.text().to_owned();
    let caret = component.cursor();
    let selection = component.selection.clone();
    let step = |pos: usize| {
        if m.ctrl {
            if forward {
                next_word_start(&text, pos)
            } else {
                prev_word_start(&text, pos)
            }
        } else if forward {
            next_char(&text, pos)
        } else {
            prev_char(&text, pos)
        }
    };
    // Collapsing without Shift walks to the selection edge first.
    let head = match (!m.shift, selection) {
        (true, Some(sel)) => {
            if forward {
                sel.end
            } else {
                sel.start
            }
        }
        _ => step(caret),
    };
    move_head(component, m.shift, head);
}

fn move_vertically(component: &mut MarkdownComponent, m: Modifiers, down: bool) {
    // One visual line: probe the middle of the adjacent row (the row
    // boundary itself hit-tests ambiguously).
    let Some(rect) = component.caret_rect() else {
        return;
    };
    let half_row = rect.height() * 0.5;
    let y = if down {
        rect.y1 + half_row
    } else {
        rect.y0 - half_row
    };
    if let Some(hit) = component.hit_test(rect.x0, y) {
        move_head(component, m.shift, hit.source_offset);
    }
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
    let edit = match component.selection.clone() {
        Some(sel) => TextEdit::replace(sel, text.to_owned()),
        None => TextEdit::insert(component.cursor(), text.to_owned()),
    };
    component.apply_kind(edit, GroupKind::ImeCommit);
}

/// Paste: normalize line endings to the document's dominant style, then
/// insert as its own group (E-8: plain text only for phase 2 plan D).
pub(crate) fn paste(component: &mut MarkdownComponent, text: &str) {
    if component.editing.is_none() {
        return;
    }
    let normalized = match component.source().dominant_line_ending() {
        LineEnding::Crlf => text.replace("\r\n", "\n").replace('\n', "\r\n"),
        LineEnding::Lf => text.replace("\r\n", "\n").replace('\r', "\n"),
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
