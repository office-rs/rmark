//! `rmark-highlight` — `(lang, code) -> Vec<Span{range, StyleClass}>`;
//! semantic style spans with the syntect/two-face weight behind the
//! `syntax-highlighting` feature (spec §5.7).

mod scope_map;

#[cfg(feature = "syntax-highlighting")]
mod syntect_impl;

/// The semantic classes a code span can carry; `rmark-theme`'s
/// `CodeColors` keys on these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StyleClass {
    Keyword,
    String,
    Comment,
    Number,
    Function,
    Type,
    Operator,
    Punctuation,
    Constant,
    Variable,
}

/// One highlighted stretch of the code (byte range into the code string).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub range: std::ops::Range<usize>,
    pub class: StyleClass,
}

/// Highlight `code` written in `lang`. Feature off or language unknown →
/// no spans (the caller renders plain code text).
pub fn highlight(lang: Option<&str>, code: &str) -> Vec<Span> {
    #[cfg(feature = "syntax-highlighting")]
    {
        syntect_impl::highlight(lang, code)
    }
    #[cfg(not(feature = "syntax-highlighting"))]
    {
        let _ = (lang, code);
        Vec::new()
    }
}
