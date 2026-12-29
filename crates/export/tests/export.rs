//! Headless facade tests: HTML passthrough, digest agreement with the
//! engine's own layout, glyph presence.

#[path = "support/mod.rs"]
mod support;

use rmark_export::{render_to_scene, to_html};
use rmark_layout::{layout_digest, LayoutEngine, LayoutOptions, Mode};
use rmark_parser::{parse_str, ParseOptions};

#[test]
fn html_passthrough() {
    assert_eq!(to_html("# Hi\n", &ParseOptions::default()), "<h1>Hi</h1>\n");
}

#[test]
fn scene_digest_matches_engine_layout() {
    let mut engine = support::golden::golden_engine();
    let theme = rmark_theme::Theme::light();
    let text = "# Title\n\nHello **world** and `code`.\n\n- a\n- b\n";
    let (layout, scene) = render_to_scene(text, &theme, 800.0, &mut engine, Mode::Rendered);
    assert!(scene.validate().is_ok(), "the scene must validate");

    // The same engine, laid by hand: identical digest.
    let doc = parse_str(text, &ParseOptions::default());
    let hand = engine.layout(&doc, 800.0, Mode::Rendered, &LayoutOptions::default());
    assert_eq!(
        layout_digest(&layout),
        layout_digest(&hand),
        "render_to_scene's layout equals the manual parse → layout"
    );
}

#[test]
fn scene_has_glyphs_for_text() {
    let mut engine = support::golden::golden_engine();
    let theme = rmark_theme::Theme::light();
    let (_, scene) = render_to_scene("abc", &theme, 800.0, &mut engine, Mode::Rendered);
    let glyph_runs = scene
        .commands()
        .iter()
        .filter(|command| {
            matches!(
                command,
                imaging::record::Command::Draw(id)
                    if matches!(scene.draw_op(*id), imaging::record::Draw::GlyphRun(_))
            )
        })
        .count();
    assert!(glyph_runs >= 1, "text produces glyph runs");
}
