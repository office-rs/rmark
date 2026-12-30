//! `TextEdit` — the single edit unit (spec §5.12): a source byte range plus
//! its replacement text. `apply_edit` mutates the buffer and returns the
//! inverse edit for undo.

use std::ops::Range;

/// A replacement of `range` with `text` in the source buffer. All offsets
/// are byte offsets and must land on char boundaries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub range: Range<usize>,
    pub text: String,
}

impl TextEdit {
    pub fn insert(at: usize, text: impl Into<String>) -> Self {
        Self {
            range: at..at,
            text: text.into(),
        }
    }

    pub fn delete(range: Range<usize>) -> Self {
        Self {
            range,
            text: String::new(),
        }
    }

    pub fn replace(range: Range<usize>, text: impl Into<String>) -> Self {
        Self {
            range,
            text: text.into(),
        }
    }

    /// The range the new text occupies after the edit is applied.
    pub fn new_range(&self) -> Range<usize> {
        self.range.start..self.range.start + self.text.len()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditError {
    /// A range endpoint fell inside a multi-byte char.
    NotCharBoundary,
    /// A range endpoint was past the end of the buffer.
    OutOfRange,
    /// Two edits of a multi-edit application overlap.
    Overlapping,
}

/// Apply `edit` to `text`, returning the inverse edit (for undo). On error
/// the buffer is left untouched.
pub fn apply_edit(text: &mut String, edit: &TextEdit) -> Result<TextEdit, EditError> {
    let range = edit.range.clone();
    if range.start > text.len() || range.end > text.len() || range.start > range.end {
        return Err(EditError::OutOfRange);
    }
    if !text.is_char_boundary(range.start) || !text.is_char_boundary(range.end) {
        return Err(EditError::NotCharBoundary);
    }
    let removed = text[range.clone()].to_owned();
    text.replace_range(range, &edit.text);
    Ok(TextEdit::replace(edit.new_range(), removed))
}

/// Apply several edits to `text` as one all-or-nothing step (Plan E task 1).
///
/// The edits may arrive in any order and must be pairwise non-overlapping.
/// Everything is validated first — any invalid or overlapping range leaves
/// `text` untouched and returns the first error found. On success the edits
/// are sorted by descending `range.start` and applied back-to-front, so
/// every edit's range stays valid against the original coordinates. A tie
/// on `range.start` applies the wider range first (an empty insert sharing
/// another edit's start stays valid); between equal ranges the given order
/// holds.
///
/// The returned edits undo the whole application when applied left to
/// right: they are the reverse of the application order, i.e. ascending by
/// original `range.start`, each computed against the text state its edit
/// produced — the same convention `History` groups use.
pub fn apply_edits(text: &mut String, edits: &[TextEdit]) -> Result<Vec<TextEdit>, EditError> {
    // Application order: descending by start, wider range first on a tie
    // (stable, so fully equal ranges keep the given order). Earlier-applied
    // edits only touch positions at or after a later-applied edit's start,
    // so the back-to-front pass never shifts a pending range.
    let mut order: Vec<&TextEdit> = edits.iter().collect();
    order.sort_by(|a, b| {
        b.range
            .start
            .cmp(&a.range.start)
            .then(b.range.end.cmp(&a.range.end))
    });

    // Pre-validate everything so a failure anywhere applies nothing.
    let mut previous: Option<&TextEdit> = None;
    for edit in &order {
        let range = &edit.range;
        if range.start > range.end || range.end > text.len() {
            return Err(EditError::OutOfRange);
        }
        if !text.is_char_boundary(range.start) || !text.is_char_boundary(range.end) {
            return Err(EditError::NotCharBoundary);
        }
        if let Some(previous) = previous {
            // Overlap test on the (start-descending) neighbors: an empty
            // range touching another edit's start or end is not an overlap.
            if range.start < previous.range.end && previous.range.start < range.end {
                return Err(EditError::Overlapping);
            }
        }
        previous = Some(edit);
    }

    let mut inverses = Vec::with_capacity(order.len());
    for edit in order {
        inverses.push(apply_edit(text, edit)?);
    }
    // Undo runs against the return order.
    inverses.reverse();
    Ok(inverses)
}
