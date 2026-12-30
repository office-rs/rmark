//! The gpui adapter line (Plan C): paint sink, font cache, events, view.

pub mod events;
pub mod events_surface;
pub mod font_cache;
pub mod gpui_sink;
pub mod handle;
pub mod ime;
pub mod view;

pub use events_surface::{install_surface_callbacks, EventQueue, MarkdownGpuiEvent};
pub use font_cache::{parse_face, parse_family, FaceInfo, FontCache};
pub use gpui_sink::{replay, GpuiSink, PaintCmd};
pub use handle::GpuiMarkdownHandle;
pub use ime::{ImeBridge, UnmarkOutcome};
pub use view::MarkdownGpuiView;
// The image inbox types live in `rmark-component` (both native lines
// share them); re-exported so gpui hosts have one import surface.
pub use rmark_component::{ImageInbox, InboxImageLoader, MarkdownComponent, MarkdownConfig};
