//! Renderer-facing types: the viewport, scrollbar state and host chrome.

use rmark_layout::Rect;

/// The viewport the scene is composed for (document px).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub width: f32,
    pub height: f32,
    pub scroll_x: f32,
    pub scroll_y: f32,
}

/// One scrollbar thumb's geometry (right-edge overlay).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollbarState {
    pub thumb_y: f32,
    pub thumb_h: f32,
}

/// The IME preedit line drawn at the caret (appendix E-5): the layout
/// engine shapes it as one unwrapped body-style line at the origin; the
/// renderer translates it to `at` and adds the composition underline.
#[derive(Debug, Clone, PartialEq)]
pub struct PreeditChrome {
    /// The caret rectangle in viewport coordinates; `x0` is the insertion
    /// point.
    pub at: Rect,
    /// The shaped line (rect at the origin).
    pub line: rmark_layout::PlacedLine,
}

/// Host-provided chrome: selection, hovered link, scrollbar, focus ring,
/// and the editing caret / preedit (appendix E-4/E-5). The caret and
/// preedit rectangles arrive in viewport coordinates.
#[derive(Debug, Default, Clone)]
pub struct Chrome {
    pub selection: Option<std::ops::Range<usize>>,
    pub hover_link: Option<std::ops::Range<usize>>,
    pub scrollbar: Option<ScrollbarState>,
    pub focus: bool,
    /// The caret rectangle while visible (2 px wide when drawn).
    pub caret: Option<Rect>,
    /// The active composition, drawn at the caret.
    pub preedit: Option<PreeditChrome>,
}
