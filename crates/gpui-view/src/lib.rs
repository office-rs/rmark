//! The gpui adapter line (Plan C): paint sink, font cache, events, view.

pub mod events;
pub mod events_surface;
pub mod font_cache;
pub mod gpui_sink;
pub mod handle;
pub mod view;

pub use events_surface::{EventQueue, MarkdownGpuiEvent, install_surface_callbacks};
pub use font_cache::{FaceInfo, FontCache, parse_face, parse_family};
pub use gpui_sink::{GpuiSink, PaintCmd, replay};
pub use handle::GpuiMarkdownHandle;
pub use view::MarkdownGpuiView;
// The image inbox types live in `rmark-component` (both native lines
// share them); re-exported so gpui hosts have one import surface.
pub use rmark_component::{ImageInbox, InboxImageLoader, MarkdownComponent, MarkdownConfig};
