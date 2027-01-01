#![cfg(feature = "test-support")]
//! Scene reconciliation tests (Plan G task 3): `scene_fold` strips clips
//! and applies transforms, and every golden fixture's paginated page
//! scenes reconcile with the one full-document scene, band by band —
//! glyphs, strokes and fills as strict order-sensitive sequences (the
//! finalized fill rule lives in `rmark_renderer::scene_fold`'s docs).

#[path = "support/mod.rs"]
mod support;

use rmark_layout::{
    layout_blocks_full, paginate, DocumentLayout, LayoutOptions, Margins, Mode, PageSize, PageSpec,
    PaginatedLayout, SliceItem,
};
use rmark_parser::{parse_str, ParseOptions};
use rmark_renderer::scene_fold::{filter_y, fold, FoldedCmd};
use rmark_renderer::{build_scene, render_page, Chrome, Viewport};
use std::collections::HashMap;

/// The 12 golden fixture names, in manifest order.
fn fixture_names() -> Vec<String> {
    let path = support::golden::golden_dir().join("fixtures.manifest");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            line.split_whitespace()
                .next()
                .expect("manifest line has a name")
                .to_string()
        })
        .collect()
}

fn fixture_text(name: &str) -> String {
    let path = support::golden::golden_dir()
        .join("fixtures")
        .join(format!("{name}.md"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("fixture {name}: {e}"))
}

fn layout_and_paginate(text: &str) -> (DocumentLayout, PaginatedLayout, rmark_theme::Theme) {
    let mut engine = support::golden::golden_engine();
    let theme = rmark_theme::Theme::light();
    let doc = parse_str(text, &ParseOptions::default());
    let spec = PageSpec {
        size: PageSize::A4,
        margins: Margins::default(),
    };
    let width = spec.content_width() + 2.0 * theme.layout.viewport_padding;
    let layout = layout_blocks_full(
        engine.fonts(),
        &theme,
        &doc,
        width,
        Mode::Rendered,
        &LayoutOptions::default(),
        &HashMap::new(),
    );
    let pages = paginate(&layout, &spec, &theme);
    (layout, pages, theme)
}

/// The page's content band in document coordinates: from the page's top
/// to the end of its last item. Cut pages end exactly at the cut, so
/// consecutive bands do not overlap in content.
fn content_band(pages: &PaginatedLayout, k: usize) -> std::ops::Range<f64> {
    let slice = &pages.pages[k];
    let end = slice
        .items
        .iter()
        .map(|item| match item {
            SliceItem::Block { y, .. }
            | SliceItem::TableRow { y, .. }
            | SliceItem::CodeLine { y, .. }
            | SliceItem::ListItem { y, .. }
            | SliceItem::QuoteChild { y, .. } => y.end,
        })
        .fold(slice.top, f32::max);
    f64::from(slice.top)..f64::from(end)
}

/// Drop the viewport/paper background: the first fill of each side (its
/// bbox differs between the page scene and the full-document scene by
/// design; the background itself is pinned by page_tests).
fn drop_first_fill(cmds: &mut Vec<FoldedCmd>) {
    if let Some(position) = cmds
        .iter()
        .position(|c| matches!(c, FoldedCmd::Fill { .. }))
    {
        cmds.remove(position);
    }
}

/// Comparison tolerance: folding the page scene into document coordinates
/// round-trips y through `f64` (`page-local + dy`), which can move a
/// position by ~1 ulp against the reference's direct computation. A real
/// slice bug is a whole line (~32 px), not a hundredth of a pixel.
const TOLERANCE: f32 = 0.01;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= TOLERANCE
}

