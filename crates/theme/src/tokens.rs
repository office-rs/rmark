//! The flat theme token set (pure serde data — no syntect, spec §5.1).
//! Every token a host may override lives on one of these structs; layouts
//! read sizes/spacing/line-heights, the renderer reads colors.

use serde::{Deserialize, Serialize};

/// An 8-bit RGBA color. Built with [`Color::rgb`] (alpha 255) or
/// [`Color::from_hex`] (`#rrggbb`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Color { r, g, b, a: 255 }
    }

    /// `#rrggbb` (a leading `#` optional). Total: a malformed string falls
    /// back to opaque black — theme literals are reviewed at authoring
    /// time, and the deny-set lint ratchet forbids panicking here.
    pub fn from_hex(hex: &str) -> Color {
        let hex = hex.trim_start_matches('#');
        let byte = |i: usize| -> u8 {
            hex.get(i..i + 2)
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
                .unwrap_or(0)
        };
        Color {
            r: byte(0),
            g: byte(2),
            b: byte(4),
            a: 255,
        }
    }
}

/// Font family fallback lists. An empty `heading` list inherits `body`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fonts {
    pub body: Vec<String>,
    pub heading: Vec<String>,
    pub code: Vec<String>,
}

/// Font sizes in px. `heading` is per level (H1..H6).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sizes {
    pub base: f32,
    pub heading: [f32; 6],
    pub code: f32,
    pub small: f32,
}

/// Line heights as multiples of the font size.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LineHeights {
    pub body: f32,
    pub heading: f32,
    pub code: f32,
}

/// Vertical rhythm and element metrics, all in px unless stated.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spacing {
    pub paragraph: f32,
    pub heading_top: [f32; 6],
    pub heading_bottom: [f32; 6],
    pub list_indent: f32,
    pub list_item_gap_tight: f32,
    pub list_item_gap_loose: f32,
    pub blockquote_indent: f32,
    pub blockquote_border_width: f32,
    pub code_padding: f32,
    pub code_block_radius: f32,
    pub code_inline_padding_x: f32,
    pub table_cell_padding_x: f32,
    pub table_cell_padding_y: f32,
    pub table_border_width: f32,
    pub hr_margin: f32,
    pub image_placeholder_width: f32,
    pub image_placeholder_height: f32,
    pub checkbox_size: f32,
    /// Font-size multiplier for footnote text.
    pub footnote_scale: f32,
}

/// Page-level layout tokens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutTokens {
    pub max_content_width: f32,
    pub viewport_padding: f32,
}

/// Semantic code colors (mapped from `rmark-highlight`'s StyleClass).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CodeColors {
    pub keyword: Color,
    pub string: Color,
    pub comment: Color,
    pub number: Color,
    pub function: Color,
    pub type_: Color,
    pub operator: Color,
    pub punctuation: Color,
    pub constant: Color,
    pub variable: Color,
}

/// Surface and text colors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Colors {
    pub bg: Color,
    pub text: Color,
    pub muted: Color,
    pub heading: Color,
    pub link: Color,
    pub code_text: Color,
    pub code_bg: Color,
    pub quote_border: Color,
    pub quote_text: Color,
    pub table_border: Color,
    pub table_header_bg: Color,
    pub hr: Color,
    pub selection: Color,
    pub scrollbar_thumb: Color,
    pub scrollbar_track: Color,
    pub image_placeholder_bg: Color,
    pub image_placeholder_border: Color,
    pub checkbox_border: Color,
}

/// The whole theme; hosts override any token with struct update syntax.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    pub fonts: Fonts,
    pub sizes: Sizes,
    pub line_heights: LineHeights,
    pub spacing: Spacing,
    pub layout: LayoutTokens,
    pub colors: Colors,
    pub code: CodeColors,
}
