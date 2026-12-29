//! Anchor slugs (GitHub style) — shared by the heading-id assignment in the
//! parser and the anchor index on `Document`.

use std::collections::HashSet;

/// GitHub-style slug: lowercase; Unicode alphanumeric, `-` and `_` kept;
/// whitespace → `-`; everything else dropped. A slug already in `taken`
/// gets `-1`, `-2`, … appended; the winner is inserted into `taken`.
pub fn slugify(heading_text: &str, taken: &mut HashSet<String>) -> String {
    let mut slug = String::new();
    for ch in heading_text.chars() {
        if ch.is_whitespace() {
            slug.push('-');
        } else if ch.is_alphanumeric() || ch == '-' || ch == '_' {
            slug.extend(ch.to_lowercase());
        }
    }
    let mut candidate = slug.clone();
    let mut n = 0u64;
    while taken.contains(&candidate) {
        n += 1;
        candidate = format!("{slug}-{n}");
    }
    taken.insert(candidate.clone());
    candidate
}
