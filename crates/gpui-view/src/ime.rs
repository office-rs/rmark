//! Pull→push IME bridge (appendix E-7, ported from rword's gpui ime.rs).
//!
//! gpui's `EntityInputHandler` is the NSTextInputClient-shaped PULL model;
//! the kernel is PUSH (`ViewEvent::ImePreedit`/`ImeCommit`, with
//! `ImePreedit{""}` cancelling and the kernel rendering preedit itself).
//!
//! [`ImeBridge`] answers pull queries from a COMPOSITION-ONLY shadow
//! store: the IME sees exactly the text it is composing (sufficient for
//! the standard Windows composition call sequence; reconversion over
//! arbitrary document text degrades to empty answers). Every mutation
//! returns the `ViewEvent`s to push into the kernel — the trait impl on
//! the view is a thin delegate.

use std::ops::Range;

use gpui::{px, size, Bounds, Point};
use rmark_component::ViewEvent;

/// What `unmark_text` means for the kernel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnmarkOutcome {
    /// The marked text is confirmed as-is → commit the kernel preedit.
    CommitMarked,
    /// Nothing was composing.
    Idle,
}

/// Pure core of the gpui-side IME adapter (no gpui types — unit-testable).
#[derive(Default)]
pub struct ImeBridge {
    preedit: String,
}

impl ImeBridge {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_composing(&self) -> bool {
        !self.preedit.is_empty()
    }

    /// `replace_and_mark_text_in_range` — composition update. The range
    /// argument addresses the previous composition only; the store
    /// REPLACES wholesale (that is what every observed Windows IME
    /// sequence does with our composition-only text).
    pub fn replace_and_mark(&mut self, _range: Option<Range<usize>>, text: &str) -> Vec<ViewEvent> {
        self.preedit.clear();
        self.preedit.push_str(text);
        vec![ViewEvent::ImePreedit {
            text: text.to_string(),
            cursor: None,
        }]
    }

    /// `replace_text_in_range` — commit of the final string. Kernel
    /// contract: the component's ImeCommit inserts the event text and
    /// clears the preedit, so a composing commit must SYNC the preedit to
    /// the final string first — MS Pinyin's Space commit is
    /// replace_text(final) with no preceding replace_and_mark of the
    /// conversion, and a lone ImeCommit would still be correct, but the
    /// synced preedit keeps the shadow store honest.
    pub fn replace_text(&mut self, _range: Option<Range<usize>>, text: &str) -> Vec<ViewEvent> {
        if text.is_empty() {
            return self.cancel();
        }
        // Plain (non-composing) input — every ordinary keystroke rides this
        // channel (rword review C1): the kernel's ImeCommit inserts the
        // event text directly when no preedit is active, so a lone commit
        // avoids per-char preedit churn.
        if self.preedit.is_empty() {
            return vec![ViewEvent::ImeCommit {
                text: text.to_string(),
            }];
        }
        let events = vec![
            ViewEvent::ImePreedit {
                text: text.to_string(),
                cursor: None,
            },
            ViewEvent::ImeCommit {
                text: text.to_string(),
            },
        ];
        // The sync-preedit event carries the text; after the commit the
        // marked range is gone in TSF, so the shadow store empties.
        self.preedit.clear();
        events
    }

    /// The composition the kernel's preedit currently holds (equal to what
    /// every `replace_and_mark` pushed). Read BEFORE `unmark`.
    pub fn marked_text(&self) -> &str {
        &self.preedit
    }

    /// `unmark_text` — TSF's confirm-as-is commit flavor: the final string
    /// is already marked and the IME only unmarks. Per TSF semantics that
    /// COMMITS the marked text (true cancels arrive as an empty
    /// replacement first, which already cleared the store). The caller
    /// commits the composition via `ViewEvent::ImeCommit { marked_text }`.
    pub fn unmark(&mut self) -> UnmarkOutcome {
        if self.preedit.is_empty() {
            return UnmarkOutcome::Idle;
        }
        self.preedit.clear();
        UnmarkOutcome::CommitMarked
    }

    /// Composition cancelled without a commit: drop the composing text
    /// (xilem-line semantics: no residue).
    pub fn cancel(&mut self) -> Vec<ViewEvent> {
        if self.preedit.is_empty() {
            return Vec::new();
        }
        self.preedit.clear();
        vec![ViewEvent::ImePreedit {
            text: String::new(),
            cursor: None,
        }]
    }

