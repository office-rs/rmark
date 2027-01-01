//! Unit tests for per-page scene composition (Plan G task 3): the page
//! background plus a single content clip, slice-faithful glyph splitting
//! at page cuts, and the footer's bottom-right muted placement.

use crate::tests::support::golden;
use rmark_layout::{
    layout_blocks_full, DocumentLayout, LayoutOptions, Margins, Mode, PageSize, PageSpec,
    PaginatedLayout, SliceItem,
};
use rmark_parser::{parse_str, ParseOptions};
use rmark_renderer::{build_scene, render_page, theme_color, Chrome, Viewport};
use std::collections::HashMap;

fn a4() -> PageSpec {
    PageSpec {
        size: PageSize::A4,
        margins: Margins::default(),
    }
}

/// The P12 layout recipe: laid at `spec.content_width() + 2 × the theme's
/// viewport padding`, so `layout.content_width` equals the page's content
/// width exactly (650 on A4).
fn layout_doc(text: &str) -> DocumentLayout {
    let mut engine = golden::golden_engine();
    let theme = rmark_theme::Theme::light();
    let doc = parse_str(text, &ParseOptions::default());
    let width = a4().content_width() + 2.0 * theme.layout.viewport_padding;
    let layout = layout_blocks_full(
        engine.fonts(),
        &theme,
        &doc,
        width,
        Mode::Rendered,
        &LayoutOptions::default(),
        &HashMap::new(),
    );
    assert!(
        (layout.content_width - a4().content_width()).abs() < 1e-4,
        "the layout must be at the page's content width"
    );
    layout
}

fn paginate_doc(layout: &DocumentLayout) -> PaginatedLayout {
    rmark_layout::paginate(layout, &a4(), &rmark_theme::Theme::light())
}

/// Every recorded draw, in command order.
fn draws(scene: &imaging::record::Scene) -> Vec<&imaging::record::Draw> {
    scene
        .commands()
        .iter()
        .filter_map(|command| match command {
            imaging::record::Command::Draw(id) => Some(scene.draw_op(*id)),
            _ => None,
        })
        .collect()
}

fn clip_pair(scene: &imaging::record::Scene) -> (usize, usize) {
    let push = scene
        .commands()
        .iter()
        .filter(|c| matches!(c, imaging::record::Command::PushClip(_)))
        .count();
    let pop = scene
        .commands()
        .iter()
        .filter(|c| matches!(c, imaging::record::Command::PopClip))
        .count();
    (push, pop)
}

/// `(glyph id, x, y)` per glyph, page-local coordinates.
fn glyph_tuples(scene: &imaging::record::Scene) -> Vec<(u32, f32, f32)> {
    let mut out = Vec::new();
    for draw in draws(scene) {
        if let imaging::record::Draw::GlyphRun(run) = draw {
            for glyph in &run.glyphs {
                out.push((glyph.id, glyph.x, glyph.y));
            }
        }
    }
    out
}

/// The scene's glyphs belonging to `block` (its y range translated into
/// the page's local coordinates).
fn block_glyphs(
    scene: &imaging::record::Scene,
    layout: &DocumentLayout,
    pages: &PaginatedLayout,
    page: usize,
    block: usize,
) -> Vec<(u32, f32, f32)> {
    let rect = &layout.blocks[block].rect;
    let scroll_y = pages.pages[page].top - pages.margins.top;
    glyph_tuples(scene)
        .into_iter()
        .filter(|(_, _, y)| {
            f64::from(*y) >= f64::from(rect.y0 - scroll_y) - 1.0
                && f64::from(*y) < f64::from(rect.y1 - scroll_y) + 1.0
        })
        .collect()
}

/// The top-level text block whose `SliceItem::Block` visits several pages,
/// with the page indices of every visit in order.
fn split_text_block(pages: &PaginatedLayout) -> Option<(usize, Vec<usize>)> {
    let mut visits: Vec<(usize, Vec<usize>)> = Vec::new();
    for slice in &pages.pages {
        for item in &slice.items {
            if let SliceItem::Block { block, .. } = item {
                let entry = match visits.iter_mut().find(|(seen, _)| seen == block) {
                    Some(found) => found,
                    None => {
                        visits.push((*block, Vec::new()));
                        visits.last_mut().expect("just pushed")
                    }
                };
                entry.1.push(slice.index);
            }
        }
    }
    visits
        .into_iter()
        .find(|(_, seen)| seen.len() >= 2)
        .map(|(block, seen)| (block, seen))
}

