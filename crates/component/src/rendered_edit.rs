//! Rendered-mode editing semantics (Plan E task 6): in Rendered and
//! LivePreview the caret lives on VISIBLE offsets — the marker bytes
//! (`**`, `- `, `> `) are invisible chrome, never caret stops — so motion
//! walks `Document::visible_boundaries_*`, Backspace/Delete delete visible
//! clusters (joining adjacent blocks at block edges), Enter/Tab dispatch
//! the structured transforms, and Char/IME/paste snap an invisible caret
//! onto the nearest visible offset before editing. Source mode keeps the
//! Plan D raw-text behavior untouched (the plan's "Source unchanged"
//! constraint binds over the brief's "all modes unified" Enter note — see
//! `edit_key_down`). Every caret landing fires the caret + format
//! callbacks (`move_head` / `apply_group` do both).

use crate::config::Modifiers;
use crate::editing::{clamp_boundary, indent_style, insert_with_kind};
use crate::markdown_component::MarkdownComponent;
use rmark_doc::Document;
use rmark_editor::{
    indent_item, join_blocks, line_end, line_start, nearest_visible, next_char, next_visible,
    next_word_start, prev_char, prev_visible, prev_word_start, split_block, GroupKind, TextEdit,
};
use rmark_layout::{BlockContent, Mode};
use std::ops::Range;

// ----- caret motion (shared by both dispatch tables) -----

/// Apply a caret move: with Shift the anchor holds and the head moves;
/// without it the selection collapses (onto its edge when one exists).
/// Fires the LivePreview focus check, the caret report and — through
/// `set_selection` — the format report.
pub(crate) fn move_head(component: &mut MarkdownComponent, shift: bool, head: usize) {
    let text = component.doc.text().to_owned();
    let head = clamp_boundary(&text, head);
    let (anchor, caret) = match component.editing.as_mut() {
        Some(state) => {
            if shift {
                let anchor = *state.anchor.get_or_insert(state.caret);
                state.caret = head;
                (Some(anchor), head)
            } else {
                state.caret = head;
                state.anchor = None;
                (None, head)
            }
        }
        // The key dispatch only runs while editing.
        None => return,
    };
    component.set_selection(anchor.map(|a| a.min(caret)..a.max(caret)));
    focus_moved(component);
    component.fire_caret_change();
}

/// Plan D arrow motion (Source mode): raw chars / source words.
pub(crate) fn move_horizontally(component: &mut MarkdownComponent, m: Modifiers, forward: bool) {
    let text = component.doc.text().to_owned();
    let caret = component.cursor();
    let selection = component.selection.clone();
    let step = |pos: usize| {
        if m.ctrl {
            if forward {
                next_word_start(&text, pos)
            } else {
                prev_word_start(&text, pos)
            }
        } else if forward {
            next_char(&text, pos)
        } else {
            prev_char(&text, pos)
        }
    };
    // Collapsing without Shift walks to the selection edge first.
    let head = match (!m.shift, selection) {
        (true, Some(sel)) => {
            if forward {
                sel.end
            } else {
                sel.start
            }
        }
        _ => step(caret),
    };
    move_head(component, m.shift, head);
}

/// Up/Down visual-line motion (both modes): probe outward half a row at a
/// time. Rendered paragraphs carry rhythm gaps between blocks, so a
/// single probe can land in a gap no block owns — keep walking until a
/// row with laid content answers (Source-mode lines are contiguous, so
/// the first probe hits there, unchanged). `hit_test` only returns laid —
/// i.e. visible — offsets, so the landing is a visible boundary already.
pub(crate) fn move_vertically(component: &mut MarkdownComponent, m: Modifiers, down: bool) {
    let Some(rect) = component.caret_rect() else {
        return;
    };
    let half_row = rect.height() * 0.5;
    for step in 1..60 {
        let y = if down {
            rect.y1 + half_row * step as f32
        } else {
            rect.y0 - half_row * step as f32
        };
        if let Some(hit) = component.hit_test(rect.x0, y) {
            move_head(component, m.shift, hit.source_offset);
            return;
        }
    }
}

