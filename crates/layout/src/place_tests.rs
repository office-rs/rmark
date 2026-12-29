//! Unit tests of `place.rs` (line placement over shaped text).

use super::*;
use crate::test_support::golden_engine;
use crate::types::RunStyle;
use rmark_doc::Inline;
use rmark_doc::Node;
use std::ops::Range;

fn shaped_hello() -> (office_rs_fonts::ShapedText, FlatText, crate::LayoutEngine) {
    let mut engine = golden_engine();
    let mut flat = FlatText::default();
    let theme = rmark_theme::Theme::light();
    flatten(
        &[Node {
            kind: Inline::Text {
                text: "Hello".into(),
            },
            span: 0..5,
        }],
        RunStyle::body(16.0),
        &theme,
        &mut flat,
    );
    let shaped = shape_flat(engine.fonts(), &mut flat, &theme);
    (shaped, flat, engine)
}

fn one_line_plan(
    shaped: &office_rs_fonts::ShapedText,
) -> Vec<LinePlan> {
    break_lines(shaped, 800.0)
}

#[test]
fn baseline_sits_inside_rect_and_glyphs_share_it() {
    let mut engine = golden_engine();
    let theme = rmark_theme::Theme::light();
    let (shaped, flat, _) = shaped_hello();
    let plans = one_line_plan(&shaped);
    assert_eq!(plans.len(), 1);
    let (line_height, baseline) =
        line_metrics(&shaped, &plans[0], &flat, &theme);
    let placed = place_line(
        &plans[0], &shaped, &flat, 10.0, 20.0, line_height, rmark_doc::Alignment::Left, 800.0,
    );
    assert_eq!(placed.rect.height(), line_height);
    assert!(
        placed.baseline > placed.rect.y0 && placed.baseline < placed.rect.y1,
        "baseline {} must sit inside the line rect {:?}",
        placed.baseline,
        placed.rect
    );
    let baseline_offset = placed.baseline - placed.rect.y0;
    for run in &placed.runs {
        // Glyphs carry the line-relative baseline in y.
        for glyph in &run.run.glyphs {
            assert!(
                (glyph.y - baseline_offset).abs() < 0.01,
                "glyph y {} off the shared baseline offset {}",
                glyph.y,
                baseline_offset
            );
        }
    }
    let _ = &mut engine;
}

#[test]
fn cells_are_contiguous_and_ascending() {
    let (shaped, flat, _) = shaped_hello();
    let plans = one_line_plan(&shaped);
    let (line_height, _) = line_metrics(&shaped, &plans[0], &flat, &rmark_theme::Theme::light());
    let placed = place_line(
        &plans[0], &shaped, &flat, 0.0, 0.0, line_height, rmark_doc::Alignment::Left, 800.0,
    );
    let mut prev_end = None;
    let mut prev_x = None;
    for cell in &placed.cells {
        match prev_end {
            Some(end) => assert_eq!(cell.flat.start, end, "cells must be contiguous"),
            None => assert_eq!(cell.flat.start, 0),
        }
        prev_end = Some(cell.flat.end);
        if let Some(x) = prev_x {
            assert!(cell.x >= x, "cell x must ascend");
        }
        prev_x = Some(cell.x);
    }
}

#[test]
fn center_alignment_shifts_first_cell() {
    let (shaped, flat, _) = shaped_hello();
    let plans = one_line_plan(&shaped);
    let theme = rmark_theme::Theme::light();
    let (line_height, _) = line_metrics(&shaped, &plans[0], &flat, &theme);
    let left = place_line(
        &plans[0], &shaped, &flat, 0.0, 0.0, line_height, rmark_doc::Alignment::Left, 800.0,
    );
    let centered = place_line(
        &plans[0], &shaped, &flat, 0.0, 0.0, line_height, rmark_doc::Alignment::Center, 800.0,
    );
    let expected = (800.0 - plans[0].advance) / 2.0;
    assert!(
        (centered.cells[0].x - expected).abs() < 0.01,
        "first cell x {} != x0 + (width - advance)/2 = {}",
        centered.cells[0].x,
        expected
    );
    assert!(left.cells[0].x < centered.cells[0].x);
}
