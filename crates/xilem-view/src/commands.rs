//! Host → widget command queue and widget → host action queue (rword's
//! `WordCommand` / `WordWidgetAction` shape, read-only face; appendix D-7
//! puts the queue on the xilem line only — the gpui line talks to the
//! entity directly).
//!
//! The queue lives in the adapter: hosts push [`MarkdownCommand`]s from any
//! thread; the view's `rebuild` drains them into the widget
//! ([`MarkdownWidget::with_component`], Task 3). Callbacks fire
//! synchronously inside component calls, where no host state is reachable,
//! so [`install_callbacks`] parks them as [`MarkdownWidgetAction`]s in a
//! shared pending list the widget flushes at each touch point.

use rmark_component::{ImageState, LinkTarget, MarkdownComponent, OutlineItem, PointerCursor};
use std::ops::Range;
use std::sync::{Arc, Mutex};

/// A host command for the widget.
#[derive(Clone)]
pub enum MarkdownCommand {
    /// Run a closure against the component on the UI thread.
    Component(Arc<dyn Fn(&mut MarkdownComponent) + Send + Sync>),
    /// Copy the current selection to the platform clipboard.
    Copy,
    /// Copy + delete the selection (appendix E-8).
    Cut,
    /// Undo the last history group (appendix E-6).
    Undo,
    /// Redo the last undone group.
    Redo,
    /// Turn editing on/off (appendix E-2; on switches to source mode).
    SetEditable(bool),
    /// Run a structured transform against the current selection / caret
    /// (Plan E task 4). Editing-only: the payload type is editing-gated.
    #[cfg(feature = "editing")]
    Transform(rmark_component::Transform),
    /// Switch the layout mode (spec §5.4: Rendered / Source / LivePreview).
    /// The type is the component's `Mode` re-export (= `rmark_layout::Mode`)
    /// so the adapter keeps its single facade import.
    SetMode(rmark_component::Mode),
}

impl MarkdownCommand {
    pub fn component(f: impl Fn(&mut MarkdownComponent) + Send + Sync + 'static) -> Self {
        MarkdownCommand::Component(Arc::new(f))
    }
}

/// The host-side command queue. The view drains it on every rebuild.
pub type MarkdownCommandQueue = Arc<Mutex<Vec<MarkdownCommand>>>;

pub fn command_queue() -> MarkdownCommandQueue {
    Arc::new(Mutex::new(Vec::new()))
}

/// What the widget reports to the host through xilem actions. Mirrors the
/// component callbacks plus the selection echo; `PointerCursorChanged` is
/// consumed inside the widget (cursor icon) and never reaches the host.
#[derive(Debug, Clone, PartialEq)]
pub enum MarkdownWidgetAction {
    /// The document changed; payload is the new source revision.
    Changed(u64),
    OutlineChanged(Vec<OutlineItem>),
    SelectionChanged(Option<Range<usize>>),
    /// An external link was clicked — the host opens it; anchors scroll
    /// inside the component and never surface here.
    LinkClick(LinkTarget),
    ImageStateChanged {
        url: String,
        state: ImageState,
    },
    /// The progressive layout tail finished (Idle policy only).
    LayoutComplete,
    PointerCursorChanged(PointerCursor),
    /// The caret rectangle moved (viewport coordinates; `None` while
    /// hidden). Blinking never fires it.
    CaretChanged(Option<rmark_component::LayoutRect>),
    /// The formatting under the caret / across the selection changed
    /// (Plan E task 4); toolbar-style hosts toggle buttons off this.
    /// Editing-only: the payload type is editing-gated.
    #[cfg(feature = "editing")]
    FormatChanged(rmark_component::FormatState),
}

/// Wire all component callbacks into `pending`. The widget flushes
/// the list at the end of every event / focus / command touch point.
pub fn install_callbacks(
    component: &mut MarkdownComponent,
    pending: Arc<Mutex<Vec<MarkdownWidgetAction>>>,
) {
    let p = pending.clone();
    component.on_change(Box::new(move |source| {
        p.lock()
            .unwrap()
            .push(MarkdownWidgetAction::Changed(source.revision()));
    }));
    let p = pending.clone();
    component.on_outline_change(Box::new(move |items| {
        p.lock()
            .unwrap()
            .push(MarkdownWidgetAction::OutlineChanged(items.to_vec()));
    }));
    let p = pending.clone();
    component.on_selection_change(Box::new(move |sel| {
        p.lock()
            .unwrap()
            .push(MarkdownWidgetAction::SelectionChanged(sel));
    }));
    let p = pending.clone();
    component.on_link_click(Box::new(move |target| {
        p.lock()
            .unwrap()
            .push(MarkdownWidgetAction::LinkClick(target));
    }));
    let p = pending.clone();
    component.on_image_state_change(Box::new(move |url, state| {
        p.lock()
            .unwrap()
            .push(MarkdownWidgetAction::ImageStateChanged {
                url: url.to_string(),
                state: state.clone(),
            });
    }));
    let p = pending.clone();
    component.on_layout_complete(Box::new(move || {
        p.lock().unwrap().push(MarkdownWidgetAction::LayoutComplete);
    }));
    let p = pending.clone();
    component.on_pointer_cursor(Box::new(move |cursor| {
        p.lock()
            .unwrap()
            .push(MarkdownWidgetAction::PointerCursorChanged(cursor));
    }));
    let p = pending.clone();
    component.on_caret_change(Box::new(move |rect| {
        p.lock()
            .unwrap()
            .push(MarkdownWidgetAction::CaretChanged(rect));
    }));
    #[cfg(feature = "editing")]
    {
        let p = pending.clone();
        component.on_format_change(Box::new(move |state| {
            p.lock()
                .unwrap()
                .push(MarkdownWidgetAction::FormatChanged(state.clone()));
        }));
    }
}
