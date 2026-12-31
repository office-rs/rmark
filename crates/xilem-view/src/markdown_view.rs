//! Xilem `View` wrapping [`MarkdownWidget`].
//!
//! `markdown(queue)` embeds a markdown widget in a xilem view tree and
//! exposes the component's callback surface as chainable handlers:
//!
//! ```ignore
//! markdown(state.commands.clone())
//!     .on_change(|state, revision| state.mark_dirty(revision))
//!     .on_link_click(|state, target| state.open(target))
//! ```
//!
//! Host→widget imperative access (toolbar buttons, file loads) goes
//! through the shared [`MarkdownCommandQueue`]: push closures
//! (`MarkdownCommand::component`) or `MarkdownCommand::Copy` from event
//! handlers, and every rebuild — which always follows an
//! [`MessageResult::Action`] rerun — drains them into
//! [`MarkdownWidget::with_component`].
//!
//! The `Action` type parameter is fixed to `()`: any handled callback
//! yields `MessageResult::Action(())`, rerunning the app logic (status
//! bar refresh, command drain).

use std::marker::PhantomData;
use std::ops::Range;
use std::path::PathBuf;

use rmark_component::{ImageState, LinkTarget, MarkdownConfig, Mode, OutlineItem};
use xilem::core::{MessageCtx, MessageResult, Mut, View, ViewMarker, ViewPathTracker};
use xilem::{Pod, ViewCtx};

use crate::commands::{MarkdownCommand, MarkdownCommandQueue, MarkdownWidgetAction, WakeHub};
use crate::markdown_widget::MarkdownWidget;

/// A callback handler: receives the app state and the event payload.
type Handler<State, Payload> = Box<dyn Fn(&mut State, Payload) + Send + Sync>;

/// Hub identity by pointer: a host keeps its hub for the app's lifetime,
/// so this only reacts to a genuinely new hub.
fn wake_hub_same(a: &Option<WakeHub>, b: &Option<WakeHub>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.same_as(b),
        _ => false,
    }
}

/// The xilem view for a markdown widget. Create with [`markdown`] or
/// [`markdown_with_config`].
#[must_use = "View values do nothing unless provided to Xilem."]
pub struct MarkdownView<State> {
    queue: MarkdownCommandQueue,
    config: MarkdownConfig,
    image_base: Option<PathBuf>,
    mode: Option<Mode>,
    /// The host's wake hub; `build` installs the sender that lets the
    /// host's background threads rerun the app logic (appendix G-1).
    wake_hub: Option<WakeHub>,
    on_change: Option<Handler<State, u64>>,
    on_outline_change: Option<Handler<State, Vec<OutlineItem>>>,
    on_selection_change: Option<Handler<State, Option<Range<usize>>>>,
    on_link_click: Option<Handler<State, LinkTarget>>,
    on_image_state_change: Option<Handler<State, (String, ImageState)>>,
    on_layout_complete: Option<Handler<State, ()>>,
    on_caret_change: Option<Handler<State, Option<rmark_component::LayoutRect>>>,
    #[cfg(feature = "editing")]
    on_format_change: Option<Handler<State, rmark_component::FormatState>>,
    phantom: PhantomData<fn() -> State>,
}

/// Embed a markdown view with the default configuration.
pub fn markdown<State: 'static>(queue: MarkdownCommandQueue) -> MarkdownView<State> {
    markdown_with_config(queue, MarkdownConfig::default())
}

/// Embed a markdown view with an explicit configuration.
pub fn markdown_with_config<State: 'static>(
    queue: MarkdownCommandQueue,
    config: MarkdownConfig,
) -> MarkdownView<State> {
    MarkdownView {
        queue,
        config,
        image_base: None,
        mode: None,
        wake_hub: None,
        on_change: None,
        on_outline_change: None,
        on_selection_change: None,
        on_link_click: None,
        on_image_state_change: None,
        on_layout_complete: None,
        on_caret_change: None,
        #[cfg(feature = "editing")]
        on_format_change: None,
        phantom: PhantomData,
    }
}

