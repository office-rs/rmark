//! `rmark-editor` — the editing kernel (spec §5.12, appendix E-1): the
//! `TextEdit` unit, coalescing undo `History`, and cursor motion pure
//! functions. Layer 5, `std`-only; it holds no text — the text lives in
//! `rmark_doc::Source` and the editor is "the set of operations on it".

mod history;
mod motion;
mod text_edit;

pub mod transforms;

pub use history::{Group, GroupKind, History};
pub use motion::{
    line_end, line_start, next_char, next_word_start, prev_char, prev_word_start, word_range_at,
};
pub use text_edit::{apply_edit, apply_edits, EditError, TextEdit};
pub use transforms::{
    delimiter_for, toggle_code_span, toggle_inline, wrap_link, InlineKind, TransformResult,
};

#[cfg(test)]
#[path = "text_edit_tests.rs"]
mod text_edit_tests;

#[cfg(test)]
#[path = "history_tests.rs"]
mod history_tests;

#[cfg(test)]
#[path = "motion_tests.rs"]
mod motion_tests;