// ----- rendered-mode motion (task 6) -----

/// Left/Right in the rendered modes. `ctrl` runs the word motion snapped
/// onto visible boundaries; otherwise one visible boundary per press,
/// crossing to the adjacent block's edge boundary at block ends (the
/// outermost blocks stop). Collapsing without Shift walks to the
/// selection edge first (the `move_horizontally` convention).
pub(crate) fn visible_motion(component: &mut MarkdownComponent, m: Modifiers, forward: bool) {
    let caret = component.cursor();
    // Collapsing without Shift walks to the selection edge first — that
    // keypress only collapses (the `move_horizontally` convention); the
    // next one steps from the edge.
    if !m.shift {
        if let Some(sel) = component.selection.clone() {
            let edge = if forward { sel.end } else { sel.start };
            move_head(component, false, edge);
            return;
        }
    }
    let head = if m.ctrl {
        word_visible(component, caret, forward)
    } else {
        boundary_step(component, caret, forward)
    };
    // No step available: a collapsing motion still folds onto the edge, an
    // extending one stays put.
    move_head(component, m.shift, head.unwrap_or(caret));
}

/// One visible-boundary step. Forward resolves the caret's block the way
/// `visible_boundaries_in_block` does (a gap caret belongs to the block
/// that follows); backward uses the block-ending rule (a caret on a
/// block's span end sits on that block's last visible boundary).
fn boundary_step(component: &MarkdownComponent, start: usize, forward: bool) -> Option<usize> {
    let boundaries = if forward {
        component.doc.visible_boundaries_in_block(start)
    } else {
        component.doc.visible_boundaries_of_own_block(start)
    };
    let stepped = if forward {
        next_visible(&boundaries, start)
    } else {
        prev_visible(&boundaries, start)
    };
    stepped.or_else(|| cross_neighbor(component, start, forward))
}

/// The adjacent block's edge boundary across a block gap; `None` at the
/// document's ends (the motion stops).
fn cross_neighbor(component: &MarkdownComponent, start: usize, forward: bool) -> Option<usize> {
    let idx = if forward {
        focus_block_index(&component.doc, start)?
    } else {
        backward_block_index(&component.doc, start)?
    };
    let blocks = component.doc.blocks();
    let neighbor = if forward {
        blocks.get(idx + 1)?
    } else {
        blocks.get(idx.checked_sub(1)?)?
    };
    let boundaries = if forward {
        component
            .doc
            .visible_boundaries_in_block(neighbor.span.start)
    } else {
        component
            .doc
            .visible_boundaries_of_own_block(neighbor.span.end)
    };
    if forward {
        boundaries.first().copied()
    } else {
        boundaries.last().copied()
    }
}

/// Word motion over visible boundaries: run the source-text word step,
/// then snap the landing onto a visible boundary in the movement
/// direction. A landing past the block's own visible content (word targets
/// on trailing marker bytes) falls back to the block's furthest boundary
/// still in the direction; with none left, the adjacent block's edge.
fn word_visible(component: &MarkdownComponent, start: usize, forward: bool) -> Option<usize> {
    let text = component.doc.text().to_owned();
    let raw = if forward {
        next_word_start(&text, start)
    } else {
        prev_word_start(&text, start)
    };
    let boundaries = if forward {
        component.doc.visible_boundaries_in_block(start)
    } else {
        component.doc.visible_boundaries_of_own_block(start)
    };
    snap_word(&boundaries, start, raw, forward)
        .or_else(|| cross_neighbor(component, start, forward))
}

/// The first boundary at-or-past the word landing; when the landing
/// overshot (no boundary that far), the furthest boundary still between
/// the start and the landing; `None` when the block has no boundary left
/// in the direction.
fn snap_word(b: &[usize], start: usize, raw: usize, forward: bool) -> Option<usize> {
    if forward {
        b.iter()
            .copied()
            .find(|at| *at >= raw)
            .or_else(|| b.iter().copied().rev().find(|at| *at > start))
    } else {
        b.iter()
            .copied()
            .rev()
            .find(|at| *at <= raw)
            .or_else(|| b.iter().copied().find(|at| *at < start))
    }
}

