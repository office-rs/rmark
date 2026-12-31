//! The structured-transform surface (Plan E task 4, F-6): `execute`
//! dispatches a [`Transform`] against the current selection or caret
//! through the pure `rmark_editor::transforms` kernel and applies the
//! result as one undo group; [`FormatState`] reports the formatting under
//! the caret / across the selection for toolbar-style hosts.

use crate::editing::{clamp_boundary, reset_blink};
use crate::markdown_component::MarkdownComponent;
use rmark_doc::{Block, Document, Inline, ListMarker, Node};
use rmark_editor::transforms::{
    indent_item, insert_horizontal_rule, insert_image, insert_table, make_code_block, set_heading,
    table_delete_column, table_delete_row, table_insert_column, table_insert_row,
    toggle_blockquote, toggle_code_span, toggle_inline, toggle_list, wrap_link, InlineKind,
    ListKind, TransformResult,
};
use rmark_editor::{apply_edits, GroupKind, TextEdit};
use std::ops::Range;

/// A structured editing command (Plan E task 4). Inline kinds target the
/// selection itself; block-level kinds target the selection start (or the
/// folded caret).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transform {
    Bold,
    Italic,
    Strike,
    Code,
    Link { url: String, title: Option<String> },
    Heading(Option<u8>),
    BulletList,
    OrderedList,
    TaskList,
    Blockquote,
    CodeBlock { lang: Option<String> },
    HorizontalRule,
    Image { url: String, alt: String },
    InsertTable { rows: usize, cols: usize },
    InsertTableRow,
    InsertTableColumn,
    DeleteTableRow,
    DeleteTableColumn,
    Indent,
    Outdent,
}

/// The list flavor a caret / selection sits in (`FormatState::list`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListKindState {
    Bullet,
    Ordered,
    Task,
}

/// The formatting under the caret / across the selection. With a non-empty
/// selection every covered visible text leaf must carry a property for it
/// to be true (rword's "all" semantics); a collapsed caret reports the
/// caret's own inline path and block.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FormatState {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    /// The innermost link's destination; `None` when the caret sits outside
    /// a link or the selection mixes / misses links.
    pub link: Option<String>,
    pub heading: Option<u8>,
    pub list: Option<ListKindState>,
    /// The task box state of the caret's list item (`None` when the item
    /// carries no box, or the caret sits outside any list).
    pub task: Option<bool>,
    pub quote: bool,
    pub code_block: bool,
    pub in_table: bool,
}

impl Transform {
    /// The wrapping transforms that only make sense on inline content:
    /// aimed at a bare caret with no inline content around it (empty
    /// document, blank line, fenced code) they have no target and are
    /// refused instead of spilling delimiter syntax.
    fn needs_inline_target(&self) -> bool {
        matches!(
            self,
            Transform::Bold | Transform::Italic | Transform::Strike | Transform::Link { .. }
        )
    }

    /// Dispatch to the pure transform kernel. Inline kinds take the
    /// selection; block-level kinds take the selection start.
    fn dispatch(&self, doc: &Document, text: &str, selection: &Range<usize>) -> TransformResult {
        match self {
            Transform::Bold => toggle_inline(doc, text, selection.clone(), InlineKind::Strong),
            Transform::Italic => toggle_inline(doc, text, selection.clone(), InlineKind::Emphasis),
            Transform::Strike => {
                toggle_inline(doc, text, selection.clone(), InlineKind::Strikethrough)
            }
            Transform::Code => toggle_code_span(doc, text, selection.clone()),
            Transform::Link { url, title } => {
                wrap_link(doc, text, selection.clone(), url, title.as_deref())
            }
            Transform::Heading(level) => set_heading(doc, text, selection.start, *level),
            Transform::BulletList => toggle_list(doc, text, selection.start, ListKind::Bullet),
            Transform::OrderedList => toggle_list(doc, text, selection.start, ListKind::Ordered),
            Transform::TaskList => toggle_list(doc, text, selection.start, ListKind::Task),
            Transform::Blockquote => toggle_blockquote(doc, text, selection.start),
            Transform::CodeBlock { lang } => {
                make_code_block(doc, text, selection.clone(), lang.as_deref())
            }
            Transform::HorizontalRule => insert_horizontal_rule(doc, text, selection.start),
            Transform::Image { url, alt } => insert_image(doc, text, selection.start, url, alt),
            Transform::InsertTable { rows, cols } => {
                insert_table(doc, text, selection.start, *rows, *cols)
            }
            Transform::InsertTableRow => table_insert_row(doc, text, selection.start),
            Transform::InsertTableColumn => table_insert_column(doc, text, selection.start),
            Transform::DeleteTableRow => table_delete_row(doc, text, selection.start),
            Transform::DeleteTableColumn => table_delete_column(doc, text, selection.start),
            Transform::Indent => indent_item(doc, text, selection.start, false),
            Transform::Outdent => indent_item(doc, text, selection.start, true),
        }
    }
}

