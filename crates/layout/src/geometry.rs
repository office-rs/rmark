//! Coordinate helpers shared by the geometry APIs (content width, char
//! snapping). The document-level hit/rect/line-rects live on
//! `DocumentLayout` in `document.rs`.

use rmark_theme::Theme;

/// Snap `offset` down to the start of the char containing it (a hit or
/// caret inside a multi-byte char reports the char's start).
pub fn snap_to_char_start(text: &str, mut offset: usize) -> usize {
    while offset > 0 && !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

/// The content width for a viewport width: inside the paddings, capped by
/// the theme's max (the same rule `DocumentLayout::content_width_for`
/// applies — kept as a free function for callers that only hold a theme).
pub fn content_width_for(width: f32, theme: &Theme) -> f32 {
    (width - 2.0 * theme.layout.viewport_padding).min(theme.layout.max_content_width)
}
