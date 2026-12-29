//! Image delivery: the host loader trait and the decode path for provided
//! bytes (spec §5.8 — bitmaps only; the host owns the network/filesystem).

use std::ops::Range;

/// The state of one image url in the component's store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageState {
    Pending,
    Ready,
    Failed(String),
}

/// The selection type shared with phase-2 editing: source byte offsets.
pub type Selection = Range<usize>;

/// The host's asynchronous image loader: the component asks, the host
/// answers later through `MarkdownComponent::provide_image`.
pub trait ImageLoader: Send + Sync {
    fn request(&self, url: &str);
}
