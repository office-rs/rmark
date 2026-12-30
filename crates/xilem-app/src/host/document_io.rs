//! File loading for the reference host: read markdown text, strip the
//! UTF-8 BOM (spec Global Constraints — the BOM is host policy, it never
//! enters `Source`), and derive the image base directory.

use std::path::{Path, PathBuf};

/// Read a markdown file as UTF-8 text with a leading BOM stripped.
pub fn load_markdown(path: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    Ok(match text.strip_prefix('\u{feff}') {
        Some(stripped) => stripped.to_string(),
        None => text,
    })
}

/// The directory relative image urls resolve against: the opened file's
/// parent (appendix D-6).
pub fn image_base_for(path: &Path) -> PathBuf {
    path.parent().map(Path::to_path_buf).unwrap_or_default()
}

#[cfg(test)]
#[path = "document_io_tests.rs"]
mod document_io_tests;
