//! Host-side handle over a `MarkdownGpuiView` entity (appendix D-7: the
//! gpui line has no command queue — hosts call the entity directly, and
//! this handle is the typed, clonable way to do it from anywhere).

use gpui::{App, Entity};
#[cfg(feature = "editing")]
use rmark_component::{FormatState, Transform};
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

    // ----- structured transform verbs (Plan E task 9; feature-gated) -----
    //
    // Every verb dispatches through [`Self::transform`] — one undo group
    // per call — and returns false when the component refuses (not
    // editable, or the transform has no target at the caret/selection).
    // The post-apply Changed / FormatChanged reports ride the event queue
    // into the next frame's emit.

    /// Run a structured transform against the current selection / caret.
    #[cfg(feature = "editing")]
    pub fn transform(&self, t: Transform, cx: &mut App) -> bool {
        self.entity.update(cx, |view, cx| view.execute(t, cx))
    }

    #[cfg(feature = "editing")]
    pub fn bold(&self, cx: &mut App) -> bool {
        self.transform(Transform::Bold, cx)
    }

    #[cfg(feature = "editing")]
    pub fn italic(&self, cx: &mut App) -> bool {
        self.transform(Transform::Italic, cx)
    }

    #[cfg(feature = "editing")]
    pub fn strike(&self, cx: &mut App) -> bool {
        self.transform(Transform::Strike, cx)
    }

    #[cfg(feature = "editing")]
    pub fn code(&self, cx: &mut App) -> bool {
        self.transform(Transform::Code, cx)
    }

    /// Wrap the selection in a link (or unwrap when already inside one).
    #[cfg(feature = "editing")]
    pub fn link(&self, url: &str, title: Option<&str>, cx: &mut App) -> bool {
        self.transform(
            Transform::Link {
                url: url.to_string(),
                title: title.map(str::to_string),
            },
            cx,
        )
    }

    /// Set (Some) or strip (None) the heading level at the caret.
    #[cfg(feature = "editing")]
    pub fn heading(&self, level: Option<u8>, cx: &mut App) -> bool {
        self.transform(Transform::Heading(level), cx)
    }

    #[cfg(feature = "editing")]
    pub fn bullet_list(&self, cx: &mut App) -> bool {
        self.transform(Transform::BulletList, cx)
    }

    #[cfg(feature = "editing")]
    pub fn ordered_list(&self, cx: &mut App) -> bool {
        self.transform(Transform::OrderedList, cx)
    }

    #[cfg(feature = "editing")]
    pub fn task_list(&self, cx: &mut App) -> bool {
        self.transform(Transform::TaskList, cx)
    }

    #[cfg(feature = "editing")]
    pub fn blockquote(&self, cx: &mut App) -> bool {
        self.transform(Transform::Blockquote, cx)
    }

    /// Turn the caret's block into a fenced code block.
    #[cfg(feature = "editing")]
    pub fn code_block(&self, lang: Option<String>, cx: &mut App) -> bool {
        self.transform(Transform::CodeBlock { lang }, cx)
    }

    #[cfg(feature = "editing")]
    pub fn horizontal_rule(&self, cx: &mut App) -> bool {
        self.transform(Transform::HorizontalRule, cx)
    }

    /// Insert an image at the caret (`url` is kept verbatim; the loader
    /// resolves it against the image base).
    #[cfg(feature = "editing")]
    pub fn image(&self, url: &str, alt: &str, cx: &mut App) -> bool {
        self.transform(
            Transform::Image {
                url: url.to_string(),
                alt: alt.to_string(),
            },
            cx,
        )
    }

    /// Insert a `rows × cols` pipe table at the caret.
    #[cfg(feature = "editing")]
    pub fn insert_table(&self, rows: usize, cols: usize, cx: &mut App) -> bool {
        self.transform(Transform::InsertTable { rows, cols }, cx)
    }

    #[cfg(feature = "editing")]
    pub fn insert_table_row(&self, cx: &mut App) -> bool {
        self.transform(Transform::InsertTableRow, cx)
    }

    #[cfg(feature = "editing")]
    pub fn insert_table_column(&self, cx: &mut App) -> bool {
        self.transform(Transform::InsertTableColumn, cx)
    }

    #[cfg(feature = "editing")]
    pub fn delete_table_row(&self, cx: &mut App) -> bool {
        self.transform(Transform::DeleteTableRow, cx)
    }

    #[cfg(feature = "editing")]
    pub fn delete_table_column(&self, cx: &mut App) -> bool {
        self.transform(Transform::DeleteTableColumn, cx)
    }

    /// Indent the caret's list item one level (Tab semantics).
    #[cfg(feature = "editing")]
    pub fn indent(&self, cx: &mut App) -> bool {
        self.transform(Transform::Indent, cx)
    }

    /// Outdent the caret's list item one level (Shift+Tab semantics).
    #[cfg(feature = "editing")]
    pub fn outdent(&self, cx: &mut App) -> bool {
        self.transform(Transform::Outdent, cx)
    }

    /// The formatting under the caret / across the selection — a pure
    /// read for toolbar-style hosts (no repaint).
    #[cfg(feature = "editing")]
    pub fn format_state(&self, cx: &App) -> FormatState {
        self.entity.read(cx).component.format_state()
    }

    pub fn set_theme(&self, theme: Theme, cx: &mut App) {
        self.entity.update(cx, |view, cx| {
            view.component.set_theme(theme);
            cx.notify();
        });
    }

    /// Switch the layout mode (spec §5.4: Rendered / Source / LivePreview).
    pub fn set_mode(&self, mode: Mode, cx: &mut App) {
        self.entity.update(cx, |view, cx| view.set_mode(mode, cx));
    }

    pub fn set_image_base(&self, base: PathBuf, cx: &mut App) {
        self.entity.update(cx, |view, _| view.set_image_base(base));
    }
}
