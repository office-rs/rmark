//! Scene tests: glyph-run counts, selection rects, code backgrounds,
//! viewport culling, the empty document, link hover.

#[path = "support/mod.rs"]
mod support;

use rmark_layout::{DocumentLayout, LayoutEngine, LayoutOptions, Mode};
use rmark_parser::{parse_str, ParseOptions};
use rmark_renderer::{build_scene, Chrome, Viewport};
use std::collections::HashMap;

fn viewport() -> Viewport {
    Viewport {
        width: 800.0,
        height: 600.0,
        scroll_x: 0.0,
        scroll_y: 0.0,
    }
}

fn scene_for(
    text: &str,
    chrome: &Chrome,
    scroll_y: f32,
) -> (DocumentLayout, imaging::record::Scene) {
    let mut engine = support::golden::golden_engine();
    let doc = parse_str(text, &ParseOptions::default());
    let layout = engine.layout(&doc, 800.0, Mode::Rendered, &LayoutOptions::default());
    let vp = Viewport {
        scroll_y,
        ..viewport()
    };
    let scene = build_scene(
        &layout,
        &rmark_theme::Theme::light(),
        &vp,
        chrome,
        &HashMap::new(),
    );
    (layout, scene)
}

/// The number of glyph runs in the scene.
fn glyph_runs(scene: &imaging::record::Scene) -> usize {
    scene
        .commands()
        .iter()
        .filter(|command| {
            matches!(
                command,
                imaging::record::Command::Draw(id)
                    if matches!(scene.draw_op(*id), imaging::record::Draw::GlyphRun(_))
            )
        })
        .count()
}

/// The number of solid-fill draws whose brush equals `color`.
fn fills_of_color(scene: &imaging::record::Scene, color: peniko::Color) -> usize {
    scene
        .commands()
        .iter()
        .filter(|command| {
            matches!(
                command,
                imaging::record::Command::Draw(id)
                    if matches!(
                        scene.draw_op(*id),
                        imaging::record::Draw::Fill { brush: peniko::Brush::Solid(c), .. } if *c == color
                    )
            )
        })
        .count()
}

fn all_fills(scene: &imaging::record::Scene) -> usize {
    scene
        .commands()
        .iter()
        .filter(|command| matches!(command, imaging::record::Command::Draw(_)))
        .count()
}

#[test]
fn one_glyph_run_per_styled_run() {
    let (layout, scene) = scene_for("Hello **big** world", &Chrome::default(), 0.0);
    let expected: usize = layout
        .blocks
        .iter()
        .map(|block| match &block.content {
            rmark_layout::BlockContent::Paragraph(text) => {
                text.lines.iter().map(|line| line.runs.len()).sum()
            }
            _ => 0,
        })
        .sum();
    assert!(expected >= 3, "three styled runs in the fixture");
    assert_eq!(glyph_runs(&scene), expected);
}

#[test]
fn selection_adds_rects_only_for_visible_cells() {
    let theme = rmark_theme::Theme::light();
    let sel = rmark_renderer::theme_color(&theme, |t| t.colors.selection);
    let (layout, plain) = scene_for("Hello **bold** world", &Chrome::default(), 0.0);
    let base = all_fills(&plain);
    // The whole paragraph selected: only visible-range cells gain rects.
    let chrome = Chrome {
        selection: Some(0..layout.blocks[0].span.end),
        ..Chrome::default()
    };
    let (_, selected) = scene_for("Hello **bold** world", &chrome, 0.0);
    let with_sel = all_fills(&selected);
    let added = with_sel - base;
    assert_eq!(
        added, 1,
        "one line box for the one-line selection, got {added}"
    );
    assert!(fills_of_color(&selected, sel) >= 1);
}

#[test]
fn code_block_paints_one_background() {
    let theme = rmark_theme::Theme::light();
    let code_bg = rmark_renderer::theme_color(&theme, |t| t.colors.code_bg);
    let (_, scene) = scene_for("```\nx\n```\n", &Chrome::default(), 0.0);
    assert_eq!(
        fills_of_color(&scene, code_bg),
        1,
        "exactly one code background"
    );
}

#[test]
fn offscreen_blocks_are_culled() {
    let text = rmark_corpus::large_markdown(300);
    let mut engine = support::golden::golden_engine();
    let doc = parse_str(&text, &ParseOptions::default());
    let layout = engine.layout(&doc, 800.0, Mode::Rendered, &LayoutOptions::default());
    let vp = Viewport {
        scroll_y: layout.total_height / 2.0,
        ..viewport()
    };
    let mid = build_scene(
        &layout,
        &rmark_theme::Theme::light(),
        &vp,
        &Chrome::default(),
        &HashMap::new(),
    );
    // The reference scene sees the WHOLE document (one tall viewport).
    let vp_all = Viewport {
        height: layout.total_height,
        ..viewport()
    };
    let all = build_scene(
        &layout,
        &rmark_theme::Theme::light(),
        &vp_all,
        &Chrome::default(),
        &HashMap::new(),
    );
    assert!(
        glyph_runs(&mid) < glyph_runs(&all),
        "mid-scroll culls glyph runs: {} < {}",
        glyph_runs(&mid),
        glyph_runs(&all)
    );
}

#[test]
fn empty_doc_draws_only_background() {
    let (_, scene) = scene_for("", &Chrome::default(), 0.0);
    assert!(scene.validate().is_ok(), "the scene must validate");
    assert_eq!(glyph_runs(&scene), 0);
    let theme = rmark_theme::Theme::light();
    let bg = rmark_renderer::theme_color(&theme, |t| t.colors.bg);
    assert_eq!(fills_of_color(&scene, bg), 1, "only the background fill");
}

