//! Structured-transform bench (Plan E task 11): `execute(Transform::Bold)`
//! on one word in the middle of a 1 MB document — transform dispatch →
//! `apply_edits` → full reparse → full relayout → scene rebuild — reported
//! as the criterion median against spec §6.2's 16 ms keystroke-to-scene
//! budget. Baseline lives in docs/design/perf-baseline.md.
//!
//! Source mode on purpose: the keystroke baseline (same document, same
//! loop shape) was measured there, and the spec's 16 ms budget is defined
//! for source-mode editing. (Rendered mode with this body would measure a
//! different thing: the corpus is ONE giant paragraph — no blank lines —
//! and its laid geometry truncates deep into the document, so caret-rect
//! resolution degrades; see the perf-baseline debt notes.)

use criterion::{criterion_group, criterion_main, Criterion};
use rmark_component::{MarkdownComponent, MarkdownConfig, Mode, RenderTarget, Transform};

struct Sink;

impl RenderTarget for Sink {
    fn draw_scene(&mut self, _scene: &imaging::record::Scene) -> bool {
        true
    }
}

/// The same 1 MB body the keystroke bench uses, so the two numbers stay
/// comparable; returns the component with a render warm and the byte range
/// of a "brown" strictly past the midpoint (mid-document toolbar click).
fn editable_1mb_source() -> (MarkdownComponent, usize, usize) {
    let config = MarkdownConfig {
        mode: Mode::Source,
        ..MarkdownConfig::default()
    };
    let mut c = MarkdownComponent::new_native(config);
    // System fonts are fine for a relative bench; golden fonts would pin it.
    assert!(c.set_editable(true));
    let mut body = String::with_capacity(1 << 20);
    let line = "The quick brown fox jumps over the lazy dog.\n";
    while body.len() < 1 << 20 {
        body.push_str(line);
    }
    let mid = body.len() / 2;
    let word_start = mid + body[mid..].find("brown").expect("word exists past mid");
    let word_end = word_start + "brown".len();
    c.load_source(&body);
    let mut sink = Sink;
    c.render(&mut sink);
    (c, word_start, word_end)
}

fn bench_transform(c: &mut Criterion) {
    let mut group = c.benchmark_group("transform");
    let (mut component, start, end) = editable_1mb_source();
    group.bench_function("bold_1mb", |b| {
        b.iter(|| {
            // Undo clears the selection, so each iteration re-selects the
            // word first (bookkeeping only, no layout). The measured cost
            // is execute → scene plus the undo restore — the same loop
            // shape (and thus the same overheads) as the keystroke bench.
            component.select(start, end);
            assert!(component.execute(Transform::Bold));
            let mut sink = Sink;
            component.render(&mut sink);
            component.undo();
        })
    });
    group.finish();
}

criterion_group!(benches, bench_transform);
criterion_main!(benches);