fn assert_box_eq(page_k: usize, kind: &str, page: &[FoldedCmd], expected: &[FoldedCmd]) {
    assert_eq!(
        page.len(),
        expected.len(),
        "page {page_k} {kind} count: page {:?} vs reference {:?}",
        page.first(),
        expected.first(),
    );
    for (i, (got, want)) in page.iter().zip(expected.iter()).enumerate() {
        match (got, want) {
            (
                FoldedCmd::Glyph {
                    font_hash,
                    index,
                    id,
                    x,
                    y,
                    size,
                    color,
                },
                FoldedCmd::Glyph {
                    font_hash: h2,
                    index: i2,
                    id: id2,
                    x: x2,
                    y: y2,
                    size: s2,
                    color: c2,
                },
            ) => {
                assert_eq!(font_hash, h2, "page {page_k} glyph {i} font");
                assert_eq!(index, i2, "page {page_k} glyph {i} font index");
                assert_eq!(id, id2, "page {page_k} glyph {i} id");
                assert_eq!(size, s2, "page {page_k} glyph {i} size");
                assert_eq!(color, c2, "page {page_k} glyph {i} color");
                assert!(
                    near(*x, *x2) && near(*y, *y2),
                    "page {page_k} glyph {i} position {x},{y} vs {x2},{y2}"
                );
            }
            (
                FoldedCmd::Fill {
                    shape_kind,
                    bbox,
                    color,
                },
                FoldedCmd::Fill {
                    shape_kind: k2,
                    bbox: b2,
                    color: c2,
                },
            ) => {
                assert_eq!(shape_kind, k2, "page {page_k} fill {i} kind");
                assert_eq!(color, c2, "page {page_k} fill {i} color");
                assert!(
                    near(bbox[0], b2[0])
                        && near(bbox[1], b2[1])
                        && near(bbox[2], b2[2])
                        && near(bbox[3], b2[3]),
                    "page {page_k} fill {i} bbox {bbox:?} vs {b2:?}"
                );
            }
            (
                FoldedCmd::Stroke {
                    shape_kind,
                    bbox,
                    width,
                    color,
                },
                FoldedCmd::Stroke {
                    shape_kind: k2,
                    bbox: b2,
                    width: w2,
                    color: c2,
                },
            ) => {
                assert_eq!(shape_kind, k2, "page {page_k} stroke {i} kind");
                assert_eq!(width, w2, "page {page_k} stroke {i} width");
                assert_eq!(color, c2, "page {page_k} stroke {i} color");
                assert!(
                    near(bbox[0], b2[0])
                        && near(bbox[1], b2[1])
                        && near(bbox[2], b2[2])
                        && near(bbox[3], b2[3]),
                    "page {page_k} stroke {i} bbox {bbox:?} vs {b2:?}"
                );
            }
            _ => panic!("page {page_k} {kind} kind mismatch at {i}: {got:?} vs {want:?}"),
        }
    }
}