#[test]
fn link_underline_and_hover() {
    let theme = rmark_theme::Theme::light();
    let link = rmark_renderer::theme_color(&theme, |t| t.colors.link);
    let strokes_of_width = |scene: &imaging::record::Scene, width: f64| {
        scene
            .commands()
            .iter()
            .filter(|command| {
                matches!(
                    command,
                    imaging::record::Command::Draw(id)
                        if matches!(
                            scene.draw_op(*id),
                            imaging::record::Draw::Stroke { stroke, brush: peniko::Brush::Solid(c), .. }
                                if stroke.width == width && *c == link
                        )
                )
            })
            .count()
    };
    let (_, plain) = scene_for("[t](https://u)", &Chrome::default(), 0.0);
    assert_eq!(strokes_of_width(&plain, 1.0), 1, "one 1px underline");
    let chrome = Chrome {
        hover_link: Some(1..2),
        ..Chrome::default()
    };
    let (_, hovered) = scene_for("[t](https://u)", &chrome, 0.0);
    assert_eq!(strokes_of_width(&hovered, 2.0), 1, "hover thickens to 2px");
    assert_eq!(strokes_of_width(&hovered, 1.0), 0);
}

// ----- editing chrome (plan Task 3, appendix E-4/E-5) -----

/// Solid fills whose rect equals the given one (± 0.01) in `color`.
fn fills_at(
    scene: &imaging::record::Scene,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    color: peniko::Color,
) -> usize {
    scene
        .commands()
        .iter()
        .filter(|command| {
            matches!(
                command,
                imaging::record::Command::Draw(id)
                    if matches!(
                        scene.draw_op(*id),
                        imaging::record::Draw::Fill {
                            shape: imaging::record::Geometry::Rect(rect),
                            brush: peniko::Brush::Solid(c),
                            ..
                        } if (rect.x0 - x0).abs() < 0.01
                            && (rect.y0 - y0).abs() < 0.01
                            && (rect.x1 - x1).abs() < 0.01
                            && (rect.y1 - y1).abs() < 0.01
                            && *c == color
                    )
            )
        })
        .count()
}

/// The x of every glyph run's first glyph.
fn first_glyph_xs(scene: &imaging::record::Scene) -> Vec<f32> {
    scene
        .commands()
        .iter()
        .filter_map(|command| match command {
            imaging::record::Command::Draw(id) => match scene.draw_op(*id) {
                imaging::record::Draw::GlyphRun(run) => run.glyphs.first().map(|glyph| glyph.x),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

#[test]
fn caret_is_a_two_px_text_colored_rect() {
    let theme = rmark_theme::Theme::light();
    let text_color = rmark_renderer::theme_color(&theme, |t| t.colors.text);
    let (_, plain) = scene_for("abc", &Chrome::default(), 0.0);
    let base = all_fills(&plain);
    let chrome = Chrome {
        caret: Some(rmark_layout::Rect::new(30.0, 40.0, 40.0, 60.0)),
        ..Chrome::default()
    };
    let (_, with_caret) = scene_for("abc", &chrome, 0.0);
    assert_eq!(all_fills(&with_caret), base + 1, "exactly one added fill");
    // 2 px wide, the caret rect's height, in the text color
    assert_eq!(
        fills_at(&with_caret, 30.0, 40.0, 32.0, 60.0, text_color),
        1,
        "the caret is a 2 px text-colored rect"
    );
}

#[test]
fn preedit_draws_glyphs_and_underline_at_caret() {
    let theme = rmark_theme::Theme::light();
    let text_color = rmark_renderer::theme_color(&theme, |t| t.colors.text);
    let mut engine = support::golden::golden_engine();
    let line = engine
        .shape_preedit("ni", &theme)
        .expect("a non-empty preedit shapes one line");
    let at = rmark_layout::Rect::new(100.0, 50.0, 102.0, 70.0);
    let chrome = Chrome {
        preedit: Some(rmark_renderer::PreeditChrome {
            at,
            line: line.clone(),
        }),
        ..Chrome::default()
    };
    let (_, plain) = scene_for("abc", &Chrome::default(), 0.0);
    let (_, with_preedit) = scene_for("abc", &chrome, 0.0);
    assert_eq!(
        glyph_runs(&with_preedit),
        glyph_runs(&plain) + line.runs.len(),
        "one glyph run per preedit run"
    );
    // the preedit glyphs start at the insertion point (the body text sits
    // at the content margin, so x == 100 can only be the preedit)
    let xs = first_glyph_xs(&with_preedit);
    assert!(
        xs.iter().any(|x| (*x - 100.0).abs() < 0.01),
        "preedit glyphs start at at.x0, got {xs:?}"
    );
    // the underline: exactly one fill, line-width × 1, at baseline + 2
    let dy = at.y0 - line.rect.y0;
    let underline_y0 = f64::from(line.baseline + dy + 2.0);
    assert_eq!(
        fills_at(
            &with_preedit,
            f64::from(at.x0),
            underline_y0,
            f64::from(at.x0 + line.rect.width()),
            underline_y0 + 1.0,
            text_color
        ),
        1,
        "the preedit underline sits baseline+2, line-width × 1"
    );
}

#[test]
fn no_caret_no_preedit_adds_nothing() {
    let (_, plain) = scene_for("Hello **bold** world", &Chrome::default(), 0.0);
    let focused = Chrome {
        focus: true,
        ..Chrome::default()
    };
    let (_, focused_scene) = scene_for("Hello **bold** world", &focused, 0.0);
    assert_eq!(
        plain.commands().len(),
        focused_scene.commands().len(),
        "focus alone adds no draws yet"
    );
    assert_eq!(first_glyph_xs(&plain), first_glyph_xs(&focused_scene));
}
