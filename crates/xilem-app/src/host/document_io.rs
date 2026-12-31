//! Host-side file services (Plan F task 8): the file session lives in
//! `file_session`; this module keeps the image base derivation. Text IO
//! went through `rmark_file::read` (byte-faithful, BOM remembered) —
//! `load_markdown` is gone.

use std::path::{Path, PathBuf};

/// The directory relative image urls resolve against: the opened file's
/// parent (appendix D-6).
pub fn image_base_for(path: &Path) -> PathBuf {
    path.parent().map(Path::to_path_buf).unwrap_or_default()
}

#[cfg(test)]
#[path = "document_io_tests.rs"]
mod document_io_tests;
