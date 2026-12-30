//! Host-side handle over a `MarkdownGpuiView` entity (appendix D-7: the
//! gpui line has no command queue — hosts call the entity directly, and
//! this handle is the typed, clonable way to do it from anywhere).

use gpui::{App, Entity};
use rmark_component::{Mode, OutlineItem};
use rmark_theme::Theme;
use std::path::PathBuf;

use crate::view::MarkdownGpuiView;

/// A clonable, typed handle over a [`MarkdownGpuiView`] entity. Cheap to
/// store in host state; every verb hops to the entity. (Reads of
/// `view.component` can also go through `entity.read(cx)` — `component`
/// is public — but the verbs here own the notify bookkeeping.)
#[derive(Clone)]
pub struct GpuiMarkdownHandle {
    entity: Entity<MarkdownGpuiView>,
}

impl GpuiMarkdownHandle {
    pub fn new(entity: Entity<MarkdownGpuiView>) -> Self {
        GpuiMarkdownHandle { entity }
    }

    /// Load a document into the view.
    pub fn load_source(&self, text: &str, cx: &mut App) {
        self.entity
            .update(cx, |view, cx| view.load_source(text, cx));
    }

    /// The current source revision.
    pub fn revision(&self, cx: &App) -> u64 {
        self.entity.read(cx).component.revision()
    }

    /// The heading outline.
    pub fn outline(&self, cx: &App) -> Vec<OutlineItem> {
        self.entity.read(cx).component.outline()
    }

    /// Scroll to an in-document anchor (heading or footnote). Returns
    /// false when the slug is unknown.
    pub fn scroll_to_anchor(&self, slug: &str, cx: &mut App) -> bool {
        self.entity.update(cx, |view, cx| {
            let ok = view.component.scroll_to_anchor(slug);
            if ok {
                cx.notify();
            }
            ok
        })
    }

    /// The selection's visible text.
    pub fn selected_text(&self, cx: &App) -> String {
        self.entity.read(cx).component.selected_text()
    }

    /// Copy the selection as plain text; false when nothing is selected.
    pub fn copy(&self, cx: &mut App) -> bool {
        self.entity.update(cx, |view, cx| view.copy_selection(cx))
    }

    // ----- editing verbs (appendix E; feature-gated) -----

    /// Turn editing on/off (appendix E-2); on switches to source mode.
    #[cfg(feature = "editing")]
    pub fn set_editable(&self, on: bool, cx: &mut App) -> bool {
        self.entity.update(cx, |view, cx| view.set_editable(on, cx))
    }

    #[cfg(feature = "editing")]
    pub fn undo(&self, cx: &mut App) -> bool {
        self.entity.update(cx, |view, cx| view.undo(cx))
    }

    #[cfg(feature = "editing")]
    pub fn redo(&self, cx: &mut App) -> bool {
        self.entity.update(cx, |view, cx| view.redo(cx))
    }

    /// The caret (selection head), a source byte offset.
    #[cfg(feature = "editing")]
    pub fn cursor(&self, cx: &App) -> usize {
        self.entity.read(cx).component.cursor()
    }

    #[cfg(feature = "editing")]
    pub fn set_cursor(&self, pos: usize, cx: &mut App) {
        self.entity.update(cx, |view, cx| {
            view.component.set_cursor(pos);
            cx.notify();
        });
    }

    #[cfg(feature = "editing")]
    pub fn is_dirty(&self, cx: &App) -> bool {
        self.entity.read(cx).component.is_dirty()
    }

    #[cfg(feature = "editing")]
    pub fn mark_saved(&self, cx: &mut App) {
        self.entity.update(cx, |view, cx| {
            view.component.mark_saved();
            cx.notify();
        });
    }

    /// Cut = copy + delete the selection; false when nothing is selected.
    #[cfg(feature = "editing")]
    pub fn cut(&self, cx: &mut App) -> bool {
        self.entity.update(cx, |view, cx| view.cut_selection(cx))
    }

    /// Paste the platform clipboard's plain text.
    #[cfg(feature = "editing")]
    pub fn paste(&self, cx: &mut App) -> bool {
        self.entity
            .update(cx, |view, cx| view.paste_from_clipboard(cx))
    }

    pub fn set_theme(&self, theme: Theme, cx: &mut App) {
        self.entity.update(cx, |view, cx| {
            view.component.set_theme(theme);
            cx.notify();
        });
    }

    pub fn set_mode(&self, mode: Mode, cx: &mut App) {
        self.entity.update(cx, |view, cx| {
            view.component.set_mode(mode);
            cx.notify();
        });
    }

    pub fn set_image_base(&self, base: PathBuf, cx: &mut App) {
        self.entity.update(cx, |view, _| view.set_image_base(base));
    }
}