impl MarkdownComponent {
    /// Run a structured transform against the current selection (or the
    /// folded caret) and apply its edits as one undo group (Plan E task 4).
    /// Returns false — touching nothing — when the component is not
    /// editable, the transform has no target (an empty edit result, or a
    /// wrapping transform aimed at a caret outside any inline content), or
    /// the edits fail to apply.
    pub fn execute(&mut self, t: Transform) -> bool {
        if self.editing.is_none() {
            return false;
        }
        let caret = self.cursor();
        let selection = self.selection.clone().unwrap_or(caret..caret);
        if selection.is_empty()
            && t.needs_inline_target()
            && self.doc.inline_path_at(selection.start).is_empty()
        {
            return false;
        }
        let text = self.doc.text().to_owned();
        let result = t.dispatch(&self.doc, &text, &selection);
        if result.edits.is_empty() {
            return false;
        }
        self.apply_group(
            result.edits,
            GroupKind::Transform,
            result.caret,
            result.anchor,
        )
    }

    /// Explicit format pass over the caret's top-level block (Plan F G-3:
    /// table alignment / list marker unification / emphasis delimiter
    /// normalization, one rule set each behind `FormatOptions`). The caret
    /// keeps its byte offset and the selection survives. Returns false —
    /// touching nothing — when the component is not editable or the pass
    /// yields no edits (already formatted).
    pub fn format_block(&mut self) -> bool {
        if self.editing.is_none() {
            return false;
        }
        let caret = self.cursor();
        let text = self.doc.text().to_owned();
        let result = rmark_editor::format_block(
            &self.doc,
            &text,
            caret,
            rmark_editor::FormatOptions::default(),
        );
        self.apply_format_edits(result.edits, result.caret)
    }

    /// Explicit format pass over the whole document (Plan F G-3), applied
    /// as one undo group. Same false-contract as [`Self::format_block`].
    pub fn format_document(&mut self) -> bool {
        if self.editing.is_none() {
            return false;
        }
        let caret = self.cursor();
        let text = self.doc.text().to_owned();
        let edits =
            rmark_editor::format_document(&self.doc, &text, rmark_editor::FormatOptions::default());
        self.apply_format_edits(edits, caret)
    }

    /// Apply a format pass's edits as one closed undo group under
    /// `GroupKind::Format` (never merges — one command, one undo unit).
    /// The anchor is the selection bound that is not the caret, so the
    /// selection survives the pass unchanged (formatting below the caret's
    /// block start can still shift it; the component contract keeps the
    /// offsets, not a text map).
    fn apply_format_edits(&mut self, edits: Vec<TextEdit>, caret: usize) -> bool {
        if edits.is_empty() {
            return false;
        }
        let anchor = self.selection.as_ref().map(|sel| {
            if sel.start == caret {
                sel.end
            } else {
                sel.start
            }
        });
        self.apply_group(edits, GroupKind::Format, caret, anchor)
    }

