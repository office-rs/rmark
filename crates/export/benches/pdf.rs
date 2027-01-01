//! PDF export benchmarks over the deterministic 1 MB corpus (Plan G,
//! spec §6: to_pdf ≤ 1 s native for 1 MB and paginate itself ≤ 50 ms —
//! the recorded numbers live in docs/design/perf-baseline.md). The golden
//! font subsets are read from the repo like the golden tests do; benches
//! never touch system fonts.

use std::collections::HashMap;

use criterion::{black_box, criterion_group, criterion_main, Criterion, Throughput};
use rmark_export::{ExportEngine, ImagePolicy, PdfOptions};
use rmark_layout::{
    layout_blocks_full, paginate, LayoutEngine, LayoutOptions, Margins, Mode, PageSize, PageSpec,
};
use rmark_theme::Theme;

/// The committed golden font subsets (the same files the golden tests
/// read, fixed registration order: latin first, then the CJK subset).
fn golden_font(name: &str) -> Vec<u8> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../layout/tests/golden/fonts")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("golden font {}: {e}", path.display()))
}

/// A4 with the default margins — the hosts' export defaults.
fn a4_opts() -> PdfOptions {
    PdfOptions {
        spec: PageSpec {
            size: PageSize::A4,
            margins: Margins::default(),
        },
        theme: Theme::light(),
        parse: rmark_parser::ParseOptions::default(),
        page_numbers: false,
        title: None,
        images: ImagePolicy::Embedded,
    }
}

fn bench_pdf(c: &mut Criterion) {
    let text = rmark_corpus::stress(7, 1_000_000);
    let opts = a4_opts();
    let fonts = [
        golden_font("NotoSans-golden.ttf"),
        golden_font("NotoSansCJKsc-golden.otf"),
    ];

    let mut group = c.benchmark_group("pdf_stress_1mb");
    group.throughput(Throughput::Bytes(text.len() as u64));

    // The full to_pdf path from nothing: a fresh engine (never system
    // fonts), both golden subsets registered, then parse → layout →
    // paginate → render_page per page → krilla encode.
    group.bench_function("to_pdf_1mb", |b| {
        b.iter(|| {
            let mut engine = ExportEngine::new();
            for font in &fonts {
                assert!(engine.register_font(font.clone()));
            }
            black_box(rmark_export::to_pdf(black_box(&text), &opts, &mut engine))
        })
    });

    // paginate alone: the document lays once outside the timed loop at
    // the P12 width (content width + the theme's two viewport paddings),
    // then only the pure y-slicing runs inside.
    group.bench_function("paginate_1mb", |b| {
        let spec = opts.spec;
        let width = spec.content_width() + 2.0 * opts.theme.layout.viewport_padding;
        let doc = rmark_parser::parse_str(&text, &opts.parse);
        let mut engine = LayoutEngine::new_wasm(opts.theme.clone());
        for font in &fonts {
            assert!(engine.fonts().register_font_data(font.clone()));
        }
        let layout = layout_blocks_full(
            engine.fonts(),
            &opts.theme,
            &doc,
            width,
            Mode::Rendered,
            &LayoutOptions::default(),
            &HashMap::new(),
        );
        b.iter(|| black_box(paginate(black_box(&layout), &spec, &opts.theme)))
    });

    group.finish();
}

criterion_group!(benches, bench_pdf);
criterion_main!(benches);
