//! Unit tests of `anchor.rs`.

use super::*;
use std::collections::HashSet;

#[test]
fn slug_is_github_style() {
    let mut t = HashSet::new();
    assert_eq!(slugify("Hello, World!", &mut t), "hello-world");
    assert_eq!(slugify("中文 标题", &mut t), "中文-标题");
    assert_eq!(slugify("--foo__bar", &mut t), "--foo__bar");
}

#[test]
fn duplicates_get_numeric_suffix() {
    let mut t = HashSet::new();
    assert_eq!(slugify("Intro", &mut t), "intro");
    assert_eq!(slugify("intro", &mut t), "intro-1");
}
