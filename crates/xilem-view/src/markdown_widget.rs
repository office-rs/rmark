//! masonry `MarkdownWidget` (appendix D-2/D-5/D-6): the read-only adapter
//! hosting a `MarkdownComponent`.
//!
//! Rendering is zero-glue: the component composes an `imaging` Scene
//! inside `render()` and masonry's own `Painter` replays it through
//! [`PainterTarget`]. The frame loop is on demand (appendix D-1): every
//! touch point ends in `request_paint_only` (+ `request_anim_frame` while
//! `needs_frame()` says more work is pending), never a focus-driven rAF.
//! Callbacks fire inside component calls where no host state is reachable,
//! so they park in `pending` and flush as masonry actions at the end of
//! every touch point.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use rmark_component::{
    FrameNeed, ImageInbox, InboxImageLoader, MarkdownComponent, MarkdownConfig, MouseButton,
    PointerCursor, RenderTarget, ViewEvent,
};
use xilem::masonry::accesskit::{Node, Role};
use xilem::masonry::core::keyboard::{Key as MasonryKey, KeyState, NamedKey};
use xilem::masonry::core::{
    AccessCtx, ChildrenIds, CursorIcon, EventCtx, LayoutCtx, MeasureCtx, PaintCtx, PointerEvent,
    PropertiesMut, PropertiesRef, QueryCtx, RegisterCtx, TextEvent, Update, UpdateCtx, Widget,
    WidgetMut,
};
use xilem::masonry::imaging::Painter;
use xilem::masonry::kurbo::{Axis, Point, Size};
use xilem::masonry::layout::{LenReq, Length};

use crate::commands::{install_callbacks, MarkdownCommand, MarkdownWidgetAction};
use crate::masonry_events;

/// `RenderTarget` over masonry's own Scene replayer (appendix D-2): the
/// component hands over a Scene, masonry replays it. Always succeeds —
/// replay failures would surface through masonry's own sink.
pub struct PainterTarget<'a, 'b> {
    painter: &'a mut Painter<'b>,
}

impl RenderTarget for PainterTarget<'_, '_> {
    fn draw_scene(&mut self, scene: &xilem::masonry::imaging::record::Scene) -> bool {
        self.painter.replay(scene);
        true
    }
}

/// Fallback length for unbounded measure requests (rword's editor same
/// constant): the widget owns its own scrolling, there is no intrinsic
/// content size to report.
const DEFAULT_LENGTH: Length = Length::const_px(800.0);

/// Effective focus = widget focus ∧ window focus; transitions are
/// forwarded to the component as `FocusGained`/`FocusLost` (rword's same
/// macro, minus the caret blink).
macro_rules! refresh_effective_focus {
    ($self:expr, $ctx:expr) => {{
        let effective = $self.widget_focused && $self.window_focused;
        if effective != $self.component_focused {
            $self.component_focused = effective;
            let event = if effective {
                ViewEvent::FocusGained
            } else {
                ViewEvent::FocusLost
            };
            $self.component.handle_event(&event);
            if effective {
                $ctx.request_anim_frame();
            }
            $ctx.request_paint_only();
        }
    }};
}

