//! `rmark-editor` — the editing kernel (spec §5.12, appendix E-1): the
//! `TextEdit` unit, coalescing undo `History`, and cursor motion pure
//! functions. Layer 5, `std`-only; it holds no text — the text lives in
//! `rmark_doc::Source` and the editor is "the set of operations on it".

mod history;
mod motion;
mod text_edit;

pub mod format;
pub mod merge;
pub mod transforms;

pub use format::{
    format_block, format_document, format_emphasis, format_list, format_table, FormatOptions,
};
pub use history::{Group, GroupKind, History};
pub use merge::{three_way, Conflict};
pub use motion::{
    line_end, line_start, nearest_visible, next_char, next_visible, next_word_start, prev_char,
    prev_visible, prev_word_start, word_range_at,
};
pub use text_edit::{apply_edit, apply_edits, EditError, TextEdit};
pub use transforms::{
    delimiter_for, indent_item, insert_horizontal_rule, insert_image, insert_table, join_blocks,
    make_code_block, set_heading, split_block, table_delete_column, table_delete_row,
    table_insert_column, table_insert_row, toggle_blockquote, toggle_code_span, toggle_inline,
    toggle_list, wrap_link, InlineKind, ListKind, TransformResult,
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

#[cfg(test)]
#[path = "merge_tests.rs"]
mod merge_tests;
