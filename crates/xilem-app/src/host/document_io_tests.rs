//! Unit tests for the host-side file services (image base derivation).

use super::image_base_for;
use std::path::Path;

#[test]
fn image_base_is_the_parent_directory() {
    assert_eq!(image_base_for(Path::new("a/b/c.md")), Path::new("a/b"));
    assert_eq!(image_base_for(Path::new("c.md")), Path::new(""));
}
