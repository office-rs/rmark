//! Renderer-facing types: the viewport, scrollbar state and host chrome.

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

/// Host-provided chrome: selection, hovered link, scrollbar, focus ring.
#[derive(Debug, Default, Clone)]
pub struct Chrome {
    pub selection: Option<std::ops::Range<usize>>,
    pub hover_link: Option<std::ops::Range<usize>>,
    pub scrollbar: Option<ScrollbarState>,
    pub focus: bool,
}
