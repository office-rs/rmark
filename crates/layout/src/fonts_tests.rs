//! Unit tests of `fonts.rs`, exercising the golden font subsets.

use super::*;
use crate::test_support::{golden_engine, golden_fonts};

#[test]
fn golden_fonts_register_and_name_families() {
    let mut e = golden_engine();
    let names = e.fonts().registered_family_names();
    assert!(names.iter().any(|n| n == "Noto Sans"));
    assert!(names.iter().any(|n| n == "Noto Sans CJK SC"));
}

#[test]
fn epoch_bumps_per_successful_registration() {
    let mut e = LayoutEngine::new_wasm(rmark_theme::Theme::light());
    assert_eq!(e.fonts().epoch(), 0);
    let (sans, _) = golden_fonts();
    assert!(e.fonts().register_font_data(sans));
    assert_eq!(e.fonts().epoch(), 1);
}

#[test]
fn shaper_measures_text() {
    let mut e = golden_engine();
    let spec = office_rs_fonts::FontSpec::default().with_size(16.0);
    let shaped = office_rs_fonts::shape_line(e.fonts().shaper(), "Hello", &spec, &[], &[]);
    assert!(shaped.advance > 0.0);
    assert_eq!(shaped.text_len, 5);
    assert!(!shaped.runs.is_empty());
}
