//! `rmark-theme` — flat theme tokens (pure serde data, no syntect), with
//! semantic code colors and default light/dark sets (spec §5.1 layer 1).

mod defaults;
mod tokens;

pub use defaults::{dark, light};
pub use tokens::{
    CodeColors, Color, Colors, Fonts, LayoutTokens, LineHeights, Sizes, Spacing, Theme,
};

impl Theme {
    /// GitHub Primer light.
    pub fn light() -> Self {
        light()
    }

    /// GitHub Primer dark.
    pub fn dark() -> Self {
        dark()
    }
}
