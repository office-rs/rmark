//! Three-way merge benchmark over a 1 MB document (Plan F task 9, spec
//! appendix G-2): the saved snapshot and the current text differ by 50
//! deterministic local edits, saved → incoming by 50 deterministic external
//! edits, and the bench times `three_way` end-to-end — both line diffs,
//! the margin check, the byte-shift mapping and the produced edits.
//! Target: ≤ 50 ms (docs/design/perf-baseline.md).

use criterion::{black_box, criterion_group, criterion_main, Criterion};

const TARGET_BYTES: usize = 1_000_000;
const EDITS: usize = 50;
/// Local and external edit slots are 20 lines apart inside each 40-line
/// stride, so no pair can collide even with the one-line conflict margin.
const STRIDE: usize = 40;

/// A tiny deterministic LCG (fixed seed): the edit positions must be
/// reproducible across runs without pulling a random-number crate into the
/// std-only editing kernel's dev graph.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        // Numerical Recipes' constants.
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() >> 33) as usize % bound
    }
}

/// One prepared edit against a line index of the base document.
enum Edit {
    /// Swap the line's content (a consuming change: it claims the line).
    Replace(String),
    /// A new line after it (a pure insertion: it claims nothing, it only
    /// displaces — the Task 3 semantics the mapping must account for).
    InsertAfter(String),
}

/// The base document: ~1 MB of equal-length lines (fixed 5-digit numbers,
/// fixed words), so an edit's byte range is a pure function of its line.
fn base_document() -> String {
    let mut text = String::with_capacity(TARGET_BYTES + 128);
    let mut i = 0;
    while text.len() < TARGET_BYTES {
        text.push_str(&format!(
            "line {i:05}: the quick brown fox jumps over the lazy dog again\n"
        ));
        i += 1;
    }
    text
}

fn replacement(line: usize, side: &str) -> String {
    format!("line {line:05}: *** {side} edit rewrites this line entirely ***\n")
}

fn inserted(line: usize, side: &str) -> String {
    format!("line {line:05}: inserted by a {side} edit\n")
}

/// Apply `(line, edit)` pairs to the base lines, producing the derived
/// text. Setup only — never inside the timed loop.
fn apply_edits(base_lines: &[&str], edits: &[(usize, Edit)]) -> String {
    let mut lines: Vec<&str> = base_lines.to_vec();
    // Descending so earlier indices stay valid (edits are disjoint anyway).
    let mut ordered: Vec<&(usize, Edit)> = edits.iter().collect();
    ordered.sort_by_key(|(line, _)| std::cmp::Reverse(*line));
    for (line, edit) in ordered {
        match edit {
            Edit::Replace(text) => lines[*line] = text,
            Edit::InsertAfter(text) => lines.insert(*line + 1, text),
        }
    }
    lines.concat()
}

fn bench_merge_three_way(c: &mut Criterion) {
    let saved = base_document();
    let base_lines: Vec<&str> = saved.split_inclusive('\n').collect();
    let mut rng = Lcg(0x5EED_1234_ABCD_0001);
    let mut local: Vec<(usize, Edit)> = Vec::with_capacity(EDITS);
    let mut external: Vec<(usize, Edit)> = Vec::with_capacity(EDITS);
    for k in 0..EDITS {
        // Even k rewrites a line; odd k inserts after it — both sides get
        // the same mix, so the mapping sees consuming changes AND pure
        // insertions (which claim no saved line and only displace).
        // Replacements land in [slot, slot+14] / [slot+25, slot+39]: with
        // the one-line margin a conflict needs a gap < 2 lines, and the
        // tightest replace-vs-replace pair here is 10 lines apart.
        let replace = k % 2 == 0;
        let slot = k * STRIDE;
        let local_line = slot + rng.below(15);
        let external_line = slot + 25 + rng.below(15);
        local.push((
            local_line,
            if replace {
                Edit::Replace(replacement(local_line, "local"))
            } else {
                Edit::InsertAfter(inserted(local_line, "local"))
            },
        ));
        external.push((
            external_line,
            if replace {
                Edit::Replace(replacement(external_line, "external"))
            } else {
                Edit::InsertAfter(inserted(external_line, "external"))
            },
        ));
    }
    let current = apply_edits(&base_lines, &local);
    let incoming = apply_edits(&base_lines, &external);
    // The scenario must be a merge, not a refusal: pin that once outside
    // the timed loop so the bench can never silently degrade to measuring
    // the conflict path.
    assert!(
        rmark_editor::three_way(&saved, &current, &incoming, 1).is_ok(),
        "the bench scenario must merge cleanly (edits are stride-disjoint)"
    );

    let mut group = c.benchmark_group("merge_three_way_1mb");
    group.throughput(criterion::Throughput::Bytes(saved.len() as u64));
    group.bench_function("three_way", |b| {
        b.iter(|| {
            rmark_editor::three_way(
                black_box(&saved),
                black_box(&current),
                black_box(&incoming),
                1,
            )
        })
    });
    group.finish();
}

criterion_group!(benches, bench_merge_three_way);
criterion_main!(benches);