    pub fn text_length_utf16(&self) -> usize {
        self.preedit.encode_utf16().count()
    }

    /// Slice the composition by UTF-16 offsets; `None` for ranges that do
    /// not fall on char boundaries (never tear surrogate pairs).
    pub fn text_for_range(&self, range: Range<usize>) -> Option<String> {
        let s = self
            .preedit
            .get(self.offset_from_utf16(range.start)?..self.offset_from_utf16(range.end)?);
        s.map(str::to_string)
    }

    /// The marked range is the whole composition.
    pub fn marked_range(&self) -> Option<Range<usize>> {
        self.is_composing().then(|| 0..self.text_length_utf16())
    }

    /// Selection anchor for IME queries: caret at the composition's end.
    pub fn caret_utf16(&self) -> usize {
        self.text_length_utf16()
    }

    /// UTF-16 offset → byte offset (`None` off a char boundary).
    fn offset_from_utf16(&self, utf16_offset: usize) -> Option<usize> {
        let mut units = 0usize;
        for (idx, ch) in self.preedit.char_indices() {
            if units == utf16_offset {
                return Some(idx);
            }
            units += ch.len_utf16();
        }
        (units == utf16_offset).then_some(self.preedit.len())
    }
}

// The window-side delegate: gpui's pull model answered by the bridge.
// Gated: the pull channel only exists in editing builds (rword's same
// shape; the pure bridge above stays testable without the feature).
#[cfg(feature = "editing")]
impl gpui::EntityInputHandler for crate::view::MarkdownGpuiView {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        _actual_range: &mut Option<Range<usize>>,
        _window: &mut gpui::Window,
        _cx: &mut gpui::Context<Self>,
    ) -> Option<String> {
        self.ime.text_for_range(range)
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut gpui::Window,
        _cx: &mut gpui::Context<Self>,
    ) -> Option<gpui::UTF16Selection> {
        let caret = self.ime.caret_utf16();
        Some(gpui::UTF16Selection {
            range: caret..caret,
            reversed: false,
        })
    }

    fn set_selected_text_range(
        &mut self,
        _range: Range<usize>,
        _window: &mut gpui::Window,
        _cx: &mut gpui::Context<Self>,
    ) {
        // Composition-only store: the kernel owns real selection.
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut gpui::Window,
        _cx: &mut gpui::Context<Self>,
    ) -> Option<usize> {
        Some(self.ime.text_length_utf16())
    }

    fn marked_text_range(
        &self,
        _window: &mut gpui::Window,
        _cx: &mut gpui::Context<Self>,
    ) -> Option<Range<usize>> {
        self.ime.marked_range()
    }

    fn unmark_text(&mut self, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) {
        // The bridge mirrors the kernel preedit byte-for-byte, so its
        // marked text is what the kernel must commit.
        let marked = self.ime.marked_text().to_owned();
        match self.ime.unmark() {
            UnmarkOutcome::CommitMarked => {
                self.handle_view_event(ViewEvent::ImeCommit { text: marked }, cx);
            }
            UnmarkOutcome::Idle => {}
        }
        window.notify_text_input_changed(&self.focus_handle);
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) {
        for event in self.ime.replace_text(range, new_text) {
            self.handle_view_event(event, cx);
        }
        window.notify_text_input_changed(&self.focus_handle);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<Range<usize>>,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) {
        for event in self.ime.replace_and_mark(range, new_text) {
            self.handle_view_event(event, cx);
        }
        window.notify_text_input_changed(&self.focus_handle);
    }

    fn bounds_for_range(
        &mut self,
        _range: Range<usize>,
        element_bounds: Bounds<gpui::Pixels>,
        _window: &mut gpui::Window,
        _cx: &mut gpui::Context<Self>,
    ) -> Option<Bounds<gpui::Pixels>> {
        // Candidate-window anchor: the kernel caret rect is VIEWPORT-local;
        // the platform consumes element-relative coordinates, so translate
        // by the element origin (rword review fix I3).
        let caret = self.component.caret_rect()?;
        Some(Bounds {
            origin: Point::new(
                element_bounds.origin.x + px(caret.x0),
                element_bounds.origin.y + px(caret.y0),
            ),
            size: size(px(caret.width().max(1.0)), px(caret.height())),
        })
    }

    fn character_index_for_point(
        &mut self,
        _point: gpui::Point<gpui::Pixels>,
        _window: &mut gpui::Window,
        _cx: &mut gpui::Context<Self>,
    ) -> Option<usize> {
        None
    }
}
