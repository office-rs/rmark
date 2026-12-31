//! Byte-faithful file IO (spec appendix G-1). The contract at both entry
//! points: **IO never normalizes**. `read` strips the BOM and remembers it
//! in `FileDoc.bom`; every other byte — line endings, whitespace, tabs, the
//! presence or absence of a final newline — is kept exactly as the user
//! wrote it. `write` restores the BOM per `doc.bom` and writes the text
//! byte-for-byte; it never converts line endings or appends a final newline
//! (the editor's insertion rules own that policy). The fs-touching surface
//! is native-only: on wasm this module contributes its types, and the
//! browser SDK's `./file` entry owns real IO.

use std::path::PathBuf;
// `Path` only parameterizes the native fs functions.
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

use rmark_doc::LineEnding;

/// A loaded file: its path, whether a UTF-8 BOM led the bytes, the dominant
/// line ending (informational — `write` never consults it), and the text
/// with the BOM stripped. `text` is the truth; nothing here is normalized.
#[derive(Debug)]
pub struct FileDoc {
    pub path: PathBuf,
    pub bom: bool,
    pub eol: LineEnding,
    pub text: String,
}

/// Why file IO failed: the OS layer, or bytes that are not UTF-8.
#[derive(Debug)]
pub enum FileError {
    Io(String),
    NotUtf8,
}

// The fs-touching surface is native-only; the wasm shell keeps the types.

#[cfg(not(target_arch = "wasm32"))]
const BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// Load `path` into a `FileDoc`. The BOM is stripped and remembered; the
/// text keeps every remaining byte as-is; `eol` is the dominant line ending
/// by the data layer's judgment (`Source::dominant_line_ending`'s rule).
#[cfg(not(target_arch = "wasm32"))]
pub fn read(path: &Path) -> Result<FileDoc, FileError> {
    let bytes = std::fs::read(path).map_err(|e| FileError::Io(e.to_string()))?;
    let (bom, rest) = match bytes.strip_prefix(&BOM) {
        Some(rest) => (true, rest),
        None => (false, &bytes[..]),
    };
    let text = String::from_utf8(rest.to_vec()).map_err(|_| FileError::NotUtf8)?;
    let eol = detect_eol(&text);
    Ok(FileDoc {
        path: path.to_path_buf(),
        bom,
        eol,
        text,
    })
}

/// Write `text` back to `doc.path`, restoring the BOM when the file had
/// one. `text` goes out byte-for-byte — line endings and the final newline
/// are whatever the caller holds; nothing is added, dropped or converted.
#[cfg(not(target_arch = "wasm32"))]
pub fn write(doc: &FileDoc, text: &str) -> Result<(), FileError> {
    write_to(&doc.path, text, doc.bom)
}

/// Write `text` to `path`, prefixed with the BOM when `bom` is set.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_to(path: &Path, text: &str, bom: bool) -> Result<(), FileError> {
    let mut bytes = Vec::with_capacity(text.len() + BOM.len());
    if bom {
        bytes.extend_from_slice(&BOM);
    }
    bytes.extend_from_slice(text.as_bytes());
    std::fs::write(path, bytes).map_err(|e| FileError::Io(e.to_string()))
}

/// The document's dominant line ending by the data layer's rule: CRLF only
/// when CRLF terminators strictly outnumber lone LFs, otherwise LF.
#[cfg(not(target_arch = "wasm32"))]
fn detect_eol(text: &str) -> LineEnding {
    match rmark_doc::dominant_eol(text) {
        "\r\n" => LineEnding::Crlf,
        _ => LineEnding::Lf,
    }
}
