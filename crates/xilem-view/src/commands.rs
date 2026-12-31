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
use xilem::core::{RawProxy, SendMessage, ViewId};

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

/// A host-side wake hub (appendix G-1). The `markdown()` view fills it
/// with a sender at build time; the host (and its background threads —
/// the file watcher's poll thread, the autosave heartbeat) calls
/// [`WakeHub::wake`] to request an app-logic rerun from any thread. The
/// hub is empty until the first view build and turns inert once the
/// event loop is gone (`wake` just reports false).
#[derive(Clone, Default)]
pub struct WakeHub(Arc<Mutex<Option<WakeSender>>>);

impl WakeHub {
    /// An empty hub; filled by the view's `build`.
    pub fn new() -> Self {
        WakeHub(Arc::new(Mutex::new(None)))
    }

    /// Ask for an app-logic rerun. False when the hub is not yet filled
    /// (before the first build) or the event loop has exited.
    pub fn wake(&self) -> bool {
        let guard = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match &*guard {
            Some(sender) => sender.send(),
            None => false,
        }
    }

    /// Install the sender (view `build` time): `proxy` plus the view's
    /// own id path, so a wake lands back on this view's `message`.
    pub(crate) fn install(&self, proxy: Arc<dyn RawProxy>, path: Arc<[ViewId]>) {
        let mut guard = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Some(WakeSender { proxy, path });
    }

    /// Hub identity by pointer (the view's rebuild diff).
    pub(crate) fn same_as(&self, other: &WakeHub) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// The installed end of a [`WakeHub`]: a proxy plus the view's id path.
struct WakeSender {
    proxy: Arc<dyn RawProxy>,
    path: Arc<[ViewId]>,
}

impl WakeSender {
    fn send(&self) -> bool {
        self.proxy
            .send_message(
                self.path.clone(),
                SendMessage::new(MarkdownWidgetAction::Wake),
            )
            .is_ok()
    }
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
    /// A host-requested rerun of the app logic (appendix G-1): the file
    /// watcher fired or the autosave heartbeat ticked while the loop was
    /// idle. Carries no payload — the host reads its own mirrors when the
    /// logic reruns. Sent from background threads through a [`WakeHub`].
    Wake,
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
