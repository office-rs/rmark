//! Chrome drawing: the scrollbar overlay. (Selection rects draw before
//! the text, straight out of `layout.line_rects` in `scene.rs`.)

use crate::theme_color;
use imaging::Painter;
use rmark_theme::Theme;

/// The right-edge scrollbar: a 10 px track and a thumb (never shorter
/// than 24 px) positioned by the scroll fraction.
pub(crate) fn draw_scrollbar(
    p: &mut Painter<'_>,
    theme: &Theme,
    viewport: &crate::Viewport,
    thumb: &crate::ScrollbarState,
) {
    let track_w = 10.0f32;
    let x = viewport.width - track_w;
    let track = kurbo::Rect::new(
        f64::from(x),
        0.0,
        f64::from(viewport.width),
        f64::from(viewport.height),
    );
    let track_color = theme_color(theme, |t| t.colors.scrollbar_track);
    p.fill_rect(track, track_color);
    let thumb_h = thumb.thumb_h.max(24.0);
    let thumb_rect = kurbo::Rect::new(
        f64::from(x),
        f64::from(thumb.thumb_y),
        f64::from(viewport.width),
        f64::from(thumb.thumb_y + thumb_h),
    );
    let thumb_color = theme_color(theme, |t| t.colors.scrollbar_thumb);
    p.fill_rect(thumb_rect, thumb_color);
}