/// The top-level block index owning `pos` for FORWARD-facing queries: the
/// containing block, else — a gap caret or the doc-end caret — the
/// following block, or the last one past the end. Mirrors
/// `visible_boundaries_in_block`'s resolution so the two always agree.
pub(crate) fn focus_block_index(doc: &Document, pos: usize) -> Option<usize> {
    let blocks = doc.blocks();
    let idx = blocks.partition_point(|block| block.span.start <= pos);
    if idx > 0 && pos < blocks[idx - 1].span.end {
        return Some(idx - 1);
    }
    if idx < blocks.len() {
        return Some(idx);
    }
    blocks.len().checked_sub(1)
}

/// The backward-facing counterpart: containing block, else the block
/// ending at `pos`, else the last block starting before the gap.
fn backward_block_index(doc: &Document, pos: usize) -> Option<usize> {
    let blocks = doc.blocks();
    let idx = blocks.partition_point(|block| block.span.start <= pos);
    if idx > 0 && pos < blocks[idx - 1].span.end {
        return Some(idx - 1);
    }
    idx.checked_sub(1)
}

/// Home/End in the rendered modes: the first/last VISIBLE offset of the
/// caret's visual row. Home takes the first boundary whose rect sits on
/// the caret's row; End takes the boundary right AFTER the caret row's
/// last laid visible char (see `row_end_visible` — a plain y-filter drops
/// that offset on wrapped rows, because its own rect maps to the next
/// row). Boundaries the layout gives no rect for (invisible bytes, a
/// block's end byte) resolve through the nearest laid byte before them.
pub(crate) fn home_end_visible(component: &mut MarkdownComponent, end: bool, extend: bool) {
    let caret = component.cursor();
    let boundaries = component.doc.visible_boundaries_of_own_block(caret);
    let head = if end {
        row_end_visible(component, &boundaries)
            .or_else(|| {
                visual_row_bounds(component, caret, &boundaries).and_then(|row| row.last().copied())
            })
            .or_else(|| boundaries.last().copied())
    } else {
        visual_row_bounds(component, caret, &boundaries)
            .and_then(|row| row.first().copied())
            .or_else(|| boundaries.first().copied())
    };
    if let Some(head) = head {
        move_head(component, extend, head);
    }
}

/// The offset after the caret row's last visible char: the largest
/// boundary whose immediately preceding char is a LAID visible char on
/// the caret's row. On a wrapped row that boundary is the NEXT row's
/// first char start — its own rect maps to the next row (a char start's
/// rect answers where the char is, not where a caret there renders), so
/// the char-side test is what pins it to this row. `None` when the row
/// has no laid visible char; the caller falls back to the boundary table.
fn row_end_visible(component: &MarkdownComponent, boundaries: &[usize]) -> Option<usize> {
    let rect = component.caret_rect()?;
    let caret_y = rect.y0;
    let half_row = rect.height() * 0.5 + 1.0;
    let text = component.doc.text();
    for b in boundaries.iter().rev() {
        let mut prev = *b;
        while prev > 0 {
            prev -= 1;
            if text.is_char_boundary(prev) {
                break;
            }
        }
        if prev == *b || !boundaries.contains(&prev) {
            continue; // no visible char immediately before this boundary
        }
        // A DIRECT rect (no probe): `prev` must be a laid char start — a
        // boundary that is only a range end (e.g. the byte before a
        // terminator) would probe onto the wrong row.
        if let Some(prev_rect) = component.rect_of(prev) {
            if (prev_rect.y0 - caret_y).abs() <= half_row {
                return Some(*b);
            }
        }
    }
    None
}