#[test]
fn page_scene_has_background_clip_and_no_chrome() {
    let theme = rmark_theme::Theme::light();
    let layout = layout_doc("Hello page one.\n");
    let pages = paginate_doc(&layout);
    assert_eq!(pages.pages.len(), 1, "the short fixture is one page");
    let scene = render_page(&layout, &pages, 0, &theme, &HashMap::new(), None);
    scene
        .validate()
        .expect("the page scene is well-formed stacks");

    let (push, pop) = clip_pair(&scene);
    assert_eq!(
        (push, pop),
        (1, 1),
        "exactly one clip pair: the content area"
    );

    // The scene's structure: background draw → content clip → content
    // draws → pop. Nothing else — no context/group commands, no footer,
    // no scrollbar / selection / caret chrome after the pop.
    let commands = scene.commands();
    for (i, command) in commands.iter().enumerate() {
        match command {
            imaging::record::Command::Draw(_) => {
                assert!(
                    i == 0 || (i > 1 && i + 1 < commands.len()),
                    "a draw outside the background / clip pair at {i}"
                );
            }
            imaging::record::Command::PushClip(_) => {
                assert_eq!(i, 1, "the content clip pushes second")
            }
            imaging::record::Command::PopClip => {
                assert_eq!(i + 1, commands.len(), "the content pop is last")
            }
            other => panic!("no context or group commands expected: {other:?}"),
        }
    }

    // The background: exactly one viewport-sized fill, painted first, in
    // the theme's background color.
    let first = match &commands[0] {
        imaging::record::Command::Draw(id) => scene.draw_op(*id),
        other => panic!("the scene must open with the background draw: {other:?}"),
    };
    match first {
        imaging::record::Draw::Fill { brush, shape, .. } => {
            assert_eq!(
                shape,
                &imaging::record::Geometry::Rect(kurbo::Rect::new(
                    0.0,
                    0.0,
                    f64::from(pages.page_width),
                    f64::from(pages.page_height)
                )),
                "the background fill spans the page"
            );
            let bg = theme_color(&theme, |t| t.colors.bg);
            assert_eq!(
                *brush,
                peniko::Brush::Solid(bg),
                "the background is the theme bg"
            );
        }
        other => panic!("the first draw must be the background fill: {other:?}"),
    }
    let fills = draws(&scene)
        .iter()
        .filter(|d| matches!(d, imaging::record::Draw::Fill { .. }))
        .count();
    assert_eq!(
        fills, 1,
        "a plain paragraph paints glyphs only, no extra fills"
    );
}

#[test]
fn split_block_draws_only_its_lines_in_each_page() {
    let theme = rmark_theme::Theme::light();
    let text = format!(
        "{}\n",
        "lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod ".repeat(200)
    );
    let layout = layout_doc(&text);
    let pages = paginate_doc(&layout);
    assert!(
        pages.pages.len() >= 2,
        "the long paragraph fixture must split across pages"
    );
    let (block, visiting) = split_text_block(&pages).expect("a text block split across pages");

    let empty: HashMap<String, peniko::ImageData> = HashMap::new();
    // The first visit carries the block's head: every glyph above the cut
    // (the second visit's top IS the cut). Every later visit continues the
    // block: its top is exactly where the flow stopped, so its glyphs sit
    // at/below the cut, i.e. at/under the top margin page-locally.
    let cut = pages.pages[visiting[1]].top;
    let mut union: Vec<(u32, f32)> = Vec::new();
    for (i, &page) in visiting.iter().enumerate() {
        let scene = render_page(&layout, &pages, page, &theme, &empty, None);
        let glyphs = block_glyphs(&scene, &layout, &pages, page, block);
        assert!(!glyphs.is_empty(), "page {page} carries the block's lines");
        if i == 0 {
            let scroll = pages.pages[page].top - pages.margins.top;
            for (_, _, y) in &glyphs {
                assert!(
                    f64::from(*y) < f64::from(cut - scroll),
                    "first visit's glyph y {y} must be above the cut {cut}"
                );
            }
        } else {
            for (_, _, y) in &glyphs {
                assert!(
                    f64::from(*y) >= f64::from(pages.margins.top),
                    "continuation glyph y {y} must be at/below the cut"
                );
            }
        }
        union.extend(glyphs.iter().map(|(id, x, _)| (*id, *x)));
    }

    // The union of all visiting pages' glyphs is the whole block's glyph
    // stream: same count, same (id, x) sequence — x is scroll-independent,
    // so the page streams concatenate to the full document's stream.
    let viewport = Viewport {
        width: pages.page_width,
        height: layout.total_height,
        scroll_x: layout.content_x - pages.margins.left,
        scroll_y: 0.0,
    };
    let reference = build_scene(&layout, &theme, &viewport, &Chrome::default(), &empty);
    let rect = &layout.blocks[block].rect;
    let whole: Vec<(u32, f32)> = glyph_tuples(&reference)
        .into_iter()
        .filter(|(_, _, y)| {
            f64::from(*y) >= f64::from(rect.y0) - 1.0 && f64::from(*y) < f64::from(rect.y1) + 1.0
        })
        .map(|(id, x, _)| (id, x))
        .collect();
    assert_eq!(
        union.len(),
        whole.len(),
        "the two pages must carry every glyph of the block exactly once"
    );
    assert_eq!(
        union, whole,
        "the pages' (id, x) streams concatenate to the block's full stream"
    );
}

