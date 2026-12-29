//! Host-facing input events (target-agnostic — adapters translate their
//! platform events into these, rword's ViewEvent variant set).

pub use crate::config::Modifiers;


/// Keyboard keys the component reacts to.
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
