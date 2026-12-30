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
