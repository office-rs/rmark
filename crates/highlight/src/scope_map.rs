//! Scope → semantic class mapping: the first matching prefix wins, in the
//! order that keeps specific scopes (`keyword.operator`) ahead of general
//! ones (`keyword`).

use crate::StyleClass;

/// Map a syntect scope selector to a semantic class.
pub(crate) fn class_for(scope: &str) -> Option<StyleClass> {
    const PREFIXES: &[(&str, StyleClass)] = &[
        ("constant.numeric", StyleClass::Number),
        ("string", StyleClass::String),
        ("comment", StyleClass::Comment),
        ("keyword.operator", StyleClass::Operator),
        ("keyword", StyleClass::Keyword),
        // syntect's Rust syntax classes `fn`/`let` as storage.type.*; GitHub
        // paints them as keywords, so storage.type lands in Keyword, not
        // Type (real type names come through entity/support.type below).
        ("storage.type", StyleClass::Keyword),
        ("entity.name.function", StyleClass::Function),
        ("support.function", StyleClass::Function),
        ("meta.function-call", StyleClass::Function),
        ("entity.name.type", StyleClass::Type),
        ("support.type", StyleClass::Type),
        ("entity.name.class", StyleClass::Type),
        ("punctuation", StyleClass::Punctuation),
        ("constant", StyleClass::Constant),
        ("variable", StyleClass::Variable),
    ];
    PREFIXES
        .iter()
        .find(|(prefix, _)| scope.starts_with(prefix))
        .map(|(_, class)| *class)
}
