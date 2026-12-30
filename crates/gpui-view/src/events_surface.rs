//! Kernel-callback surface for the gpui line (rword's `events_surface.rs`
//! shape): the callbacks fire synchronously inside component calls with no
//! gpui context, so they push into a shared [`EventQueue`];
//! `MarkdownElement::paint` drains it into `cx.emit` at the start of every
//! frame so subscribed hosts see state changes before the frame's UI.

use rmark_component::{ImageState, LinkTarget, MarkdownComponent, OutlineItem, PointerCursor};
use std::ops::Range;
use std::sync::{Arc, Mutex};

/// The host-facing event set (mirrors the xilem line's
/// `MarkdownWidgetAction` variant for variant).
#[derive(Debug, Clone, PartialEq)]
pub enum MarkdownGpuiEvent {
    /// The document changed; payload is the new source revision.
    Changed(u64),
    OutlineChanged(Vec<OutlineItem>),
    SelectionChanged(Option<Range<usize>>),
    /// An external link was clicked — the host opens it.
    LinkClick(LinkTarget),
    ImageStateChanged {
        url: String,
        state: ImageState,
    },
    /// The progressive layout tail finished.
    LayoutComplete,
    /// The pointer cursor changed (hover link etc.).
    PointerCursorChanged(PointerCursor),
    /// The caret rectangle moved (viewport coordinates; `None` while
    /// hidden). Blinking never fires it.
    CaretChanged(Option<rmark_component::LayoutRect>),
}

/// The shared callback → paint drain queue.
#[derive(Default)]
pub struct EventQueue {
    events: Mutex<Vec<MarkdownGpuiEvent>>,
}

impl EventQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&self, event: MarkdownGpuiEvent) {
        // A poisoned lock still holds a valid queue — recover and carry on
        // (ratchet: no unwrap in kernel-adjacent test support either).
        self.events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(event);
    }

    pub fn drain(&self) -> Vec<MarkdownGpuiEvent> {
        std::mem::take(
            &mut *self
                .events
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }
}

/// Wire the seven component callbacks into `queue`.
pub fn install_surface_callbacks(component: &mut MarkdownComponent, queue: Arc<EventQueue>) {
    component.on_change({
        let queue = queue.clone();
        Box::new(move |source| {
            queue.push(MarkdownGpuiEvent::Changed(source.revision()));
        })
    });
    component.on_outline_change({
        let queue = queue.clone();
        Box::new(move |items| {
            queue.push(MarkdownGpuiEvent::OutlineChanged(items.to_vec()));
        })
    });
    component.on_selection_change({
        let queue = queue.clone();
        Box::new(move |sel| queue.push(MarkdownGpuiEvent::SelectionChanged(sel)))
    });
    component.on_link_click({
        let queue = queue.clone();
        Box::new(move |target| queue.push(MarkdownGpuiEvent::LinkClick(target)))
    });
    component.on_image_state_change({
        let queue = queue.clone();
        Box::new(move |url, state: &ImageState| {
            queue.push(MarkdownGpuiEvent::ImageStateChanged {
                url: url.to_string(),
                state: state.clone(),
            });
        })
    });
    component.on_layout_complete({
        let queue = queue.clone();
        Box::new(move || queue.push(MarkdownGpuiEvent::LayoutComplete))
    });
    component.on_pointer_cursor({
        let queue = queue.clone();
        Box::new(move |cursor: PointerCursor| {
            queue.push(MarkdownGpuiEvent::PointerCursorChanged(cursor));
        })
    });
    component.on_caret_change({
        let queue = queue.clone();
        Box::new(move |rect| queue.push(MarkdownGpuiEvent::CaretChanged(rect)))
    });
}
