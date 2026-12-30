//! Keystroke-to-scene bench (spec §6.2: ≤ 16 ms for 1 MB in source mode,
//! appendix E-11 pipeline): apply one char at the middle of a large source
//! document — edit → reparse → relayout → scene rebuild — and report the
//! median. Baseline lives in docs/design/perf-baseline.md.

use criterion::{criterion_group, criterion_main, Criterion};
use rmark_component::{MarkdownComponent, MarkdownConfig, RenderTarget, TextEdit};

struct Sink;

impl RenderTarget for Sink {
    fn draw_scene(&mut self, _scene: &imaging::record::Scene) -> bool {
        true
    }
}

fn editable_1mb() -> MarkdownComponent {
    let mut c = MarkdownComponent::new_native(MarkdownConfig::default());
    // System fonts are fine for a relative bench; golden fonts would pin it.
    assert!(c.set_editable(true));
    let mut body = String::with_capacity(1 << 20);
    let line = "The quick brown fox jumps over the lazy dog.\n";
    while body.len() < 1 << 20 {
        body.push_str(line);
    }
    c.load_source(&body);
    let mut sink = Sink;
    c.render(&mut sink);
    let mut mid = body.len() / 2;
    // sit on a char boundary (the body is ASCII, but stay defensive)
    while !c.source().text().is_char_boundary(mid) {
        mid -= 1;
    }
    c.set_cursor(mid);
    c
}

fn bench_keystroke(c: &mut Criterion) {
    let mut group = c.benchmark_group("keystroke");
    group.throughput(criterion::Throughput::Bytes(1));
    let mut component = editable_1mb();
    // Insert at the stored midpoint; each iteration undoes its keystroke so
    // the next one measures the same state (undo lands the caret back on
    // the restored region's start, i.e. the midpoint again).
    let mid = component.cursor();
    group.bench_function("insert_char_1mb_source", |b| {
        b.iter(|| {
            component.apply(TextEdit::insert(mid, "x"));
            let mut sink = Sink;
            component.render(&mut sink);
            component.undo();
        })
    });
    group.finish();
}

criterion_group!(benches, bench_keystroke);
criterion_main!(benches);
