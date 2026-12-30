//! Image delivery: the host loader trait and the decode path for provided
//! bytes (spec §5.8 — bitmaps only; the host owns the network/filesystem),
//! plus the shared response inbox both native adapter lines use
//! (appendix D-6).

use std::ops::Range;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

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

/// The shared image response inbox (appendix D-6): the loader's `request`
/// runs inside `component.render()`, where no `&mut component` exists, so
/// it pushes `(url, bytes)` here and the widget / element drains it via
/// `provide_image` right after the render.
pub type ImageInbox = Arc<Mutex<Vec<(String, Result<Vec<u8>, String>)>>>;

/// The native lines' file loader: reads the url synchronously, relative to
/// the base directory the host sets (or as-is when no base is set), and
/// pushes the bytes into the shared inbox. `set_base` works through the
/// `Arc<Mutex<..>>` so the host can point the loader at the opened file's
/// directory after the view was built.
#[derive(Clone, Default)]
pub struct InboxImageLoader {
    pub base: Arc<Mutex<Option<PathBuf>>>,
    pub inbox: ImageInbox,
}

impl InboxImageLoader {
    pub fn new(inbox: ImageInbox) -> Self {
        InboxImageLoader {
            base: Arc::new(Mutex::new(None)),
            inbox,
        }
    }

    pub fn set_base(&self, base: PathBuf) {
        // A poisoned lock still holds a valid value — recover and carry on
        // (the inbox is best-effort transport).
        *self.base.lock().unwrap_or_else(PoisonError::into_inner) = Some(base);
    }
}

impl ImageLoader for InboxImageLoader {
    fn request(&self, url: &str) {
        let path = match self.base.lock().unwrap_or_else(PoisonError::into_inner).clone() {
            Some(base) => base.join(url),
            None => PathBuf::from(url),
        };
        let result = std::fs::read(&path).map_err(|e| e.to_string());
        self.inbox
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((url.to_string(), result));
    }
}
