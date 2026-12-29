//! Theme token serde and sanity tests.

use rmark_theme::{Color, Colors, Theme};

#[test]
fn light_roundtrips_through_json() {
    let t = Theme::light();
    let s = serde_json::to_string(&t).unwrap();
    assert_eq!(serde_json::from_str::<Theme>(&s).unwrap(), t);
}

#[test]
fn dark_roundtrips_through_json() {
    let t = Theme::dark();
    let s = serde_json::to_string(&t).unwrap();
    assert_eq!(serde_json::from_str::<Theme>(&s).unwrap(), t);
}

#[test]
fn dark_differs_where_it_must() {
    let (l, d) = (Theme::light(), Theme::dark());
    assert_ne!(l.colors.bg, d.colors.bg);
    assert_eq!(l.sizes, d.sizes);
    assert_eq!(l.spacing, d.spacing);
}

#[test]
fn every_number_is_finite_and_non_negative() {
    for theme in [Theme::light(), Theme::dark()] {
        let s = &theme.spacing;
        let numbers: Vec<f32> = [
            theme.sizes.base,
            theme.sizes.code,
            theme.sizes.small,
            theme.layout.max_content_width,
            theme.layout.viewport_padding,
            s.paragraph,
            s.list_indent,
            s.list_item_gap_tight,
            s.list_item_gap_loose,
            s.blockquote_indent,
            s.blockquote_border_width,
            s.code_padding,
            s.code_block_radius,
            s.code_inline_padding_x,
            s.table_cell_padding_x,
            s.table_cell_padding_y,
            s.table_border_width,
            s.hr_margin,
            s.image_placeholder_width,
            s.image_placeholder_height,
            s.checkbox_size,
            s.footnote_scale,
        ]
        .into_iter()
        .chain(theme.sizes.heading)
        .chain(s.heading_top)
        .chain(s.heading_bottom)
        .collect();
        for n in &numbers {
            assert!(n.is_finite() && *n >= 0.0, "non-finite/negative: {n}");
        }
        for n in [
            theme.sizes.base,
            theme.sizes.code,
            theme.sizes.small,
            theme.layout.max_content_width,
            theme.layout.viewport_padding,
        ] {
            assert!(n > 0.0, "size must be positive: {n}");
        }
        for lh in [
            theme.line_heights.body,
            theme.line_heights.heading,
            theme.line_heights.code,
        ] {
            assert!(lh >= 1.0, "line height below 1.0: {lh}");
        }
    }
}

#[test]
fn one_token_override_by_struct_update() {
    let t = Theme {
        colors: Colors {
            link: Color::rgb(1, 2, 3),
            ..Theme::light().colors
        },
        ..Theme::light()
    };
    assert_eq!(t.colors.link, Color::rgb(1, 2, 3));
    assert_eq!(t.sizes.base, 16.0);
}
