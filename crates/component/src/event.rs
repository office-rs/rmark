//! Host-facing input events (target-agnostic — adapters translate their
//! platform events into these, rword's ViewEvent variant set).

pub use crate::config::Modifiers;

/// Keyboard keys the component reacts to. The editing keys (appendix E-3)
/// are not feature-gated: adapters translate platform input the same way
/// regardless of the build; the component decides what consumes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    A,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    /// A character key (no ctrl/meta/alt — the component ignores modified
    /// character keys so host shortcuts never type into the document).
    Char(char),
    Enter,
    Backspace,
    Delete,
    Tab,
    Escape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
}

/// The view events a host forwards.
#[derive(Debug, Clone, PartialEq)]
pub enum ViewEvent {
    KeyDown {
        key: Key,
        modifiers: Modifiers,
    },
    MouseDown {
        button: MouseButton,
        x: f32,
        y: f32,
        modifiers: Modifiers,
        click_count: u16,
    },
    MouseUp {
        button: MouseButton,
        x: f32,
        y: f32,
        modifiers: Modifiers,
    },
    MouseMove {
        x: f32,
        y: f32,
    },
    MouseScroll {
        delta_x: f32,
        delta_y: f32,
    },
    Resize {
        width: f32,
        height: f32,
    },
    FocusGained,
    FocusLost,
    /// IME composition update (appendix E-5/E-7): the composing text and
    /// the optional in-composition selection (UTF-16 offsets).
    ImePreedit {
        text: String,
        cursor: Option<(usize, usize)>,
    },
    /// IME commit: the final text replaces the selection (or inserts at the
    /// caret). The component inserts it exactly once.
    ImeCommit {
        text: String,
    },
    /// Paste (appendix E-8 + G-4): the plain-text flavor plus the optional
    /// `text/html` flavor. When the latter converts to markdown that is
    /// non-empty and differs from the plain text, the component inserts
    /// that (feature `html-paste`); line endings are normalized to the
    /// document's dominant style either way. The field exists regardless
    /// of features so callers build the same event shape everywhere.
    Paste {
        text: String,
        html: Option<String>,
    },
}

/// Where a clicked link goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkTarget {
    /// An external URL — the host opens it.
    Url(String),
    /// An in-document anchor — the component scrolls.
    Anchor(String),
    /// A footnote reference — the component scrolls to the definition.
    Footnote(usize),
}

/// A hit: the source offset, the block index, and a resolved link target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub source_offset: usize,
    pub block: usize,
    pub link: Option<LinkTarget>,
}