impl<State: 'static> MarkdownView<State> {
    /// Document changed; payload is the new source revision.
    pub fn on_change(mut self, f: impl Fn(&mut State, u64) + Send + Sync + 'static) -> Self {
        self.on_change = Some(Box::new(f));
        self
    }

    /// The heading outline was rebuilt.
    pub fn on_outline_change(
        mut self,
        f: impl Fn(&mut State, Vec<OutlineItem>) + Send + Sync + 'static,
    ) -> Self {
        self.on_outline_change = Some(Box::new(f));
        self
    }

    /// The selection moved (or collapsed to none).
    pub fn on_selection_change(
        mut self,
        f: impl Fn(&mut State, Option<Range<usize>>) + Send + Sync + 'static,
    ) -> Self {
        self.on_selection_change = Some(Box::new(f));
        self
    }

    /// An external link was clicked — the host opens it.
    pub fn on_link_click(
        mut self,
        f: impl Fn(&mut State, LinkTarget) + Send + Sync + 'static,
    ) -> Self {
        self.on_link_click = Some(Box::new(f));
        self
    }

    /// An image url changed state (Pending/Ready/Failed).
    pub fn on_image_state_change(
        mut self,
        f: impl Fn(&mut State, (String, ImageState)) + Send + Sync + 'static,
    ) -> Self {
        self.on_image_state_change = Some(Box::new(f));
        self
    }

    /// The progressive layout tail finished.
    pub fn on_layout_complete(mut self, f: impl Fn(&mut State) + Send + Sync + 'static) -> Self {
        self.on_layout_complete = Some(Box::new(move |state, (): ()| f(state)));
        self
    }

    /// The caret rectangle moved (viewport coordinates; `None` while
    /// hidden). Blinking never fires it.
    pub fn on_caret_change(
        mut self,
        f: impl Fn(&mut State, Option<rmark_component::LayoutRect>) + Send + Sync + 'static,
    ) -> Self {
        self.on_caret_change = Some(Box::new(f));
        self
    }

    /// Base directory for relative image urls (typically the opened
    /// document's parent). Applied on the next rebuild when it differs
    /// from the previous value.
    pub fn image_base(mut self, base: PathBuf) -> Self {
        self.image_base = Some(base);
        self
    }

    /// Layout mode switch (Rendered / Source / LivePreview, spec §5.4).
    /// Applied on the next rebuild when it differs from the previous
    /// value — like [`Self::image_base`], it goes through the widget's
    /// command face so the flush relays the relayout.
    pub fn set_mode(mut self, mode: Mode) -> Self {
        self.mode = Some(mode);
        self
    }

    /// Register the host's wake hub: at build time the view installs a
    /// sender, so [`WakeHub::wake`] from any thread reruns the app logic
    /// (file watcher, autosave heartbeat — appendix G-1).
    pub fn wake_hub(mut self, hub: WakeHub) -> Self {
        self.wake_hub = Some(hub);
        self
    }

    /// The formatting under the caret / across the selection changed
    /// (Plan E task 4); toolbar-style hosts toggle buttons off this.
    #[cfg(feature = "editing")]
    pub fn on_format_change(
        mut self,
        f: impl Fn(&mut State, rmark_component::FormatState) + Send + Sync + 'static,
    ) -> Self {
        self.on_format_change = Some(Box::new(f));
        self
    }
}

impl<State: 'static> ViewMarker for MarkdownView<State> {}

