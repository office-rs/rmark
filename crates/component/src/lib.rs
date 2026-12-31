//! `rmark-component` — `MarkdownComponent`, the self-contained read-only
//! markdown facade hosts integrate with (spec §5.6); editing is a phase-2
//! feature behind `editing`.

pub mod callbacks;
pub mod cfhtml;
pub mod clipboard_html;
pub mod config;
#[cfg(feature = "editing")]
mod editing;
pub mod event;
pub mod images;
mod input;
pub mod markdown_component;
pub mod render_target;
#[cfg(feature = "editing")]
mod rendered_edit;
pub mod selection;
#[cfg(feature = "editing")]
mod transform;

pub use callbacks::{OutlineItem, PointerCursor};
pub use cfhtml::{strip_cfhtml, wrap_cfhtml};
pub use clipboard_html::read_html_format;
pub use config::{Duration, FrameNeed, Instant, MarkdownConfig, Modifiers, Progressive};
#[cfg(feature = "editing")]
pub use editing::ReloadOutcome;
pub use event::{Hit, Key, LinkTarget, MouseButton, ViewEvent};
pub use images::{ImageInbox, ImageLoader, ImageState, InboxImageLoader};
pub use markdown_component::MarkdownComponent;
pub use render_target::RenderTarget;
#[cfg(feature = "editing")]
pub use rmark_editor::TextEdit;
#[cfg(feature = "editing")]
pub use transform::{FormatState, ListKindState, Transform};

#[cfg(feature = "editing")]
pub use callbacks::OnFormatChangeCallback;

#[cfg(test)]
#[path = "cfhtml_tests.rs"]
mod cfhtml_tests;

#[cfg(test)]
#[path = "images_tests.rs"]
mod images_tests;

// Re-exports the facade's public geometry/mode types (the plan's §5.6
// surface names them without a layout path).
pub use rmark_layout::{Mode, Rect as LayoutRect};
pub use rmark_renderer::Viewport;
