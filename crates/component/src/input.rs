//! Input handling for `MarkdownComponent`: the event state machine
//! (mouse down/move/up with drag selection and double click, scroll,
//! keyboard scrolling, link dispatch), plus the link/footnote/cluster
//! walks the hit-test and the dispatch need.

use crate::callbacks::PointerCursor;
use crate::event::{Key, Modifiers, MouseButton, ViewEvent};
use crate::markdown_component::MarkdownComponent;

impl MarkdownComponent {
    pub fn handle_event(&mut self, event: &ViewEvent) {
        match event {
            ViewEvent::MouseScroll { delta_y, .. } => {
                // Web convention: positive `delta_y` scrolls DOWN (browser
                // `WheelEvent.deltaY`, and both native adapters negate
                // winit's opposite sign). rword's kernel adds the delta
                // the same way.
                self.scroll_to(0.0, self.scroll.1 + delta_y);
            }
            ViewEvent::Resize { width, height } => self.set_viewport_size(*width, *height),
            ViewEvent::FocusGained => {
                self.focused = true;
                #[cfg(feature = "editing")]
                crate::editing::focus_gained(self);
                self.needs_scene = true;
                self.scene_needs_paint = true;
            }
            ViewEvent::FocusLost => {
                self.focused = false;
                // rword's strong commit: an active composition lands before
                // focus goes (E-7).
                #[cfg(feature = "editing")]
                crate::editing::focus_lost(self);
                self.needs_scene = true;
                self.scene_needs_paint = true;
            }
            #[cfg(feature = "editing")]
            ViewEvent::ImePreedit { text, .. } => crate::editing::ime_preedit(self, text),
            #[cfg(not(feature = "editing"))]
            ViewEvent::ImePreedit { .. } => {}
            #[cfg(feature = "editing")]
            ViewEvent::ImeCommit { text } => crate::editing::ime_commit(self, text),
            #[cfg(not(feature = "editing"))]
            ViewEvent::ImeCommit { .. } => {}
            #[cfg(feature = "editing")]
            ViewEvent::Paste { text, html } => crate::editing::paste(self, text, html.as_deref()),
            #[cfg(not(feature = "editing"))]
            ViewEvent::Paste { .. } => {}
            ViewEvent::MouseDown {
                button,
                x,
                y,
                modifiers,
                click_count,
            } => self.mouse_down(*button, *x, *y, *modifiers, *click_count),
            ViewEvent::MouseUp {
                button,
                x,
                y,
                modifiers,
            } => self.mouse_up(*button, *x, *y, *modifiers),
            ViewEvent::MouseMove { x, y } => self.mouse_move(*x, *y),
            ViewEvent::KeyDown { key, modifiers } => self.key_down(*key, *modifiers),
        }
    }

    pub(crate) fn mouse_down(
        &mut self,
        button: MouseButton,
        x: f32,
        y: f32,
        modifiers: Modifiers,
        click_count: u16,
    ) {
        if button != MouseButton::Left {
            return;
        }
        let hit = self.hit_test(x, y);
        match hit {
            Some(hit) => {
                // Double click: the whole visible cluster.
                let cluster = if click_count >= 2 {
                    self.visible_cluster_at(hit.source_offset)
                } else {
                    None
                };
                // The editing caret moves BEFORE the selection write: the
                // format report rides `set_selection` and must carry the
                // caret the click moved to (a fire before `sync_caret`
                // delivers the pre-click state — the host mirror goes
                // stale, e.g. table buttons keyed on `in_table`).
                #[cfg(feature = "editing")]
                if let Some(range) = &cluster {
                    crate::editing::sync_caret(self, Some(range.start), range.end);
                } else if click_count < 2 && !modifiers.shift {
                    crate::editing::sync_caret(self, None, hit.source_offset);
                }
                match (&cluster, modifiers.shift) {
                    (Some(range), _) => self.set_selection(Some(range.clone())),
                    (None, false) => self.set_selection(None),
                    (None, true) => {}
                }
                self.drag_anchor = Some(hit.source_offset);
                self.dragging = true;
                self.pressed_link = hit.link.clone();
                #[cfg(feature = "editing")]
                self.fire_caret_change();
            }
            None => {
                self.drag_anchor = None;
                self.dragging = false;
                self.pressed_link = None;
            }
        }
    }

