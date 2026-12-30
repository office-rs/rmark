//! Shared layout value types: rectangles, style roles and the line plan
//! the breaker produces.

use rmark_highlight::StyleClass;
use rmark_theme::Sizes;

/// An axis-aligned rectangle in document coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    pub const fn new(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Rect { x0, y0, x1, y1 }
    }

    pub fn width(&self) -> f32 {
        self.x1 - self.x0
    }

    pub fn height(&self) -> f32 {
        self.y1 - self.y0
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x0 && x < self.x1 && y >= self.y0 && y < self.y1
    }
}

/// Which theme font family set and line-height multiplier apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontRole {
    Body,
    Heading,
    Code,
}

/// The resolved style of one stretch of flat text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RunStyle {
    pub role: FontRole,
    pub font_size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub link: bool,
    pub code: bool,
    pub image: bool,
    pub task: bool,
    pub footnote: bool,
    pub class: Option<StyleClass>,
}

impl RunStyle {
    /// Plain body text at `size`.
    pub fn body(size: f32) -> Self {
        RunStyle {
            role: FontRole::Body,
            font_size: size,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            link: false,
            code: false,
            image: false,
            task: false,
            footnote: false,
            class: None,
        }
    }

    /// A heading level (1..=6): bold, heading role, the theme's size.
    pub fn heading(level: u8, sizes: &Sizes) -> Self {
        let idx = (level as usize).clamp(1, 6) - 1;
        RunStyle {
            role: FontRole::Heading,
            font_size: sizes.heading[idx],
            bold: true,
            ..RunStyle::body(sizes.base)
        }
    }

    /// Inline or block code at the code size.
    pub fn code(size: f32, class: Option<StyleClass>) -> Self {
        RunStyle {
            role: FontRole::Code,
            font_size: size,
            code: true,
            class,
            ..RunStyle::body(size)
        }
    }
}

/// One line plan from the first-fit breaker: `(run, cluster)` cell indices
/// into the shaped text, the line's non-trailing advance, and its trailing
/// whitespace advance.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LinePlan {
    pub cells: Vec<(usize, usize)>,
    pub advance: f32,
    pub trailing_ws: f32,
    pub hard_break: bool,
}

/// Layout mode: rendered markdown, the raw source one-line-per-block, or
/// LivePreview — the editor's hybrid where the focus block lays as source
/// lines while everything else stays rendered (spec §5.4: mode is a
/// layout policy).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Rendered,
    Source,
    LivePreview,
}

/// Layout policy switches (spec §5.9: frontmatter and html blocks are
/// hidden unless shown). `focus` is the editing focus — the caret
/// `x..x` or the selection — and only [`Mode::LivePreview`] reads it:
/// the block holding `focus.start` lays as source lines, every other
/// block lays rendered. Not `Copy` (`Range` isn't): clone it — the
/// per-pass construction stays cheap.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LayoutOptions {
    pub show_frontmatter: bool,
    pub show_html_blocks: bool,
    pub focus: Option<std::ops::Range<usize>>,
}
