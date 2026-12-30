//! Host callbacks. Native closures are `Send` (the host may drive the
//! component off its main thread); wasm closures are not (`Send` is
//! impossible there) — two bound modules under `#[cfg(target_arch)]`,
//! rword's callbacks.rs pattern.

#[cfg(feature = "editing")]
use crate::transform::FormatState;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod cb_bound {
    #[cfg(feature = "editing")]
    use super::FormatState;
    use super::{OutlineItem, PointerCursor};
    use crate::event::LinkTarget;
    use crate::images::ImageState;
    use rmark_doc::Source;
    use rmark_layout::Rect;
    use std::ops::Range;

    pub type OnChangeCallback = Box<dyn Fn(&Source) + Send>;
    pub type OnOutlineChangeCallback = Box<dyn Fn(&[OutlineItem]) + Send>;
    pub type OnSelectionChangeCallback = Box<dyn Fn(Option<Range<usize>>) + Send>;
    pub type OnLinkClickCallback = Box<dyn Fn(LinkTarget) + Send>;
    pub type OnImageStateChangeCallback = Box<dyn Fn(&str, &ImageState) + Send>;
    pub type OnLayoutCompleteCallback = Box<dyn Fn() + Send>;
    pub type OnPointerCursorCallback = Box<dyn Fn(PointerCursor) + Send>;
    /// Caret rectangle in viewport coordinates (CSS/logical px). Blinking
    /// never fires it; scrolling is reported through the per-frame reposition
    /// path, not this callback.
    pub type OnCaretChangeCallback = Box<dyn Fn(Option<Rect>) + Send>;
    /// The formatting under the caret / selection (editing feature).
    #[cfg(feature = "editing")]
    pub type OnFormatChangeCallback = Box<dyn Fn(&FormatState) + Send>;
}

#[cfg(target_arch = "wasm32")]
pub(crate) mod cb_bound {
    #[cfg(feature = "editing")]
    use super::FormatState;
    use super::{OutlineItem, PointerCursor};
    use crate::event::LinkTarget;
    use crate::images::ImageState;
    use rmark_doc::Source;
    use rmark_layout::Rect;
    use std::ops::Range;

    pub type OnChangeCallback = Box<dyn Fn(&Source)>;
    pub type OnOutlineChangeCallback = Box<dyn Fn(&[OutlineItem])>;
    pub type OnSelectionChangeCallback = Box<dyn Fn(Option<Range<usize>>)>;
    pub type OnLinkClickCallback = Box<dyn Fn(LinkTarget)>;
    pub type OnImageStateChangeCallback = Box<dyn Fn(&str, &ImageState)>;
    pub type OnLayoutCompleteCallback = Box<dyn Fn()>;
    pub type OnPointerCursorCallback = Box<dyn Fn(PointerCursor)>;
    /// Caret rectangle in viewport coordinates (CSS/logical px). Blinking
    /// never fires it; scrolling is reported through the per-frame reposition
    /// path, not this callback.
    pub type OnCaretChangeCallback = Box<dyn Fn(Option<Rect>)>;
    /// The formatting under the caret / selection (editing feature).
    #[cfg(feature = "editing")]
    pub type OnFormatChangeCallback = Box<dyn Fn(&FormatState)>;
}

pub use cb_bound::*;

/// One outline entry of the rendered document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineItem {
    pub level: u8,
    pub id: String,
    pub text: String,
    pub source_offset: usize,
}

/// The pointer cursor the host should show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerCursor {
    Default,
    Text,
    Pointer,
}
