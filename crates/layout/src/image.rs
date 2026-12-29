//! Image layout: a paragraph that is exactly one image lays out as an
//! image block (placeholder or intrinsic size); inline images stay in the
//! paragraph flow as font-size placeholders (Task 8's U+FFFC).

use crate::types::Rect;
use rmark_doc::{Inline, Node};
use rmark_theme::Theme;

/// Whether a paragraph's inlines are exactly one image (whitespace text
/// around it ignored), and that image node.
pub(crate) fn block_image(inlines: &[Node<Inline>]) -> Option<&Node<Inline>> {
    let is_blank = |node: &Node<Inline>| {
        matches!(
            node.kind,
            Inline::Text { ref text } if text.trim().is_empty()
        )
    };
    let mut images = inlines.iter().filter(|n| matches!(n.kind, Inline::Image { .. }));
    let image = images.next()?;
    if images.next().is_none() && inlines.iter().all(|n| matches!(n.kind, Inline::Image { .. }) || is_blank(n)) {
        Some(image)
    } else {
        None
    }
}

/// The image rect for a destination, given the theme and optional
/// intrinsic size: placeholder when unknown, clamped to `content_width`
/// keeping the aspect ratio when known.
pub(crate) fn image_rect(
    theme: &Theme,
    content_width: f32,
    intrinsic: Option<(u32, u32)>,
) -> Rect {
    match intrinsic {
        None => {
            let w = theme.spacing.image_placeholder_width.min(content_width);
            let h = theme.spacing.image_placeholder_height * w / theme.spacing.image_placeholder_width;
            Rect::new(0.0, 0.0, w, h)
        }
        Some((iw, ih)) => {
            let w = (iw as f32).min(content_width);
            let h = w * ih as f32 / iw as f32;
            Rect::new(0.0, 0.0, w, h)
        }
    }
}
