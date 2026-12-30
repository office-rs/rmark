//! `rmark-renderer` — layout → `imaging::record::Scene`; a pure consumer of
//! layout with the chrome (selection, scrollbar, link hover) living here
//! (spec §5.5).

pub mod blocks;
pub mod chrome;
pub mod scene;
pub mod types;

pub use scene::build_scene;
pub use types::{Chrome, PreeditChrome, ScrollbarState, Viewport};

use rmark_highlight::StyleClass;
use rmark_layout::RunStyle;
use rmark_theme::Theme;

/// The peniko color of one theme token.
pub fn theme_color(theme: &Theme, token: impl Fn(&Theme) -> rmark_theme::Color) -> peniko::Color {
    let c = token(theme);
    peniko::Color::from_rgba8(c.r, c.g, c.b, c.a)
}

fn pick(theme: &Theme, token: impl Fn(&Theme) -> rmark_theme::Color) -> peniko::Color {
    theme_color(theme, token)
}

/// The text color of one run style: inline code by class, links, headings,
/// quote text, then body text (spec §5.5's color table).
pub fn color_of(style: &RunStyle, theme: &Theme, in_quote: bool) -> peniko::Color {
    if style.code {
        if let Some(class) = style.class {
            return pick(theme, |t| code_color(t, class));
        }
        return pick(theme, |t| t.colors.code_text);
    }
    if style.link {
        return pick(theme, |t| t.colors.link);
    }
    if style.role == rmark_layout::FontRole::Heading {
        return pick(theme, |t| t.colors.heading);
    }
    if in_quote {
        return pick(theme, |t| t.colors.quote_text);
    }
    pick(theme, |t| t.colors.text)
}

/// The semantic code color for one class.
pub fn code_color(theme: &Theme, class: StyleClass) -> rmark_theme::Color {
    let c = &theme.code;
    match class {
        StyleClass::Keyword => c.keyword,
        StyleClass::String => c.string,
        StyleClass::Comment => c.comment,
        StyleClass::Number => c.number,
        StyleClass::Function => c.function,
        StyleClass::Type => c.type_,
        StyleClass::Operator => c.operator,
        StyleClass::Punctuation => c.punctuation,
        StyleClass::Constant => c.constant,
        StyleClass::Variable => c.variable,
    }
}
