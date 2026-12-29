//! Scene composition: background → selection (under text) → clipped
//! visible blocks → scrollbar. Rendering is a pure function of the layout,
//! theme, viewport, chrome and the decoded image store.

use crate::blocks::{draw_visible_blocks, DrawCtx};
use crate::theme_color;
use crate::chrome::draw_scrollbar;
use crate::types::{Chrome, Viewport};
use imaging::Painter;
use rmark_layout::DocumentLayout;
use rmark_theme::Theme;
use std::collections::HashMap;

/// Compose one frame: the whole visible document state → `record::Scene`.
#[allow(clippy::too_many_arguments)]
pub fn build_scene(
    layout: &DocumentLayout,
    theme: &Theme,
    viewport: &Viewport,
    chrome: &Chrome,
    images: &HashMap<String, peniko::ImageData>,
) -> imaging::record::Scene {
    let mut scene = imaging::record::Scene::default();
    {
        // The per-block helpers stay dyn-dispatched: one painter, many
        // block kinds.
        let mut painter = Painter::new(&mut scene);
        let mut p = painter.as_dyn();
        let ctx = DrawCtx {
            theme,
            viewport,
            chrome,
            images,
        };
        let viewport_rect = kurbo::Rect::new(
            0.0,
            0.0,
            f64::from(viewport.width),
            f64::from(viewport.height),
        );

        // 1. The viewport background — always painted, empty doc included.
        let bg = theme_color(theme, |t| t.colors.bg);
        p.fill_rect(viewport_rect, bg);

        // 2. Selection rectangles BEFORE the text (they sit under it).
        if let Some(range) = &chrome.selection {
            let selection = theme_color(theme, |t| t.colors.selection);
            for rect in layout.line_rects(range) {
                p.fill_rect(ctx.rect(rect), selection);
            }
        }

        // 3. Everything else clips to the viewport.
        p.push_fill_clip(viewport_rect);
        draw_visible_blocks(&mut p, &ctx, layout);
        p.pop_clip();

        // 4. The scrollbar overlays the right edge (chrome above all).
        if let Some(thumb) = &chrome.scrollbar {
            draw_scrollbar(&mut p, theme, viewport, thumb);
        }
    }
    scene
}
