//! Layout benchmarks over the deterministic 1 MB corpus (spec §6.2:
//! full-document layout ≤ 300 ms native is the target; the viewport-first
//! path lays the first screen in ≤ 50 ms).

use criterion::{criterion_group, criterion_main, Criterion};
use rmark_layout::{LayoutEngine, LayoutOptions, Mode};
use rmark_parser::{parse_str, ParseOptions};

fn bench_layout(c: &mut Criterion) {
    let text = rmark_corpus::stress(7, 1_000_000);
    let doc = parse_str(&text, &ParseOptions::default());
    let mut engine = LayoutEngine::new_wasm(rmark_theme::Theme::light());
    let mut group = c.benchmark_group("layout_1mb");
    group.throughput(criterion::Throughput::Bytes(text.len() as u64));

    group.bench_function("full_800", |b| {
        b.iter(|| engine.layout(criterion::black_box(&doc), 800.0, Mode::Rendered, &LayoutOptions::default()))
    });

    group.bench_function("viewport_first_800", |b| {
        b.iter(|| {
            let mut layout = engine.layout_viewport(
                criterion::black_box(&doc),
                800.0,
                Mode::Rendered,
                &LayoutOptions::default(),
                0.0..600.0,
            );
            while engine.layout_step(&mut layout, &doc, 800.0, &LayoutOptions::default(), 32) {}
            layout
        })
    });

    group.finish();
}

criterion_group!(benches, bench_layout);
criterion_main!(benches);
