//! Unit tests for markdown file loading (BOM policy, error text, image
//! base derivation).

use super::{image_base_for, load_markdown};
use std::path::Path;

#[test]
fn bom_is_stripped_on_load() {
    let dir = std::env::temp_dir().join(format!("rmark-doc-io-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("bom.md");
    std::fs::write(&path, "\u{feff}# T\n\ntext").unwrap();

    let text = load_markdown(&path).unwrap();
    assert_eq!(text, "# T\n\ntext");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn missing_file_reports_err() {
    let err = load_markdown(Path::new("Z:/definitely/not/here.md"))
        .err()
        .expect("missing file errors");
    assert!(!err.is_empty());
}

#[test]
fn image_base_is_the_parent_directory() {
    assert_eq!(image_base_for(Path::new("a/b/c.md")), Path::new("a/b"));
    assert_eq!(image_base_for(Path::new("c.md")), Path::new(""));
}
