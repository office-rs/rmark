//! Deterministic markdown corpus generators for tests and benchmarks
//! (dev-only). Same seed → same bytes, on every machine.

/// xorshift64 — the whole randomness budget; seeded, never reseeded.
struct XorShift(u64);

impl XorShift {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

/// A pseudo-random markdown soup (paragraphs, headings, lists, code,
/// tables, links) grown to at least `target_bytes`. Same seed, same output.
pub fn stress(seed: u64, target_bytes: usize) -> String {
    let mut rng = XorShift(seed ^ 0xd1b5_4a32_d192_ed03);
    let mut out = String::new();
    let mut n = 0usize;
    while out.len() < target_bytes {
        let pick = rng.next() % 6;
        if n > 0 {
            out.push_str("\n\n");
        }
        match pick {
            0 => {
                out.push_str(&format!(
                    "Paragraph {n}: the quick brown fox jumps over the lazy dog. Pack my box with five dozen liquor jugs, then adjust the view so every glyph lands inside its cell."
                ));
            }
            1 => {
                let level = 1 + (rng.next() % 6) as u8;
                out.push_str(&format!(
                    "{} Heading {n}: section titles stay short",
                    "#".repeat(level as usize)
                ));
            }
            2 => {
                let items = 1 + (rng.next() % 5);
                let ordered = rng.next().is_multiple_of(2);
                for i in 0..items {
                    let marker = if ordered { format!("{}. ", i + 1) } else { "- ".to_string() };
                    out.push_str(&format!("{marker}list item {i} of section {n}\n"));
                }
                out.pop();
            }
            3 => {
                let lines = 1 + (rng.next() % 4);
                out.push_str("```rust\n");
                for i in 0..lines {
                    out.push_str(&format!("fn block_{n}_{i}() {{ let x = {i}; }}\n"));
                }
                out.push_str("```");
            }
            4 => {
                let cols = 1 + (rng.next() % 3);
                out.push_str("| h0 | h1 | h2 |\n|:--|:-:|--:|\n");
                for _ in 0..1 + (rng.next() % 3) {
                    out.push_str("| a | bb | ccc |\n");
                }
                out.pop();
                let _ = cols;
            }
            _ => {
                out.push_str(&format!(
                    "A [link to somewhere](https://example.com/{n}) and an ![image](img/{n}.png) inline."
                ));
            }
        }
        n += 1;
    }
    out
}

/// A long, regular document: one `## Section` heading per 25 paragraphs,
/// each paragraph three repeats of the same sentence — big but boring, so
/// layout benchmarks measure the pipeline, not text variety.
pub fn large_markdown(paragraphs: usize) -> String {
    let mut out = String::new();
    let mut section = 0usize;
    for i in 0..paragraphs {
        if i % 25 == 0 {
            if i > 0 {
                out.push('\n');
            }
            out.push_str(&format!("## Section {section}\n\n"));
            section += 1;
        }
        out.push_str(&format!(
            "Paragraph {i}: The quick brown fox jumps over the lazy dog. The quick brown fox jumps over the lazy dog. The quick brown fox jumps over the lazy dog.\n\n"
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stress_is_deterministic_and_reaches_target() {
        let a = stress(7, 100_000);
        let b = stress(7, 100_000);
        assert!(a.len() >= 100_000);
        assert_eq!(a, b, "same seed must give the same bytes");
        assert_ne!(stress(8, 100_000), a, "a different seed differs");
    }

    #[test]
    fn large_markdown_has_sections_and_paragraphs() {
        let doc = large_markdown(60);
        assert!(doc.contains("## Section 2"));
        assert!(doc.matches("Paragraph 59:").count() == 1);
    }
}