/// The caret row's visible boundaries (a y-row match against the caret
/// rect), or the source-line intersection when no rects resolve.
fn visual_row_bounds(
    component: &MarkdownComponent,
    caret: usize,
    boundaries: &[usize],
) -> Option<Vec<usize>> {
    let rect = component.caret_rect()?;
    let caret_y = rect.y0;
    let half_row = rect.height() * 0.5 + 1.0;
    let row: Vec<usize> = boundaries
        .iter()
        .copied()
        .filter(|at| row_y(component, *at).is_some_and(|y| (y - caret_y).abs() <= half_row))
        .collect();
    if !row.is_empty() {
        return Some(row);
    }
    // No rects resolve: the caret's source line bounds the row.
    let text = component.doc.text().to_owned();
    let (lo, hi) = (line_start(&text, caret), line_end(&text, caret));
    let line: Vec<usize> = boundaries
        .iter()
        .copied()
        .filter(|at| *at >= lo && *at <= hi)
        .collect();
    (!line.is_empty()).then_some(line)
}

/// The y of the row `pos` would render on: its own rect, or the nearest
/// laid byte before it — unless a line terminator intervenes (`pos` then
/// opens a virtual row no rect covers).
fn row_y(component: &MarkdownComponent, pos: usize) -> Option<f32> {
    if let Some(rect) = component.rect_of(pos) {
        return Some(rect.y0);
    }
    let text = component.doc.text();
    let mut probe = pos;
    while probe > 0 {
        probe -= 1;
        if !text.is_char_boundary(probe) {
            continue;
        }
        if text[probe..pos].contains('\n') {
            return None;
        }
        return component.rect_of(probe).map(|rect| rect.y0);
    }
    None
}

// ----- rendered-mode deletion / Enter / Tab (task 6) -----

/// Backspace/Delete in the rendered modes: with a selection, delete it;
/// otherwise delete the adjacent visible cluster (the bytes between the
/// neighboring visible boundaries). At a block's first/last visible
/// offset there is no neighbor inside the block — the key joins the
/// adjacent blocks instead (`join_blocks`, one Transform group); with no
/// adjacent block the key is a no-op.
pub(crate) fn delete_visible(component: &mut MarkdownComponent, forward: bool) {
    if let Some(sel) = component.selection.clone() {
        component.apply_kind(TextEdit::delete(sel), GroupKind::Replace);
        return;
    }
    let caret = component.cursor();
    let boundaries = component.doc.visible_boundaries_of_own_block(caret);
    let neighbor = if forward {
        next_visible(&boundaries, caret)
    } else {
        prev_visible(&boundaries, caret)
    };
    match neighbor {
        Some(at) => {
            let range = if forward { caret..at } else { at..caret };
            component.apply_kind(TextEdit::delete(range), GroupKind::Deleting);
        }
        None => {
            let text = component.doc.text().to_owned();
            let result = join_blocks(&component.doc, &text, caret, forward);
            if result.edits.is_empty() {
                return; // no adjacent block: nothing to join
            }
            component.apply_group(
                result.edits,
                GroupKind::Transform,
                result.caret,
                result.anchor,
            );
        }
    }
}

/// Enter in the rendered modes: the structured `split_block` (Shift gives
/// the soft break; a list item inherits marker + indent, an empty item
/// exits the list, a paragraph splits hard). The doc-end caret — past the
/// last block's span over a trailing terminator — splits the last block,
/// the same block the end caret belongs to everywhere else.
pub(crate) fn enter(component: &mut MarkdownComponent, soft: bool) {
    let mut at = component.cursor();
    if component.doc.block_at(at).is_none() {
        if let Some(last) = component.doc.blocks().last() {
            if at > last.span.end {
                at = last.span.end;
            }
        }
    }
    let text = component.doc.text().to_owned();
    let result = split_block(&component.doc, &text, at, soft);
    if result.edits.is_empty() {
        return;
    }
    component.apply_group(
        result.edits,
        GroupKind::Transform,
        result.caret,
        result.anchor,
    );
}