/// Drain the pending callback queue at a touch point: the image inbox is
/// drained first (responses from the previous render; see `paint`), then
/// cursor changes are consumed internally (they drive the pointer icon)
/// and everything else goes to the host as a widget action. Ends with the
/// on-demand frame kick: a paint always, an anim frame while
/// `needs_frame()` says the component still has work (appendix D-1).
///
/// The inbox drain lives HERE, not only in `paint`, because masonry's
/// paint pass skips clean widgets (per-widget scene cache) and `PaintCtx`
/// cannot request a repaint: a component state change made during paint
/// would never schedule its follow-up frame.
macro_rules! flush_actions {
    ($self:expr, $ctx:expr) => {{
        let responses = std::mem::take(&mut *$self.inbox.lock().unwrap());
        for (url, result) in responses {
            $self.component.provide_image(&url, result);
        }
        let queued = std::mem::take(&mut *$self.pending.lock().unwrap());
        let mut cursor_changed = false;
        for action in queued {
            if let MarkdownWidgetAction::PointerCursorChanged(cursor) = action {
                $self.cursor = cursor;
                cursor_changed = true;
            } else {
                // Turbofish: `impl Into<Action>` alone is ambiguous.
                $ctx.submit_action::<MarkdownWidgetAction>(action);
            }
        }
        if cursor_changed {
            $ctx.request_cursor_icon_change();
        }
        // Keep the IME candidate window glued to the caret while editing
        // and focused (appendix E-7); cleared otherwise. `caret_rect` is
        // viewport (= widget-local) coordinates. Gated: `caret_rect` only
        // exists with the editing feature.
        #[cfg(feature = "editing")]
        if $self.component.is_editable() && $self.widget_focused {
            match $self.component.caret_rect() {
                Some(caret) => $ctx.set_ime_area(xilem::masonry::kurbo::Rect::new(
                    f64::from(caret.x0),
                    f64::from(caret.y0),
                    f64::from(caret.x1),
                    f64::from(caret.y1),
                )),
                None => $ctx.clear_ime_area(),
            }
        }
        #[cfg(not(feature = "editing"))]
        {
            $ctx.clear_ime_area();
        }
        if $self.component.needs_frame() != FrameNeed::None {
            $ctx.request_anim_frame();
        }
        $ctx.request_paint_only();
    }};
}

/// The read-only markdown widget: click-to-focus, drag select, wheel
/// scroll, Ctrl/Cmd+C copy, image inbox. No IME, no paste, no zoom.
pub struct MarkdownWidget {
    /// The component facade — the only kernel surface the adapter talks to.
    component: MarkdownComponent,
    /// Callback events queued by the component's callbacks, flushed as
    /// masonry actions at the end of each touch point.
    pending: Arc<Mutex<Vec<MarkdownWidgetAction>>>,
    /// Desired pointer cursor (mirrored from `on_pointer_cursor`).
    cursor: PointerCursor,
    /// Widget has keyboard focus (masonry `Update::FocusChanged`).
    widget_focused: bool,
    /// Window focus (masonry `TextEvent::WindowFocusChange`). Assumed
    /// focused until told otherwise — windows open focused.
    window_focused: bool,
    /// Mirror of the component's effective focus, used to send
    /// `FocusGained`/`FocusLost` on transitions only.
    component_focused: bool,
    /// Last laid-out size, to detect viewport changes.
    size: Size,
    /// Image base directory, shared with the component's loader
    /// (appendix D-6) so the host can repoint it after the view is built.
    image_base: Arc<Mutex<Option<PathBuf>>>,
    /// The shared response inbox drained after each `render()`.
    inbox: ImageInbox,
}