    /// Apply a batch of edits as one closed undo group (Plan E task 1):
    /// `apply_edits` (all-or-nothing) → one history group → caret/anchor
    /// (POST-application coordinates; an anchor restores the selection) →
    /// rebuild → relayout → scroll → caret + format callbacks. Returns
    /// false when the component is not editable or the edits do not apply.
    pub(crate) fn apply_group(
        &mut self,
        edits: Vec<TextEdit>,
        kind: GroupKind,
        caret: usize,
        anchor: Option<usize>,
    ) -> bool {
        let mut text = self.doc.text().to_owned();
        let inverses = match apply_edits(&mut text, &edits) {
            Ok(inverses) => inverses,
            Err(_) => return false,
        };
        let caret = clamp_boundary(&text, caret);
        let anchor = anchor.map(|a| clamp_boundary(&text, a));
        let Some(state) = self.editing.as_mut() else {
            return false;
        };
        state
            .history
            .record_group(inverses, kind, caret, state.now_ms());
        state.preedit = None;
        state.caret = caret;
        state.anchor = anchor;
        reset_blink(state);
        self.selection = anchor.map(|anchor| anchor.min(caret)..anchor.max(caret));
        self.rebuild_doc(text);
        self.update_layout();
        self.scroll_to_caret();
        self.fire_caret_change();
        self.fire_format_change();
        true
    }

    /// The formatting under the caret / across the selection (Plan E task
    /// 4). Inline properties aggregate over the visible text leaves the
    /// selection covers — its head byte included (a selection ending at the
    /// start of a word holds the caret before it); a collapsed caret reads
    /// the caret's own path. Block properties read the block owning the
    /// caret / selection start.
    pub fn format_state(&self) -> FormatState {
        let doc = &self.doc;
        let selection = self.selection.clone().filter(|sel| !sel.is_empty());
        let at = selection
            .as_ref()
            .map_or_else(|| self.cursor(), |sel| sel.start);

        let mut state = FormatState::default();
        let style = match &selection {
            Some(sel) => {
                let mut leaves = Vec::new();
                collect_leaf_styles(doc.blocks(), sel, &LeafStyle::default(), &mut leaves);
                aggregate(&leaves)
            }
            None => style_from_path(&doc.inline_path_at(at)),
        };
        state.bold = style.bold;
        state.italic = style.italic;
        state.strike = style.strike;
        state.code = style.code;
        state.link = style.link;

        let block = doc.block_at(at);
        state.heading = block.and_then(|b| match &b.kind {
            Block::Heading { level, .. } => Some(*level),
            _ => None,
        });
        state.code_block = matches!(block.map(|b| &b.kind), Some(Block::CodeBlock { .. }));
        state.quote = matches!(block.map(|b| &b.kind), Some(Block::BlockQuote(_)));
        state.in_table = doc.table_cell_at(at).is_some();
        if let Some(ctx) = doc.list_context_at(at) {
            let mut task = None;
            first_task_marker(&ctx.item.kind, ctx.item_first_line.end, &mut task);
            state.list = Some(match task {
                Some(checked) => {
                    state.task = Some(checked);
                    ListKindState::Task
                }
                None => match ctx.marker {
                    ListMarker::Ordered { .. } => ListKindState::Ordered,
                    ListMarker::Unordered(_) => ListKindState::Bullet,
                },
            });
        }
        state
    }

    /// Report the current [`FormatState`] to the host. Fired after the
    /// caret report at every selection / edit site (selection moves ride
    /// `set_selection`; edits fire right after `fire_caret_change`).
    pub(crate) fn fire_format_change(&mut self) {
        let Some(cb) = &self.on_format_change else {
            return;
        };
        let state = self.format_state();
        cb(&state);
    }
}

/// The inline styling wrapping one visible text leaf.
#[derive(Clone, Default)]
struct LeafStyle {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    link: Option<String>,
}

/// AND-aggregates leaf styles across a selection ("all" semantics: every
/// leaf must carry the property; a mixed or absent link collapses to
/// `None`; no leaves at all carry nothing).
fn aggregate(leaves: &[LeafStyle]) -> LeafStyle {
    let mut out = LeafStyle::default();
    let mut link_mixed = false;
    for (i, leaf) in leaves.iter().enumerate() {
        if i == 0 {
            out = leaf.clone();
            continue;
        }
        out.bold &= leaf.bold;
        out.italic &= leaf.italic;
        out.strike &= leaf.strike;
        out.code &= leaf.code;
        if out.link != leaf.link {
            link_mixed = true;
        }
    }
    if link_mixed {
        out.link = None;
    }
    out
}