/// Tab in the rendered modes: inside a list item the structured
/// indent/outdent runs (one marker-width unit per line; a depth-0 outdent
/// without indent strips the marker). Outside a list, plain Tab keeps the
/// Plan D indent insert and Shift+Tab removes one indent unit off the
/// line's leading whitespace.
pub(crate) fn tab(component: &mut MarkdownComponent, shift: bool) {
    let caret = component.cursor();
    let text = component.doc.text().to_owned();
    let result = indent_item(&component.doc, &text, caret, shift);
    if !result.edits.is_empty() {
        component.apply_group(
            result.edits,
            GroupKind::Transform,
            result.caret,
            result.anchor,
        );
        return;
    }
    if !shift {
        let indent = indent_style(&text, component.source(), caret);
        insert_with_kind(component, &indent, GroupKind::Typing);
        return;
    }
    outdent_line(component, caret);
}

/// Shift+Tab outside a list: strip one indent unit (a tab, or up to four
/// spaces, following the line's own style) off the caret line's leading
/// whitespace; a line without indent is left alone.
fn outdent_line(component: &mut MarkdownComponent, caret: usize) {
    let text = component.doc.text().to_owned();
    let line = component.source().line_of(caret);
    let Some(range) = component.source().line_range(line) else {
        return;
    };
    let bytes = text.as_bytes();
    let leading = bytes[range.clone()]
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(range.len());
    if leading == 0 {
        return;
    }
    let unit = if bytes[range.start] == b'\t' {
        1
    } else {
        leading.min(4)
    };
    let edit = TextEdit::delete(range.start..range.start + unit);
    component.apply_kind(edit, GroupKind::Deleting);
}

// ----- input snapping + LivePreview focus (task 6 / task-5 deferral) -----

/// Input snapping (Char / IME commit / paste): a collapsed caret resting
/// on invisible bytes (markers) or in a block gap snaps to the nearest
/// visible offset, forward preferred, so typing always lands where the
/// reader sees the caret. Public `set_cursor`/`select` keep their
/// raw-offset contract; only the input paths snap.
pub(crate) fn snap_caret_visible(component: &mut MarkdownComponent) {
    if component.mode() == Mode::Source || component.selection.is_some() {
        return; // Source keeps raw offsets; a selection defines its own range
    }
    let caret = component.cursor();
    let boundaries = component.doc.visible_boundaries_in_block(caret);
    if boundaries.binary_search(&caret).is_ok() {
        return;
    }
    let snapped = nearest_visible(&boundaries, caret, true);
    if let Some(state) = component.editing.as_mut() {
        state.caret = snapped;
    }
}

/// LivePreview focus tracking (the task-5 deferral): only edits used to
/// re-mark the layout, so a caret-only move across blocks left the
/// previous focus block in source form. Compare the block the current
/// focus picks against the one the laid layout shows as source lines (its
/// `SourceBlock` content IS the focus mark) and re-mark when they differ;
/// moves inside the same block skip the re-lay. Other modes: no-op.
pub(crate) fn focus_moved(component: &mut MarkdownComponent) {
    if component.mode() != Mode::LivePreview || component.editing.is_none() {
        return;
    }
    let focus = current_focus(component);
    let now = focus_block_index(&component.doc, focus.start);
    let laid = component
        .layout
        .blocks
        .iter()
        .position(|block| matches!(block.content, BlockContent::SourceBlock(_)));
    if now != laid {
        component.needs_layout = true;
    }
}

/// The editing focus: the selection, else the collapsed caret.
fn current_focus(component: &MarkdownComponent) -> Range<usize> {
    component
        .selection
        .clone()
        .unwrap_or_else(|| component.cursor()..component.cursor())
}

/// The doc-end caret rule (the task-5 deferral, component side): a
/// document ending in a line terminator leaves the caret past the last
/// block's span, and no block contains it — layout would focus nothing
/// and render the document fully rendered. The end caret belongs to the
/// LAST block: pin the block-picking focus start onto its final byte (the
/// layout's focus rule only reads contained offsets) so the block lays as
/// source lines. Only the focus range moves — the caret itself is
/// untouched.
pub(crate) fn clamp_focus_start(doc: &Document, focus: &mut Range<usize>) {
    let Some(last) = doc.blocks().last() else {
        return;
    };
    if focus.start > last.span.end && doc.block_at(focus.start).is_none() {
        focus.start = last.span.end.saturating_sub(1).max(last.span.start);
    }
}
