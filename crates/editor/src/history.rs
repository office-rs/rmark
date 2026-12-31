//! Undo history (spec §5.12, appendix E-6): groups of inverse `TextEdit`s
//! with input coalescing. A group's `inverse` lists the edits that undo it,
//! newest record first (the caller applies them left to right, which walks
//! back through each recorded intermediate state); `redo` lists the edits
//! that re-apply it, oldest record first.
//!
//! `record` merges a new inverse into the open group when the kind, the
//! caret adjacency and the 500 ms window all allow it; everything else
//! closes the open group and starts a fresh one.

use crate::text_edit::TextEdit;

/// Kind of the user input action a group accumulates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupKind {
    Typing,
    Deleting,
    Replace,
    Paste,
    ImeCommit,
    /// A structured transform (Plan E: toggle heading, cycle list marker,
    /// …). Transform groups are always whole-group records
    /// (`record_group`) and never merge with anything — one command, one
    /// undo unit.
    Transform,
    /// An explicit format pass (Plan F G-3: `format_block` /
    /// `format_document` — table alignment, list marker unification,
    /// emphasis delimiter normalization). Like `Transform`: always a
    /// whole-group record (`record_group`) and never merges with anything
    /// — one command, one undo unit.
    Format,
    Other,
}

/// One undo unit. `inverse` undoes the group (apply left to right, newest
/// record first); `redo` re-applies it (apply left to right, oldest record
/// first). Both are filled by the caller hand-back (`undo_done` /
/// `redo_done`) because only the caller owns the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub inverse: Vec<TextEdit>,
    pub redo: Vec<TextEdit>,
}

/// The group still accepting records.
#[derive(Debug, Clone)]
struct OpenGroup {
    kind: GroupKind,
    /// Caret offset after the most recent record.
    caret_after: usize,
    /// Clock reading (ms) of the most recent record.
    last_ms: u64,
    /// Newest record first, so undo applies left to right.
    inverses: Vec<TextEdit>,
}

/// Rolling coalescing window (appendix E-6): measured from the group's most
/// recent record, not from the group's first record.
const MERGE_WINDOW_MS: u64 = 500;

#[derive(Debug, Default)]
pub struct History {
    undo: Vec<Group>,
    redo: Vec<Group>,
    open: Option<OpenGroup>,
}

/// Does `inverse` join `open`? Correctness of undo never depends on this —
/// newest-first application restores every intermediate state regardless —
/// it only decides which edits coalesce into one user-visible step.
fn joins(open: &OpenGroup, inverse: &TextEdit, kind: GroupKind, now_ms: u64) -> bool {
    if kind != open.kind || now_ms.saturating_sub(open.last_ms) >= MERGE_WINDOW_MS {
        return false;
    }
    match kind {
        // A keystroke's inverse deletes the typed bytes; its start is where
        // the new text went in, which must be the running caret.
        GroupKind::Typing => inverse.range.start == open.caret_after,
        // The deleted span runs inverse.range.start
        // ..inverse.range.start + inverse.text.len(); it merges when it
        // touches the caret (backspace ends there, forward delete starts
        // there).
        GroupKind::Deleting => {
            let del_start = inverse.range.start;
            let del_end = del_start + inverse.text.len();
            del_end == open.caret_after || del_start == open.caret_after
        }
        // Selection replace, paste, IME commit, transforms, format passes
        // and everything else always open a fresh group (appendix E-6).
        GroupKind::Replace
        | GroupKind::Paste
        | GroupKind::ImeCommit
        | GroupKind::Transform
        | GroupKind::Format
        | GroupKind::Other => false,
    }
}

impl History {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record the inverse of an edit that was already applied to the text.
    /// Returns true when the record merged into the open group. Any record
    /// drops the redo stack (appendix E-6: an edit after undo starts a new
    /// timeline).
    pub fn record(
        &mut self,
        inverse: TextEdit,
        kind: GroupKind,
        caret_after: usize,
        now_ms: u64,
    ) -> bool {
        self.redo.clear();
        let merged = match &self.open {
            Some(open) => joins(open, &inverse, kind, now_ms),
            None => false,
        };
        if merged {
            let open = self.open.as_mut().expect("merged implies open");
            open.inverses.insert(0, inverse);
            open.caret_after = caret_after;
            open.last_ms = now_ms;
        } else {
            self.close_open();
            self.open = Some(OpenGroup {
                kind,
                caret_after,
                last_ms: now_ms,
                inverses: vec![inverse],
            });
        }
        merged
    }

    /// Record a whole edit batch as one closed undo unit (Plan E task 1):
    /// the `inverses` list is the group's undo list as a whole, applied
    /// left to right. Never merges with the open group — even the same
    /// kind — and never leaves an open group behind; any record drops the
    /// redo stack. `kind`, `caret_after` and `now_ms` keep the `record`
    /// signature shape (a transform carries where its caret ended); they
    /// carry no merge semantics here. An empty `inverses` list (a no-op
    /// transform) records nothing: `undo()` never pops an empty group, so
    /// pushing one would wedge every older undo unit below it.
    pub fn record_group(
        &mut self,
        inverses: Vec<TextEdit>,
        kind: GroupKind,
        caret_after: usize,
        now_ms: u64,
    ) {
        if inverses.is_empty() {
            return;
        }
        let _ = (kind, caret_after, now_ms);
        self.redo.clear();
        self.close_open();
        self.undo.push(Group {
            inverse: inverses,
            redo: Vec::new(),
        });
    }

    /// Close the open group into the undo stack and pop the top group.
    /// Returns its inverse edits, newest record first — apply left to right.
    pub fn undo(&mut self) -> Option<Vec<TextEdit>> {
        self.close_open();
        if self.undo.last().is_none_or(|g| g.inverse.is_empty()) {
            return None;
        }
        let mut group = self.undo.pop().expect("just checked");
        let inverse = std::mem::take(&mut group.inverse);
        self.redo.push(group);
        Some(inverse)
    }

    /// Pop the redo stack and return the group's redo edits, oldest record
    /// first — apply left to right. `None` until `undo_done` handed the
    /// redo edits back.
    pub fn redo(&mut self) -> Option<Vec<TextEdit>> {
        if self.redo.last().is_none_or(|g| g.redo.is_empty()) {
            return None;
        }
        let mut group = self.redo.pop().expect("just checked");
        let redo = std::mem::take(&mut group.redo);
        self.undo.push(group);
        Some(redo)
    }

    /// Hand back the inverses produced by applying an `undo()` result, in
    /// application order; they become the undone group's redo list.
    pub fn undo_done(&mut self, mut inverses: Vec<TextEdit>) {
        inverses.reverse();
        if let Some(group) = self.redo.last_mut() {
            group.redo = inverses;
        }
    }

    /// Hand back the inverses produced by applying a `redo()` result, in
    /// application order; they become the redone group's undo list.
    pub fn redo_done(&mut self, mut inverses: Vec<TextEdit>) {
        inverses.reverse();
        if let Some(group) = self.undo.last_mut() {
            group.inverse = inverses;
        }
    }

    pub fn can_undo(&self) -> bool {
        self.open.is_some() || !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.open = None;
    }

    fn close_open(&mut self) {
        if let Some(open) = self.open.take() {
            self.undo.push(Group {
                inverse: open.inverses,
                redo: Vec::new(),
            });
        }
    }
}
