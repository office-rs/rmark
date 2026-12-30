//! `MarkdownGpuiView`: the gpui Entity/Element hosting a
//! `MarkdownComponent` (appendix D-1/D-4/D-5/D-6).
//!
//! Shape mirrors the xilem widget's contract on gpui's terms:
//! - `MarkdownElement::prepaint` pushes the element size into the kernel
//!   as the viewport (zero-size guarded); `paint` records the component's
//!   Scene IR through [`GpuiSink`] and replays the commands into the
//!   window.
//! - Input arrives as div listeners translated by [`crate::events`];
//!   ctrl+wheel (the platform zoom gesture) resolves to nothing.
//! - The frame loop is on demand: `paint` requests the next animation
//!   frame only while `needs_frame()` reports work (appendix D-1) — an
//!   idle view never keeps the compositor busy.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use gpui::{
    App, Bounds, Context, Element, ElementId, Entity, FocusHandle, Focusable, GlobalElementId,
    InspectorElementId, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Style, Window, div, prelude::*, relative, size,
};
use imaging::record;
use rmark_component::{
    FrameNeed, ImageInbox, InboxImageLoader, MarkdownComponent, MarkdownConfig, MouseButton as
    KernelMouseButton, RenderTarget, ViewEvent,
};

use crate::events::{self, ScrollOutcome};
use crate::events_surface::{EventQueue, MarkdownGpuiEvent, install_surface_callbacks};
use crate::font_cache::FontCache;
use crate::gpui_sink::{GpuiSink, replay};

/// The host-facing read-only markdown view. Construct via
/// [`MarkdownGpuiView::new`] inside `cx.new`, then drive it like any gpui
/// entity (or through a [`crate::handle::GpuiMarkdownHandle`]).
pub struct MarkdownGpuiView {
    pub component: MarkdownComponent,
    pub focus_handle: FocusHandle,
    /// Interior-mutability cache: replay needs `(&mut Window, &mut cache)`
    /// at once, which entity-update scoping cannot express.
    pub(crate) fonts: RefCell<FontCache>,
    /// Kernel-callback event queue, drained into cx.emit at paint start.
    pub(crate) events: Arc<EventQueue>,
    /// Last laid-out element size — change detection for the viewport.
    pub(crate) last_size: Cell<(f32, f32)>,
    /// Element origin in WINDOW coordinates (updated each paint) — used
    /// to translate incoming mouse events from window coords to the
    /// kernel's viewport coords (the inverse of the paint offset).
    pub(crate) element_origin: Cell<(f32, f32)>,
    /// Last mouse position (feed for out-of-bounds synthetic MouseUp).
    pub(crate) last_mouse: Cell<(f32, f32)>,
    /// Previous effective focus — change detection only.
    pub(crate) had_focus: Cell<bool>,
    /// Image base directory, shared with the component's loader
    /// (appendix D-6) so the host can repoint it after construction.
    image_base: Arc<Mutex<Option<PathBuf>>>,
    /// The shared response inbox drained after each `render()`.
    inbox: ImageInbox,
}