/// Whether a span counts as covered by the selection: half-open overlap,
/// plus the head byte itself (a leaf starting exactly at the selection end
/// holds the caret before its first character).
fn covers(span: &Range<usize>, sel: &Range<usize>) -> bool {
    span.start <= sel.end && span.end > sel.start
}

/// Collect the style of every visible text leaf under `sel`, wherever the
/// leaves nest (list items, quotes, footnote definitions, table cells).
fn collect_leaf_styles(
    blocks: &[Node<Block>],
    sel: &Range<usize>,
    style: &LeafStyle,
    out: &mut Vec<LeafStyle>,
) {
    for block in blocks {
        if !covers(&block.span, sel) {
            continue;
        }
        match &block.kind {
            Block::Paragraph(inlines) | Block::Heading { inlines, .. } => {
                collect_in_inlines(inlines, sel, style, out);
            }
            Block::List { items, .. } | Block::BlockQuote(items) | Block::Item(items) => {
                collect_leaf_styles(items, sel, style, out);
            }
            Block::FootnoteDef { blocks, .. } => collect_leaf_styles(blocks, sel, style, out),
            Block::Table { head, body, .. } => {
                for cell in head.iter().chain(body.iter().flatten()) {
                    collect_in_inlines(&cell.kind.inlines, sel, style, out);
                }
            }
            _ => {}
        }
    }
}

fn collect_in_inlines(
    inlines: &[Node<Inline>],
    sel: &Range<usize>,
    style: &LeafStyle,
    out: &mut Vec<LeafStyle>,
) {
    for node in inlines {
        if !covers(&node.span, sel) {
            continue;
        }
        let mut style = style.clone();
        match &node.kind {
            Inline::Text { .. } => out.push(style),
            Inline::Code { .. } => {
                style.code = true;
                out.push(style);
            }
            Inline::Strong(children) => {
                style.bold = true;
                collect_in_inlines(children, sel, &style, out);
            }
            Inline::Emphasis(children) => {
                style.italic = true;
                collect_in_inlines(children, sel, &style, out);
            }
            Inline::Strikethrough(children) => {
                style.strike = true;
                collect_in_inlines(children, sel, &style, out);
            }
            Inline::Link { dest, children, .. } => {
                // The innermost link wins: deeper links overwrite.
                style.link = Some(dest.clone());
                collect_in_inlines(children, sel, &style, out);
            }
            Inline::Image { .. }
            | Inline::SoftBreak
            | Inline::HardBreak
            | Inline::TaskListMarker(_)
            | Inline::FootnoteRef { .. }
            | Inline::HtmlInline { .. } => {}
        }
    }
}

/// The leaf style a collapsed caret sits in: its own ancestor path.
fn style_from_path(path: &[&Node<Inline>]) -> LeafStyle {
    let mut style = LeafStyle::default();
    for node in path {
        match &node.kind {
            Inline::Strong(_) => style.bold = true,
            Inline::Emphasis(_) => style.italic = true,
            Inline::Strikethrough(_) => style.strike = true,
            Inline::Link { dest, .. } => style.link = Some(dest.clone()),
            _ => {}
        }
    }
    if matches!(path.last().map(|n| &n.kind), Some(Inline::Code { .. })) {
        style.code = true;
    }
    style
}

/// The checked state of the item's first-line task box, if any: the first
/// `TaskListMarker` inline inside the item's first line.
fn first_task_marker(block: &Block, first_line_end: usize, out: &mut Option<bool>) {
    if out.is_some() {
        return;
    }
    match block {
        Block::Paragraph(inlines) | Block::Heading { inlines, .. } => {
            for node in inlines {
                if let Inline::TaskListMarker(done) = &node.kind {
                    if node.span.start < first_line_end {
                        *out = Some(*done);
                    }
                    return;
                }
            }
        }
        Block::List { items, .. } | Block::BlockQuote(items) | Block::Item(items) => {
            for item in items {
                first_task_marker(&item.kind, first_line_end, out);
            }
        }
        Block::FootnoteDef { blocks, .. } => {
            for block in blocks {
                first_task_marker(&block.kind, first_line_end, out);
            }
        }
        _ => {}
    }
}