impl MarkdownWidget {
    /// Build a widget hosting a component with the given config and all
    /// component callbacks wired into the internal action queue.
    ///
    /// The component starts *unfocused* (matching the widget's unfocused
    /// birth state); a default `InboxImageLoader` with no base directory is
    /// installed — the host sets one via `set_image_base`.
    pub fn new(config: MarkdownConfig) -> Self {
        let mut component = MarkdownComponent::new_native(config);
        let pending: Arc<Mutex<Vec<MarkdownWidgetAction>>> = Arc::new(Mutex::new(Vec::new()));
        install_callbacks(&mut component, pending.clone());

        let inbox: ImageInbox = Arc::new(Mutex::new(Vec::new()));
        let image_base: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));
        component.set_image_loader(Arc::new(InboxImageLoader {
            base: Arc::clone(&image_base),
            inbox: Arc::clone(&inbox),
        }));

        // The widget is born unfocused: a FocusLost with nothing composed
        // is a no-op beyond clearing the flag.
        component.handle_event(&ViewEvent::FocusLost);

        Self {
            component,
            pending,
            cursor: PointerCursor::Text,
            widget_focused: false,
            window_focused: true,
            component_focused: false,
            size: Size::ZERO,
            image_base,
            inbox,
        }
    }

    // --- Static WidgetMut API (host-side imperative access) ---

    /// Run a host command against the embedded component, then flush
    /// queued callbacks as actions.
    ///
    /// This is the host→widget channel: toolbar buttons queue
    /// [`MarkdownCommand`]s and the `markdown()` view drains them into
    /// this method on every app-logic rerun.
    pub fn with_component(this: &mut WidgetMut<'_, Self>, command: &MarkdownCommand) {
        match command {
            MarkdownCommand::Component(f) => {
                f(&mut this.widget.component);
                flush_actions!(this.widget, this.ctx);
            }
            // Copy does not mutate the component — no flush needed.
            MarkdownCommand::Copy => {
                Self::copy_selection(this);
            }
            // Cut degrades gracefully without the feature: the copy lands,
            // the Backspace forwarding is a read-only no-op.
            MarkdownCommand::Cut => {
                Self::cut_selection(this);
            }
            #[cfg(feature = "editing")]
            MarkdownCommand::Undo => {
                this.widget.component.undo();
                flush_actions!(this.widget, this.ctx);
            }
            #[cfg(feature = "editing")]
            MarkdownCommand::Redo => {
                this.widget.component.redo();
                flush_actions!(this.widget, this.ctx);
            }
            #[cfg(not(feature = "editing"))]
            // The editing feature owns undo/redo; without it they are no-ops.
            MarkdownCommand::Undo | MarkdownCommand::Redo => {}
            MarkdownCommand::SetEditable(on) => {
                this.widget.component.set_editable(*on);
                flush_actions!(this.widget, this.ctx);
            }
            // Plan E task 8: the structured transform runs against the
            // current selection / caret; the post-apply flush relays the
            // Changed / CaretChanged / FormatChanged reports like any edit.
            #[cfg(feature = "editing")]
            MarkdownCommand::Transform(t) => {
                this.widget.component.execute(t.clone());
                flush_actions!(this.widget, this.ctx);
            }
            MarkdownCommand::SetMode(mode) => {
                this.widget.component.set_mode(*mode);
                flush_actions!(this.widget, this.ctx);
            }
        }
    }

    /// Copy the selection as plain text to the OS clipboard via masonry's
    /// `set_clipboard` (appendix D-5: text-only in phase 1). Returns false
    /// when the selection is empty.
    pub fn copy_selection(this: &mut WidgetMut<'_, Self>) -> bool {
        let text = this.widget.component.selected_text();
        if text.is_empty() {
            return false;
        }
        this.ctx.set_clipboard(text);
        true
    }

    /// Cut = copy + delete the selection (appendix E-8). Returns false
    /// when the selection was empty.
    pub fn cut_selection(this: &mut WidgetMut<'_, Self>) -> bool {
        let copied = Self::copy_selection(this);
        if copied {
            this.widget.component.handle_event(&ViewEvent::KeyDown {
                key: rmark_component::Key::Backspace,
                modifiers: Default::default(),
            });
            flush_actions!(this.widget, this.ctx);
        }
        copied
    }

    /// Point the shared image loader at a new base directory (typically
    /// the opened document's parent).
    ///
    /// Constraint: the kernel asks each url exactly once
    /// (`MarkdownComponent::request_images` dedups on its `requested`
    /// set, and a failed read is final — `Failed` images never retry).
    /// Set the base BEFORE loading the document, as the reference hosts
    /// do; a base set after images were already requested as `Failed`
    /// does not resurrect them (rmark-component has no reset API in
    /// phase 1).
    pub fn set_image_base(this: &mut WidgetMut<'_, Self>, base: PathBuf) {
        *this.widget.image_base.lock().unwrap() = Some(base);
        // Redraw so images requested while the base pointed elsewhere
        // (e.g. resolved against the process cwd) re-evaluate their
        // already-queued responses; genuinely failed urls stay failed.
        this.ctx.request_paint_only();
    }

    /// Read/probe entry: run `f` against the component and flush the
    /// touch point afterwards.
    pub fn component<R>(
        this: &mut WidgetMut<'_, Self>,
        f: impl FnOnce(&mut MarkdownComponent) -> R,
    ) -> R {
        let result = f(&mut this.widget.component);
        flush_actions!(this.widget, this.ctx);
        result
    }
}