/// The reconciliation predicate, per page: the page scene folded into
/// document coordinates equals the reference full-document scene's band —
/// glyphs, strokes and fills each as a strict order-sensitive sequence
/// (see `rmark_renderer::scene_fold`'s docs for the finalized fill rule).
fn reconcile(text: &str) {
    let (layout, pages, theme) = layout_and_paginate(text);
    let empty: HashMap<String, peniko::ImageData> = HashMap::new();
    let viewport = Viewport {
        width: pages.page_width,
        height: layout.total_height,
        scroll_x: layout.content_x - pages.margins.left,
        scroll_y: 0.0,
    };
    let reference = build_scene(&layout, &theme, &viewport, &Chrome::default(), &empty);
    let mut reference_cmds = fold(&reference, 0.0);
    drop_first_fill(&mut reference_cmds);

    for k in 0..pages.pages.len() {
        let scene = render_page(&layout, &pages, k, &theme, &empty, None);
        let mut page_cmds = fold(&scene, f64::from(pages.pages[k].top - pages.margins.top));
        drop_first_fill(&mut page_cmds);
        let band = content_band(&pages, k);
        let expected = filter_y(&reference_cmds, band);
        let glyphs = |cmds: &[FoldedCmd]| {
            cmds.iter()
                .filter(|c| matches!(c, FoldedCmd::Glyph { .. }))
                .cloned()
                .collect::<Vec<_>>()
        };
        let strokes = |cmds: &[FoldedCmd]| {
            cmds.iter()
                .filter(|c| matches!(c, FoldedCmd::Stroke { .. }))
                .cloned()
                .collect::<Vec<_>>()
        };
        let fills = |cmds: &[FoldedCmd]| {
            cmds.iter()
                .filter(|c| matches!(c, FoldedCmd::Fill { .. }))
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_box_eq(k, "glyph", &glyphs(&page_cmds), &glyphs(&expected));
        assert_box_eq(k, "stroke", &strokes(&page_cmds), &strokes(&expected));
        assert_box_eq(k, "fill", &fills(&page_cmds), &fills(&expected));
    }
}

#[test]
fn fold_strips_clips_and_applies_transforms() {
    use imaging::record::Glyph;
    use imaging::Painter;

    let mut scene = imaging::record::Scene::default();
    {
        let mut painter = Painter::new(&mut scene);
        let mut p = painter.as_dyn();
        p.push_fill_clip(kurbo::Rect::new(0.0, 0.0, 100.0, 100.0));
        p.fill(
            kurbo::Rect::new(10.0, 10.0, 30.0, 40.0),
            peniko::Color::from_rgba8(1, 2, 3, 255),
        )
        .transform(kurbo::Affine::translate((100.0, 200.0)))
        .draw();
        let font = peniko::FontData::new(
            peniko::Blob::new(std::sync::Arc::new(b"foldtest".to_vec())),
            0,
        );
        p.glyphs(&font, peniko::Color::from_rgba8(9, 8, 7, 255))
            .font_size(16.0)
            .transform(kurbo::Affine::translate((10.0, 0.0)))
            .draw(
                &peniko::Style::Fill(peniko::Fill::NonZero),
                &[Glyph {
                    id: 7,
                    x: 1.0,
                    y: 2.0,
                }],
            );
        p.pop_clip();
    }

    let folded = fold(&scene, 5.0);
    assert_eq!(
        folded.len(),
        2,
        "clips are stripped; only the two paints remain"
    );
    match &folded[0] {
        FoldedCmd::Fill {
            shape_kind,
            bbox,
            color,
        } => {
            assert_eq!(*shape_kind, rmark_renderer::scene_fold::ShapeKind::Rect);
            assert_eq!(
                *bbox,
                [110.0, 215.0, 130.0, 245.0],
                "the fill's bbox is translated by the draw transform, then dy on y"
            );
            assert_eq!(*color, [1, 2, 3, 255]);
        }
        other => panic!("expected a fill, got {other:?}"),
    }
    match &folded[1] {
        FoldedCmd::Glyph {
            font_hash,
            index,
            id,
            x,
            y,
            size,
            color,
        } => {
            assert_eq!(*id, 7);
            assert_eq!(*index, 0);
            assert_eq!(*size, 16.0);
            assert_eq!(*color, [9, 8, 7, 255]);
            assert_eq!(*x, 11.0, "run transform applied to the glyph position");
            assert_eq!(*y, 7.0, "run transform applied, then dy on y");
            assert_eq!(
                *font_hash,
                {
                    // FNV-1a 64 of the font bytes, inline for the pin.
                    let mut hash: u64 = 0xcbf29ce484222325;
                    for b in &b"foldtest"[..] {
                        hash ^= u64::from(*b);
                        hash = hash.wrapping_mul(0x100000001b3);
                    }
                    hash
                },
                "font_hash is FNV-1a 64 of the FontData bytes"
            );
        }
        other => panic!("expected a glyph, got {other:?}"),
    }

    // filter_y keeps glyphs by origin containment and shapes by y overlap.
    let kept = filter_y(&folded, 0.0..220.0);
    assert_eq!(kept.len(), 2, "both commands touch the band");
    let kept = filter_y(&folded, 300.0..400.0);
    assert!(kept.is_empty(), "nothing below the band survives");
}

#[test]
fn every_golden_fixture_reconciles_with_the_full_scene() {
    for name in fixture_names() {
        reconcile(&fixture_text(&name));
    }
}

#[test]
fn crlf_and_cjk_fixture_reconciles() {
    reconcile(&fixture_text("09-cjk"));
}
