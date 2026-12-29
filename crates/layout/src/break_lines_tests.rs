//! Unit tests of `break_lines.rs`, shaped with the golden fonts (real
//! shaping — the breaker is only as good as its break opportunities).

use super::*;
use crate::test_support::golden_engine;
use crate::types::RunStyle;

fn shape(words: usize) -> office_rs_fonts::ShapedText {
    let mut engine = golden_engine();
    let text = "word ".repeat(words);
    let spec = office_rs_fonts::FontSpec::default().with_size(16.0);
    office_rs_fonts::shape_line(engine.fonts().shaper(), &text, &spec, &[], &[])
}

#[test]
fn wraps_at_width_without_losing_clusters() {
    let shaped = shape(100);
    let lines = break_lines(&shaped, 200.0);
    assert!(lines.len() > 1, "100 words at 200 px must wrap");
    let total: usize = lines.iter().map(|l| l.cells.len()).sum();
    let clusters: usize = shaped.runs.iter().map(|r| r.clusters.len()).sum();
    assert_eq!(total, clusters, "every cluster lands on exactly one line");
    for line in &lines {
        assert!(
            line.advance <= 200.0 + f32::EPSILON,
            "line advance {} overflows 200",
            line.advance
        );
    }
}

#[test]
fn hard_break_ends_line() {
    let mut engine = golden_engine();
    let spec = office_rs_fonts::FontSpec::default().with_size(16.0);
    let shaped =
        office_rs_fonts::shape_line(engine.fonts().shaper(), "a\nb", &spec, &[], &[]);
    let lines = break_lines(&shaped, 800.0);
    assert_eq!(lines.len(), 2);
    assert!(lines[0].hard_break);
    assert!(!lines[1].hard_break);
}

#[test]
fn empty_text_gives_one_empty_line() {
    let mut engine = golden_engine();
    let spec = office_rs_fonts::FontSpec::default().with_size(16.0);
    let shaped = office_rs_fonts::shape_line(engine.fonts().shaper(), "", &spec, &[], &[]);
    let lines = break_lines(&shaped, 800.0);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].cells.is_empty());
}

#[test]
fn unbreakable_word_overflows_without_panic() {
    let mut engine = golden_engine();
    let word = "x".repeat(300);
    let spec = office_rs_fonts::FontSpec::default().with_size(16.0);
    let shaped = office_rs_fonts::shape_line(engine.fonts().shaper(), &word, &spec, &[], &[]);
    let lines = break_lines(&shaped, 50.0);
    assert_eq!(lines.len(), 1, "no break opportunity, no break");
    assert!(lines[0].advance > 50.0);
}

#[test]
fn cjk_breaks_between_characters() {
    let mut engine = golden_engine();
    let text = "一二三四五六七八九十百千".repeat(1);
    let spec = office_rs_fonts::FontSpec::default().with_size(16.0);
    let shaped = office_rs_fonts::shape_line(engine.fonts().shaper(), &text, &spec, &[], &[]);
    let char_advance = shaped.advance / 12.0;
    let width = char_advance * 4.0 + 1.0;
    let lines = break_lines(&shaped, width);
    assert!(lines.len() >= 3, "12 CJK chars at ~4-char width wrap");
    for line in &lines {
        assert!(
            line.cells.len() <= 4,
            "line holds {} clusters, more than the width fits",
            line.cells.len()
        );
    }
}

#[test]
fn style_carries_through_shape_flat() {
    // A two-style flat text shapes into runs split at the style boundary.
    let _ = RunStyle::body(16.0);
    let mut engine = golden_engine();
    let mut flat = FlatText {
        text: "bold code".into(),
        runs: vec![
            FlatRun {
                range: 0..5,
                style: RunStyle::body(16.0),
            },
            FlatRun {
                range: 5..9,
                style: RunStyle::code(14.0, None),
            },
        ],
        map: vec![(0, 0), (9, 9)],
    };
    let theme = rmark_theme::Theme::light();
    let shaped = shape_flat(engine.fonts(), &mut flat, &theme);
    assert!(!shaped.runs.is_empty());
    assert!(shaped.advance > 0.0);
}