impl Widget for MarkdownWidget {
    type Action = MarkdownWidgetAction;

    fn accepts_focus(&self) -> bool {
        true
    }

    /// Compile-time IME face (appendix E-7, rword's same shape): masonry
    /// samples this once at `WidgetAdded`, so a runtime editable toggle
    /// cannot start/stop the platform session — the component rejects IME
    /// and paste while not editable, and the IME area clears on flush.
    fn accepts_text_input(&self) -> bool {
        cfg!(feature = "editing")
    }

    fn register_children(&mut self, _ctx: &mut RegisterCtx<'_>) {}

    fn on_pointer_event(
        &mut self,
        ctx: &mut EventCtx<'_>,
        _props: &mut PropertiesMut<'_>,
        event: &PointerEvent,
    ) {
        match event {
            PointerEvent::Down(btn) => {
                // Click-to-focus (TextArea pattern). Applied after the
                // current pass, so the component still sees the pre-focus
                // state.
                ctx.request_focus();
                let Some(button) = masonry_events::mouse_button(btn.button.as_ref()) else {
                    return;
                };
                if button == MouseButton::Left {
                    // Keep receiving Move/Up while dragging past the
                    // widget bounds (drag-select; Review Focus 2).
                    ctx.capture_pointer();
                }
                let pos = ctx.local_position(btn.state.position);
                self.component.handle_event(&ViewEvent::MouseDown {
                    button,
                    x: pos.x as f32,
                    y: pos.y as f32,
                    modifiers: masonry_events::rmark_modifiers(&btn.state.modifiers),
                    click_count: btn.state.count as u16,
                });
                ctx.set_handled();
                flush_actions!(self, ctx);
            }
            PointerEvent::Move(update) => {
                let pos = ctx.local_position(update.current.position);
                self.component.handle_event(&ViewEvent::MouseMove {
                    x: pos.x as f32,
                    y: pos.y as f32,
                });
                flush_actions!(self, ctx);
            }
            PointerEvent::Up(btn) => {
                let Some(button) = masonry_events::mouse_button(btn.button.as_ref()) else {
                    return;
                };
                let pos = ctx.local_position(btn.state.position);
                self.component.handle_event(&ViewEvent::MouseUp {
                    button,
                    x: pos.x as f32,
                    y: pos.y as f32,
                    modifiers: masonry_events::rmark_modifiers(&btn.state.modifiers),
                });
                ctx.set_handled();
                flush_actions!(self, ctx);
            }
            PointerEvent::Scroll(scroll) => {
                // Ctrl/Cmd+wheel is the platform zoom gesture: the read-only
                // view has no zoom (appendix D-5), so it is simply consumed.
                if scroll.state.modifiers.ctrl() || scroll.state.modifiers.meta() {
                    ctx.set_handled();
                    return;
                }
                // Page-scroll policy: one page = the visible height.
                let (dx, dy) = masonry_events::scroll_deltas(
                    &scroll.delta,
                    ctx.scale_factor(),
                    self.size.height as f32,
                );
                self.component.handle_event(&ViewEvent::MouseScroll {
                    delta_x: dx,
                    delta_y: dy,
                });
                // Consume so no outer scroll container pans too.
                ctx.set_handled();
                flush_actions!(self, ctx);
            }
            _ => {}
        }
    }

    fn on_text_event(
        &mut self,
        ctx: &mut EventCtx<'_>,
        _props: &mut PropertiesMut<'_>,
        event: &TextEvent,
    ) {
        match event {
            TextEvent::Keyboard(key) => {
                if key.state == KeyState::Down && !key.repeat && !key.is_composing {
                    // The clipboard and undo/redo chords are intercepted at
                    // the adapter: the component cannot reach the OS
                    // clipboard (appendix D-5/E-8) and ignores modified
                    // char keys, so Z/Y/X must be handled here.
                    let ctrl = key.modifiers.ctrl() || key.modifiers.meta();
                    if ctrl {
                        if let MasonryKey::Character(s) = &key.key {
                            let editable = self.component.is_editable();
                            match s.as_str() {
                                "c" | "C" => {
                                    let text = self.component.selected_text();
                                    if !text.is_empty() {
                                        ctx.set_clipboard(text);
                                    }
                                    ctx.set_handled();
                                    flush_actions!(self, ctx);
                                    return;
                                }
                                "x" | "X" if editable => {
                                    let text = self.component.selected_text();
                                    if !text.is_empty() {
                                        ctx.set_clipboard(text);
                                    }
                                    self.component.handle_event(&ViewEvent::KeyDown {
                                        key: rmark_component::Key::Backspace,
                                        modifiers: Default::default(),
                                    });
                                    ctx.set_handled();
                                    flush_actions!(self, ctx);
                                    return;
                                }
                                #[cfg(feature = "editing")]
                                "z" | "Z" if editable => {
                                    if key.modifiers.shift() {
                                        self.component.redo();
                                    } else {
                                        self.component.undo();
                                    }
                                    ctx.set_handled();
                                    flush_actions!(self, ctx);
                                    return;
                                }
                                #[cfg(feature = "editing")]
                                "y" | "Y" if editable => {
                                    self.component.redo();
                                    ctx.set_handled();
                                    flush_actions!(self, ctx);
                                    return;
                                }
                                _ => {}
                            }
                        }
                    }
                    // Tab (Plan E task 8): masonry walks focus on an
                    // unhandled Tab — its event pass only traverses when
                    // the widget left the keydown unhandled. While
                    // editable the component owns Tab (indent / typing;
                    // Shift+Tab rides the forwarded modifiers), so the
                    // widget consumes the event and the traversal never
                    // steals focus. Read-only leaves the event untouched
                    // so masonry's default traversal keeps working.
                    if matches!(&key.key, MasonryKey::Named(NamedKey::Tab)) {
                        if self.component.is_editable() {
                            self.component.handle_event(&ViewEvent::KeyDown {
                                key: rmark_component::Key::Tab,
                                modifiers: masonry_events::rmark_modifiers(&key.modifiers),
                            });
                            ctx.set_handled();
                            flush_actions!(self, ctx);
                        }
                        return;
                    }
                    let events = masonry_events::key_down_events(
                        &key.key,
                        &masonry_events::rmark_modifiers(&key.modifiers),
                    );
                    if !events.is_empty() {
                        for view_event in events {
                            self.component.handle_event(&view_event);
                        }
                        ctx.set_handled();
                        flush_actions!(self, ctx);
                    }
                }
            }
            TextEvent::WindowFocusChange(focused) => {
                self.window_focused = *focused;
                refresh_effective_focus!(self, ctx);
                // The on-demand tail must finish even while the window is
                // unfocused (Review Focus 3) — the anim frame was already
                // requested at the touch point that started it, and this
                // flush keeps the paint chain alive.
                flush_actions!(self, ctx);
            }
            // IME session (appendix E-7, rword's same dispatch): masonry
            // starts one only while `accepts_text_input`. Disabled maps to
            // FocusLost (the component force-commits the preedit); the
            // widget refocuses afterwards so the caret keeps blinking when
            // the platform cancelled IME without a focus change.
            TextEvent::Ime(ime) => {
                {
                    use xilem::masonry::core::Ime;
                    match ime {
                        Ime::Enabled => {}
                        Ime::Preedit(text, cursor) => {
                            self.component.handle_event(&ViewEvent::ImePreedit {
                                text: text.clone(),
                                cursor: *cursor,
                            });
                        }
                        Ime::Commit(text) => {
                            self.component
                                .handle_event(&ViewEvent::ImeCommit { text: text.clone() });
                        }
                        Ime::Disabled => {
                            self.component.handle_event(&ViewEvent::FocusLost);
                            self.component_focused = false;
                            if self.widget_focused && self.window_focused {
                                self.component.handle_event(&ViewEvent::FocusGained);
                                self.component_focused = true;
                            }
                        }
                    }
                }
                ctx.set_handled();
                flush_actions!(self, ctx);
            }
            // The winit backend intercepts Ctrl/Cmd+V and delivers the
            // plain text here (appendix E-8); the HTML flavor rides the
            // native clipboard read port (appendix G-5).
            TextEvent::ClipboardPaste(text) => {
                if self.component.is_editable() {
                    self.component.handle_event(&ViewEvent::Paste {
                        text: text.clone(),
                        html: rmark_component::clipboard_html::read_html_format(),
                    });
                    ctx.set_handled();
                    flush_actions!(self, ctx);
                }
            }
        }
    }

    fn on_anim_frame(
        &mut self,
        ctx: &mut UpdateCtx<'_>,
        _props: &mut PropertiesMut<'_>,
        _interval: u64,
    ) {
        // The caret blink rides the anim chain while editing and focused
        // (appendix E-4): a flip dirties the scene, the flush's paint
        // request renders it, and needs_frame keeps the chain alive.
        #[cfg(feature = "editing")]
        if self.component.is_editable() && self.component_focused && self.component.tick_blink() {
            ctx.request_paint_only();
        }
        // On-demand frame loop (appendix D-1): keep chaining anim frames
        // only while the component reports pending work; the flush's paint
        // request runs one progressive step. This also flushes actions
        // raised by the previous paint (LayoutComplete, image states).
        if self.component.needs_frame() != FrameNeed::None {
            ctx.request_anim_frame();
        }
        flush_actions!(self, ctx);
    }

    fn update(&mut self, ctx: &mut UpdateCtx<'_>, _props: &mut PropertiesMut<'_>, event: &Update) {
        if let Update::FocusChanged(focused) = event {
            self.widget_focused = *focused;
            refresh_effective_focus!(self, ctx);
            flush_actions!(self, ctx);
        }
    }

    fn measure(
        &mut self,
        _ctx: &mut MeasureCtx<'_>,
        _props: &PropertiesRef<'_>,
        _axis: Axis,
        len_req: LenReq,
        _cross_length: Option<Length>,
    ) -> Length {
        // Fill whatever space the parent offers (the widget owns its own
        // scrolling; there is no intrinsic content size to report).
        match len_req {
            LenReq::FitContent(space) => space,
            _ => DEFAULT_LENGTH,
        }
    }

    fn layout(&mut self, ctx: &mut LayoutCtx<'_>, _props: &PropertiesRef<'_>, size: Size) {
        // Zero-size guard (Review Focus 1): during sidebar collapse a
        // parent can hand down 0×0 — keep the previous viewport instead of
        // feeding zeros to the kernel.
        if size.width < 1.0 || size.height < 1.0 {
            return;
        }
        if self.size != size {
            self.size = size;
            self.component
                .set_viewport_size(size.width as f32, size.height as f32);
        }
        ctx.set_clip_path(size.to_rect());
    }

    fn paint(
        &mut self,
        _ctx: &mut PaintCtx<'_>,
        _props: &PropertiesRef<'_>,
        painter: &mut Painter<'_>,
    ) {
        // One call lays dirty blocks, composes the Scene and replays it
        // through masonry's Painter (appendix D-2).
        self.component.render(&mut PainterTarget { painter });
        // Responses queued by THIS render are registered immediately so a
        // real host's anim chain relayouts one frame earlier; the harness
        // path relies on the flush-time drain instead (masonry drops anim
        // signals and skips clean widgets, so tests kick via touch
        // points).
        let drained = std::mem::take(&mut *self.inbox.lock().unwrap());
        for (url, result) in drained {
            self.component.provide_image(&url, result);
        }
    }

    fn get_cursor(&self, _ctx: &QueryCtx<'_>, _pos: Point) -> CursorIcon {
        masonry_events::cursor_icon(self.cursor)
    }

    fn accessibility_role(&self) -> Role {
        Role::Document
    }

    fn accessibility(
        &mut self,
        _ctx: &mut AccessCtx<'_>,
        _props: &PropertiesRef<'_>,
        _node: &mut Node,
    ) {
    }

    fn children_ids(&self) -> ChildrenIds {
        ChildrenIds::new()
    }
}