impl<State: 'static> View<State, (), ViewCtx> for MarkdownView<State> {
    type Element = Pod<MarkdownWidget>;
    type ViewState = ();

    fn build(&self, ctx: &mut ViewCtx, _state: &mut State) -> (Self::Element, Self::ViewState) {
        let widget = MarkdownWidget::new(self.config.clone());
        if let Some(hub) = &self.wake_hub {
            hub.install(ctx.proxy(), ctx.view_path().to_vec().into());
        }
        (ctx.with_action_widget(|ctx| ctx.create_pod(widget)), ())
    }

    fn rebuild(
        &self,
        prev: &Self,
        (): &mut Self::ViewState,
        ctx: &mut ViewCtx,
        mut element: Mut<'_, Self::Element>,
        _state: &mut State,
    ) {
        // Drain host commands queued since the last rerun. This is the
        // second half of the host→widget channel: every handler that
        // pushed a command also returned Action(()) (directly or through a
        // sibling view), which triggered this rebuild.
        let commands: Vec<_> = std::mem::take(&mut *self.queue.lock().unwrap());
        for command in commands {
            MarkdownWidget::with_component(&mut element, &command);
        }
        if self.image_base != prev.image_base {
            if let Some(base) = &self.image_base {
                MarkdownWidget::set_image_base(&mut element, base.clone());
            }
        }
        // Mode switch rides the command face too (task 8): the flush in
        // `with_component` relays the relayout, mirroring `image_base`.
        if self.mode != prev.mode {
            if let Some(mode) = self.mode {
                MarkdownWidget::with_component(&mut element, &MarkdownCommand::SetMode(mode));
            }
        }
        // A new hub (host created a fresh one) gets its sender installed
        // on this rebuild.
        if !wake_hub_same(&self.wake_hub, &prev.wake_hub) {
            if let Some(hub) = &self.wake_hub {
                hub.install(ctx.proxy(), ctx.view_path().to_vec().into());
            }
        }
    }

    fn teardown(&self, (): &mut Self::ViewState, _: &mut ViewCtx, _: Mut<'_, Self::Element>) {}

    fn message(
        &self,
        (): &mut Self::ViewState,
        message: &mut MessageCtx,
        _element: Mut<'_, Self::Element>,
        app_state: &mut State,
    ) -> MessageResult<()> {
        debug_assert!(
            message.remaining_path().is_empty(),
            "id path should be empty in MarkdownView::message"
        );
        // take_message returns the type-erased action box.
        let Some(action) = message.take_message::<MarkdownWidgetAction>() else {
            return MessageResult::Stale;
        };
        let mut handled = false;
        match *action {
            MarkdownWidgetAction::Changed(revision) => {
                if let Some(f) = &self.on_change {
                    f(app_state, revision);
                    handled = true;
                }
            }
            MarkdownWidgetAction::OutlineChanged(items) => {
                if let Some(f) = &self.on_outline_change {
                    f(app_state, items);
                    handled = true;
                }
            }
            MarkdownWidgetAction::SelectionChanged(sel) => {
                if let Some(f) = &self.on_selection_change {
                    f(app_state, sel);
                    handled = true;
                }
            }
            MarkdownWidgetAction::LinkClick(target) => {
                if let Some(f) = &self.on_link_click {
                    f(app_state, target);
                    handled = true;
                }
            }
            MarkdownWidgetAction::ImageStateChanged { url, state } => {
                if let Some(f) = &self.on_image_state_change {
                    f(app_state, (url, state));
                    handled = true;
                }
            }
            MarkdownWidgetAction::LayoutComplete => {
                if let Some(f) = &self.on_layout_complete {
                    f(app_state, ());
                    handled = true;
                }
            }
            MarkdownWidgetAction::CaretChanged(rect) => {
                if let Some(f) = &self.on_caret_change {
                    f(app_state, rect);
                    handled = true;
                }
            }
            #[cfg(feature = "editing")]
            MarkdownWidgetAction::FormatChanged(state) => {
                if let Some(f) = &self.on_format_change {
                    f(app_state, state);
                    handled = true;
                }
            }
            // A background wake (file watcher, autosave heartbeat): no
            // handler of its own — the rerun itself is the payload.
            MarkdownWidgetAction::Wake => {
                handled = true;
            }
            // Consumed internally by the widget's drain; never submitted.
            // Handled defensively in case of a stale queue.
            MarkdownWidgetAction::PointerCursorChanged(_) => {}
        }
        if handled {
            MessageResult::Action(())
        } else {
            MessageResult::Nop
        }
    }
}