    fn mouse_up(&mut self, button: MouseButton, x: f32, y: f32, _modifiers: Modifiers) {
        if button != MouseButton::Left {
            return;
        }
        let released = self.hit_test(x, y);
        // Click on the same link that was pressed dispatches.
        let pressed = self.pressed_link.take();
        if let (Some(pressed), Some(hit)) = (pressed, released.as_ref()) {
            if hit.link == Some(pressed.clone()) {
                // A click is not a drag: the anchor dies with the click.
                self.drag_anchor = None;
                self.dragging = false;
                self.dispatch_link(pressed.clone());
                return;
            }
        }
        self.drag_anchor = None;
        self.dragging = false;
    }

    fn mouse_move(&mut self, x: f32, y: f32) {
        let hit = self.hit_test(x, y);
        let mut cursor = PointerCursor::Text;
        match &hit {
            Some(hit) => {
                // Hovering a link paints the hover chrome; dragging extends
                // the selection.
                if let Some(link_range) = self.link_range_at(hit.source_offset) {
                    if self.hover_link.as_ref() != Some(&link_range) {
                        self.hover_link = Some(link_range);
                        self.needs_scene = true;
                        self.scene_needs_paint = true;
                    }
                    cursor = PointerCursor::Pointer;
                } else if self.hover_link.take().is_some() {
                    self.needs_scene = true;
                    self.scene_needs_paint = true;
                }
                if self.dragging {
                    if let Some(anchor) = self.drag_anchor {
                        let selection =
                            anchor.min(hit.source_offset)..anchor.max(hit.source_offset);
                        // The drag head (the editing caret) syncs before the
                        // selection write, so the format report riding
                        // `set_selection` carries the new caret.
                        #[cfg(feature = "editing")]
                        crate::editing::sync_caret(self, Some(anchor), hit.source_offset);
                        self.set_selection(Some(selection));
                    }
                }
            }
            None => {
                if self.hover_link.take().is_some() {
                    self.needs_scene = true;
                    self.scene_needs_paint = true;
                }
            }
        }
        if self.pointer_was_pointer != (cursor == PointerCursor::Pointer) {
            self.pointer_was_pointer = cursor == PointerCursor::Pointer;
            if let Some(cb) = &self.on_pointer_cursor {
                cb(cursor);
            }
        } else if let Some(cb) = &self.on_pointer_cursor {
            cb(cursor);
        }
    }

    fn key_down(&mut self, key: Key, modifiers: Modifiers) {
        // The editable dispatch consumes the editing keys first; whatever
        // it declines (Page scrolling) falls to the read-only path.
        #[cfg(feature = "editing")]
        if self.is_editable() && crate::editing::edit_key_down(self, key, modifiers) {
            return;
        }
        match key {
            Key::A if modifiers.ctrl => self.select_all(),
            Key::Up => self.scroll_to(0.0, self.scroll.1 - 40.0),
            Key::Down => self.scroll_to(0.0, self.scroll.1 + 40.0),
            Key::PageDown => {
                self.scroll_to(0.0, self.scroll.1 + self.config.viewport_height * 0.875)
            }
            Key::PageUp => self.scroll_to(0.0, self.scroll.1 - self.config.viewport_height * 0.875),
            Key::Home => self.scroll_to(0.0, 0.0),
            Key::End => self.scroll_to(0.0, f32::INFINITY),
            Key::A | Key::Left | Key::Right => {}
            // Editing keys carry no text in the read-only path (the
            // adapters still translate them — `Key`/`ViewEvent` are not
            // feature-gated).
            Key::Char(_) | Key::Enter | Key::Backspace | Key::Delete | Key::Tab | Key::Escape => {}
        }
    }
}