impl MarkdownGpuiView {
    pub fn new(config: MarkdownConfig, cx: &mut Context<Self>) -> Self {
        let mut component = MarkdownComponent::new_native(config);
        let events = Arc::new(EventQueue::new());
        install_surface_callbacks(&mut component, events.clone());

        let inbox: ImageInbox = Arc::new(Mutex::new(Vec::new()));
        let image_base: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));
        component.set_image_loader(Arc::new(InboxImageLoader {
            base: Arc::clone(&image_base),
            inbox: Arc::clone(&inbox),
        }));

        Self {
            component,
            focus_handle: cx.focus_handle(),
            fonts: RefCell::new(FontCache::new()),
            events,
            last_size: Cell::new((0.0, 0.0)),
            element_origin: Cell::new((0.0, 0.0)),
            last_mouse: Cell::new((0.0, 0.0)),
            had_focus: Cell::new(false),
            image_base,
            inbox,
        }
    }

    /// Point the shared image loader at a new base directory (typically
    /// the opened document's parent).
    ///
    /// Constraint (same on both native lines): the kernel asks each url
    /// exactly once and a failed read is final — set the base BEFORE
    /// loading the document; a base set after images failed does not
    /// resurrect them (no kernel reset API in phase 1).
    pub fn set_image_base(&mut self, base: PathBuf) {
        *self
            .image_base
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(base);
    }

    /// Load a document and request a repaint.
    pub fn load_source(&mut self, text: &str, cx: &mut Context<Self>) {
        self.component.load_source(text);
        cx.notify();
    }

    /// Translate a window-space mouse position into the kernel's
    /// viewport space (subtract the element origin — the inverse of the
    /// paint-time offset).
    fn to_viewport(&self, pos: gpui::Point<Pixels>) -> (f32, f32) {
        let (ox, oy) = self.element_origin.get();
        (f32::from(pos.x) - ox, f32::from(pos.y) - oy)
    }

    /// Feed one translated platform event to the kernel and repaint.
    pub fn handle_view_event(&mut self, event: ViewEvent, cx: &mut Context<Self>) {
        self.component.handle_event(&event);
        cx.notify();
    }

    /// Copy the selection as plain text to the platform clipboard
    /// (appendix D-5: text-only in phase 1). Returns false when the
    /// selection is empty.
    pub fn copy_selection(&mut self, cx: &mut Context<Self>) -> bool {
        let text = self.component.selected_text();
        if text.is_empty() {
            return false;
        }
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        cx.notify();
        true
    }

    /// Drain the image inbox (responses queued by the previous render) —
    /// the element calls this right after recording, and the next frame
    /// lays with the images (appendix D-6).
    pub(crate) fn drain_image_inbox(&mut self) {
        let responses = std::mem::take(
            &mut *self
                .inbox
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        for (url, result) in responses {
            self.component.provide_image(&url, result);
        }
    }
}

impl gpui::EventEmitter<MarkdownGpuiEvent> for MarkdownGpuiView {}

impl Focusable for MarkdownGpuiView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl gpui::Render for MarkdownGpuiView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        div()
            .id("rmark-view")
            .size_full()
            .track_focus(&self.focus_handle)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    // Click-to-focus, then translate window px → viewport px.
                    window.focus(&this.focus_handle, cx);
                    let (x, y) = this.to_viewport(event.position);
                    this.handle_view_event(events::mouse_down_at(event, x, y), cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _window, cx| {
                    let (x, y) = this.to_viewport(event.position);
                    this.handle_view_event(events::mouse_up_at(event, x, y), cx);
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _window, cx| {
                let (x, y) = this.to_viewport(event.position);
                this.last_mouse.set((x, y));
                this.handle_view_event(events::mouse_move_at(event, x, y), cx);
            }))
            // A drag ending OUTSIDE the editor still delivers the up via
            // *_out, synthesized at the last in-bounds position (Review
            // Focus 2: without pointer capture the in-bounds on_mouse_up
            // never fires; a stranded kernel drag gesture is worse than an
            // approximated release position).
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseUpEvent, _window, cx| {
                    let (x, y) = this.last_mouse.get();
                    this.handle_view_event(
                        ViewEvent::MouseUp {
                            button: KernelMouseButton::Left,
                            x,
                            y,
                            modifiers: Default::default(),
                        },
                        cx,
                    );
                }),
            )
            .on_scroll(cx.listener(|this, event: &gpui::ScrollEvent, _window, cx| {
                match events::scroll(event) {
                    ScrollOutcome::Scroll(ev) => this.handle_view_event(ev, cx),
                    ScrollOutcome::None => {}
                }
            }))
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _window, cx| {
                // Auto-repeat never re-fires shortcuts.
                if event.is_held {
                    return;
                }
                // Ctrl/Cmd+C is adapter-owned (the read-only kernel cannot
                // reach the OS clipboard; appendix D-5).
                let ks = &event.keystroke;
                if (ks.modifiers.control || ks.modifiers.platform)
                    && ks.key.eq_ignore_ascii_case("c")
                {
                    this.copy_selection(cx);
                    return;
                }
                if let Some(ev) = events::key_down(event) {
                    this.handle_view_event(ev, cx);
                }
            }))
            .child(MarkdownElement { view: cx.entity() })
    }
}