#[test]
fn footer_is_drawn_bottom_right_with_muted_color() {
    let theme = rmark_theme::Theme::light();
    let mut engine = golden::golden_engine();
    let line = engine
        .shape_preedit("1 / 3", &theme)
        .expect("the footer line shapes");
    let layout = layout_doc("Hello page one.\n");
    let pages = paginate_doc(&layout);
    let scene = render_page(&layout, &pages, 0, &theme, &HashMap::new(), Some(&line));

    // The footer paints after the content clip's pop — outside the clip.
    let commands = scene.commands();
    let last_pop = commands
        .iter()
        .rposition(|c| matches!(c, imaging::record::Command::PopClip))
        .expect("the content clip pops");
    let after: Vec<&imaging::record::Draw> = commands[last_pop + 1..]
        .iter()
        .filter_map(|c| match c {
            imaging::record::Command::Draw(id) => Some(scene.draw_op(*id)),
            _ => None,
        })
        .collect();
    assert!(
        !after.is_empty(),
        "the footer draws glyph runs after the content pop"
    );
    assert!(
        commands[last_pop + 1..]
            .iter()
            .all(|c| matches!(c, imaging::record::Command::Draw(_))),
        "only draws follow the content pop"
    );

    // Placement (documented in page.rs): the line's rect top sits at
    // page_height − margins.bottom + (margins.bottom − height) / 2 and its
    // right edge lands on the content area's right edge. Every footer
    // glyph is exactly the shaped line's glyph translated by (dx, dy).
    let content_right = pages.margins.left + pages.content_width;
    let target_y0 = pages.page_height - pages.margins.bottom
        + (pages.margins.bottom - line.rect.height()) / 2.0;
    let dx = content_right - line.rect.x1;
    let dy = target_y0 - line.rect.y0;
    let muted = theme_color(&theme, |t| t.colors.muted);

    let mut scene_glyphs: Vec<(u32, f32, f32, peniko::Brush)> = Vec::new();
    for draw in &after {
        if let imaging::record::Draw::GlyphRun(run) = draw {
            assert_eq!(
                run.brush,
                peniko::Brush::Solid(muted),
                "the footer paints in the theme's muted color"
            );
            for glyph in &run.glyphs {
                scene_glyphs.push((glyph.id, glyph.x, glyph.y, run.brush.clone()));
            }
        } else {
            panic!("the footer paints glyph runs only: {draw:?}");
        }
    }
    let mut source_glyphs: Vec<(u32, f32, f32)> = Vec::new();
    for run in &line.runs {
        for glyph in &run.run.glyphs {
            source_glyphs.push((glyph.id, glyph.x, glyph.y));
        }
    }
    assert_eq!(
        scene_glyphs.len(),
        source_glyphs.len(),
        "every footer glyph comes from the shaped line"
    );
    for ((id, x, y, _), (source_id, source_x, source_y)) in
        scene_glyphs.iter().zip(source_glyphs.iter())
    {
        assert_eq!(id, source_id, "same glyphs, translated");
        assert!(
            (x - (source_x + dx)).abs() < 1e-4,
            "right-aligned translation"
        );
        assert!(
            (y - (source_y + dy)).abs() < 1e-4,
            "bottom-band translation"
        );
    }

    // The band invariants: glyphs below the content area, inside the page,
    // ending at the content area's right edge.
    let content_bottom = pages.page_height - pages.margins.bottom;
    for (_, x, y, _) in &scene_glyphs {
        assert!(
            f64::from(*y) >= f64::from(content_bottom),
            "footer glyph y {y} must sit below the content area"
        );
        assert!(
            f64::from(*y) <= f64::from(pages.page_height),
            "inside the page"
        );
        assert!(
            f64::from(*x) <= f64::from(content_right),
            "footer glyph x {x} must not pass the content area's right edge"
        );
        assert!(
            f64::from(*x) >= f64::from(content_right - line.rect.width()) - 1.0,
            "footer glyph x {x} must sit within one line width of the right edge"
        );
    }
}
