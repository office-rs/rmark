//! Parse benchmarks over the deterministic 1 MB corpus (spec §6.2:
//! parse ≤ 20 ms native for 1 MB is the target).

use criterion::{criterion_group, criterion_main, Criterion};

fn bench_parse(c: &mut Criterion) {
    let text = rmark_corpus::stress(7, 1_000_000);
    let opts = rmark_parser::ParseOptions::default();
    let mut group = c.benchmark_group("parse_stress_1mb");
    group.throughput(criterion::Throughput::Bytes(text.len() as u64));
    group.bench_function("parse_str", |b| {
        b.iter(|| rmark_parser::parse_str(criterion::black_box(&text), &opts))
    });
    group.finish();
}

criterion_group!(benches, bench_parse);
criterion_main!(benches);
