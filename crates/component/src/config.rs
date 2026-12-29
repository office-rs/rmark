//! Component configuration and the frame-need clock.

use rmark_layout::LayoutOptions;
use rmark_layout::Mode;
use rmark_parser::ParseOptions;
use rmark_theme::Theme;

/// Modifier keys on an input event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// Progressive layout policy: `Off` lays everything in `render`;
/// `Idle` lays the viewport first and steps the tail on later frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Progressive {
    #[default]
    Off,
    Idle,
}

/// The component's configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkdownConfig {
    pub viewport_width: f32,
    pub viewport_height: f32,
    pub scale_factor: f32,
    pub theme: Theme,
    pub mode: Mode,
    pub parse_options: ParseOptions,
    pub layout: LayoutOptions,
    pub progressive: Progressive,
}

impl Default for MarkdownConfig {
    fn default() -> Self {
        MarkdownConfig {
            viewport_width: 800.0,
            viewport_height: 600.0,
            scale_factor: 1.0,
            theme: Theme::light(),
            mode: Mode::Rendered,
            parse_options: ParseOptions::default(),
            layout: LayoutOptions::default(),
            progressive: Progressive::Off,
        }
    }
}

/// The duration type for `FrameNeed::At`: std native, web-time on wasm.
#[cfg(not(target_arch = "wasm32"))]
pub type Instant = std::time::Instant;
#[cfg(target_arch = "wasm32")]
pub type Instant = web_time::Instant;

#[cfg(not(target_arch = "wasm32"))]
pub type Duration = std::time::Duration;
#[cfg(target_arch = "wasm32")]
pub type Duration = web_time::Duration;

/// What the host should do next frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameNeed {
    /// Paint/layout now.
    Now,
    /// Continue the pending tail as soon as the host is idle.
    At(Duration),
    /// Nothing to do.
    None,
}
