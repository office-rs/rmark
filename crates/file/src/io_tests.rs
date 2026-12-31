//! `io_tests` — the byte-fidelity contract of `io.rs` (spec appendix G-1):
//! the BOM, the line endings and the final newline survive a read/write
//! roundtrip byte-for-byte. Temp dirs come from `std::env::temp_dir` with a
//! unique per-test name; no extra dev-dependencies.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

/// The UTF-8 BOM, as it leads the raw bytes of a BOM'd file.
const BOM_BYTES: &[u8] = &[0xEF, 0xBB, 0xBF];

/// Files created so far — part of every temp dir's unique name.
static NEXT_DIR: AtomicU32 = AtomicU32::new(0);

/// A unique per-test directory under the system temp dir; removed
/// best-effort on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(test: &str) -> Self {
        let n = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("rmark-file-{}-{test}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create the test's temp dir");
        TempDir(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn bom_crlf_file_roundtrips_byte_identical_when_unchanged() {
    let dir = TempDir::new("roundtrip");
    let path = dir.path().join("doc.md");
    let original = {
        let mut bytes = BOM_BYTES.to_vec();
        bytes.extend_from_slice(b"alpha\r\nbeta\r\ngamma"); // no final newline
        bytes
    };
    std::fs::write(&path, &original).unwrap();

    let doc = read(&path).unwrap();
    assert!(doc.bom, "the BOM is remembered");
    assert_eq!(
        doc.eol,
        rmark_doc::LineEnding::Crlf,
        "CRLF strictly dominates in this fixture"
    );

    write(&doc, &doc.text).unwrap();
    let after = std::fs::read(&path).unwrap();
    assert_eq!(after, original, "the roundtrip must be byte-identical");
}

#[test]
fn bom_is_stripped_and_remembered() {
    let dir = TempDir::new("bom");
    let path = dir.path().join("doc.md");
    let mut bytes = BOM_BYTES.to_vec();
    bytes.extend_from_slice(b"# title\n");
    std::fs::write(&path, &bytes).unwrap();

    let doc = read(&path).unwrap();
    assert!(doc.bom);
    assert!(
        !doc.text.starts_with('\u{FEFF}'),
        "the BOM must not leak into text"
    );
    assert!(doc.text.starts_with("# title"));
}

#[test]
fn lf_stays_lf_and_trailing_newline_is_preserved() {
    let dir = TempDir::new("lf");
    // Two cases: LF endings with and without a final newline.
    for (content, label) in [
        ("a\nb\nc\n", "with-final-newline"),
        ("a\nb\nc", "without-final-newline"),
    ] {
        let path = dir.path().join(format!("{label}.md"));
        std::fs::write(&path, content).unwrap();

        let doc = read(&path).unwrap();
        assert_eq!(
            doc.text, content,
            "{label}: text must survive byte-for-byte"
        );
        assert_eq!(doc.eol, rmark_doc::LineEnding::Lf);

        write(&doc, &doc.text).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            content,
            "{label}: write-back must be byte-identical"
        );
    }
}

#[test]
fn invalid_utf8_is_an_error() {
    let dir = TempDir::new("utf8");
    let path = dir.path().join("doc.md");
    std::fs::write(&path, [0xFF, b'a', 0xFE]).unwrap();
    assert!(matches!(read(&path), Err(FileError::NotUtf8)));
}

#[test]
fn edited_text_written_with_original_bom() {
    let dir = TempDir::new("edited");
    let path = dir.path().join("doc.md");
    let mut bytes = BOM_BYTES.to_vec();
    bytes.extend_from_slice(b"one\r\ntwo\r\nthree");
    std::fs::write(&path, &bytes).unwrap();

    let doc = read(&path).unwrap();
    let edited = doc.text.replacen("two", "TWO!", 1);
    write(&doc, &edited).unwrap();

    let mut expected = BOM_BYTES.to_vec();
    expected.extend_from_slice(b"one\r\nTWO!\r\nthree");
    let after = std::fs::read(&path).unwrap();
    assert_eq!(
        after, expected,
        "the edited middle line written back, every other byte unchanged"
    );
}