/// The painting element — one per render, holding only the entity handle.
struct MarkdownElement {
    view: Entity<MarkdownGpuiView>,
}

impl gpui::IntoElement for MarkdownElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

/// Captures the component's Scene straight into the recording sink: the
/// component composes (layout + scene) inside `render()`, the element
/// only replays.
struct RecordTarget<'a> {
    sink: &'a mut GpuiSink,
}

impl RenderTarget for RecordTarget<'_> {
    fn draw_scene(&mut self, scene: &record::Scene) -> bool {
        record::replay(scene, self.sink);
        true
    }
}

impl Element for MarkdownElement {
    type RequestLayoutState = ();
    type PrepaintState = Bounds<Pixels>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        // Fill the host wrapper. The HOST is responsible for clipping
        // (overflow_hidden on the flex_1 wrapper div).
        let style = Style {
            size: size(relative(1.0).into(), relative(1.0).into()),
            ..Style::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        // Zero-size guard (Review Focus 1): during sidebar collapse the
        // element can measure 0 wide — keep the previous viewport.
        if size.0 >= 1.0 && size.1 >= 1.0 {
            self.view.update(cx, |view, _| {
                if view.last_size.get() != size {
                    view.last_size.set(size);
                    view.component.handle_event(&ViewEvent::Resize {
                        width: size.0,
                        height: size.1,
                    });
                }
            });
        }
        bounds
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        // ① Drain the kernel-callback queue into entity events FIRST:
        // hosts subscribed via cx.subscribe see state changes before this
        // frame's UI reads it.
        self.view.update(cx, |view, cx| {
            for event in view.events.drain() {
                cx.emit(event);
            }
        });
        // ② Remember the element origin for mouse-event inverse
        // translation.
        self.view.update(cx, |view, _| {
            view.element_origin
                .set((f32::from(bounds.origin.x), f32::from(bounds.origin.y)));
        });
        // ③ Effective-focus transitions reach the kernel as
        // FocusGained/Lost.
        let focused = self.view.read(cx).focus_handle.is_focused(window);
        self.view.update(cx, |view, _| {
            let was = view.had_focus.replace(focused);
            if focused && !was {
                view.component.handle_event(&ViewEvent::FocusGained);
            } else if !focused && was {
                view.component.handle_event(&ViewEvent::FocusLost);
            }
        });
        // ④ Record: component.render lays dirty blocks, composes the Scene
        // and hands it to the sink in one call (appendix D-3).
        let cmds = self.view.update(cx, |view, _| {
            let mut sink = GpuiSink::new();
            view.component.render(&mut RecordTarget { sink: &mut sink });
            sink.finish()
        });
        // ⑤ Image responses queued by this render register immediately;
        // the next frame lays with them (appendix D-6).
        self.view.update(cx, |view, _| view.drain_image_inbox());
        // ⑥ Replay: cmds -> window, resolving fonts through the shared
        // cache.
        let mut fonts = self.view.read(cx).fonts.borrow_mut();
        replay(window, &cmds, &mut fonts, bounds.origin);
        // ⑦ On-demand frame loop (appendix D-1): keep chaining animation
        // frames only while the component reports pending work.
        if self.view.read(cx).component.needs_frame() != FrameNeed::None {
            window.request_animation_frame();
        }
    }
}
