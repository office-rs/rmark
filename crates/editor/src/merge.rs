//! Three-way line merge (Plan F, spec appendix G-2): the external-change
//! merge. Two line diffs are taken against the same base — the saved
//! snapshot: `saved → current` (the local edits) and `saved → incoming`
//! (the external changes), so nothing depends on the history having
//! tracked the local work. Colliding line intervals (overlapping, or
//! within the one-line margin) refuse the merge; disjoint ones are mapped
//! from saved coordinates into the current text as [`TextEdit`]s.

use std::ops::Range;

use similar::{DiffTag, TextDiff};

use crate::text_edit::TextEdit;

/// A refused merge (appendix G-2): an external change collided with a
/// local change. All ranges are line indices in the saved snapshot's
/// coordinates. `local_lines` is the colliding local interval WITH its
/// `context_lines` margin (the widened interval is what made the check
/// fail, so it is what the host sees); `incoming_lines` points at the raw
/// external lines (external intervals never carry a margin); `saved_lines`
/// is their union span. The first colliding pair wins — both sides walk
/// the saved lines in order, so it is the lowest external block and, within
/// it, the lowest local block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub saved_lines: Range<usize>,
    pub local_lines: Range<usize>,
    pub incoming_lines: Range<usize>,
}

/// Merge the external `incoming` text into `current`, both described
/// against the common base `saved` (the text at the last save point).
/// Returns the [`TextEdit`]s against the CURRENT text — applying them
/// all-or-nothing produces a text that carries the external change and
/// every local edit — or the first [`Conflict`]. On `Err` nothing is
/// produced, so nothing anywhere is touched.
///
/// The merge is line-based and byte-faithful: `TextDiff::from_lines`
/// keeps every line's terminator inside its line, so CRLF text flows
/// through without normalization — the replacement payloads are the
/// incoming lines joined verbatim.
///
/// Margin rule (appendix G-2, Review Focus 3): a local interval widens by
/// `context_lines` lines on each side BEFORE the intersection check. An
/// external change one line away from a local change is a [`Conflict`];
/// a two-line gap merges; overlapping lines conflict likewise.
pub fn three_way(
    saved: &str,
    current: &str,
    incoming: &str,
    context_lines: usize,
) -> Result<Vec<TextEdit>, Conflict> {
    let local = TextDiff::from_lines(saved, current);
    let incoming = TextDiff::from_lines(saved, incoming);

    // The local change intervals in saved line coordinates: the ops that
    // consume saved lines (replace / delete). A pure local insertion
    // claims no saved lines — it cannot collide, it only shifts what sits
    // below it, which the mapping step below accounts for.
    let local_blocks: Vec<Range<usize>> = changed_blocks(&local);
    let incoming_blocks: Vec<Range<usize>> = changed_blocks(&incoming);

    // Widen the local intervals by the margin, then intersect. The end is
    // clamped to the saved line count so a conflict report never points
    // past the document.
    let total = local.old_slices().len();
    let expanded: Vec<Range<usize>> = local_blocks
        .iter()
        .map(|block| {
            block.start.saturating_sub(context_lines)..(block.end + context_lines).min(total)
        })
        .collect();
    for incoming_block in &incoming_blocks {
        if let Some(local_block) = expanded
            .iter()
            .find(|local_block| overlap(local_block, incoming_block))
        {
            return Err(Conflict {
                saved_lines: local_block.start.min(incoming_block.start)
                    ..local_block.end.max(incoming_block.end),
                local_lines: local_block.clone(),
                incoming_lines: incoming_block.clone(),
            });
        }
    }

    // Byte offset of every saved line boundary: line i starts at starts[i]
    // and starts[last] == saved.len(). The diff slices keep their
    // terminators, so their concatenation is exactly `saved` — the sums of
    // the slice lengths are the true byte offsets.
    let mut starts = Vec::with_capacity(local.old_slices().len() + 1);
    starts.push(0usize);
    for line in local.old_slices() {
        let next = starts.last().expect("seeded") + line.len();
        starts.push(next);
    }

    // Walk the external change blocks in saved line order and map each
    // into the current text. Every local change entirely above a block
    // shifts it uniformly: the accumulated byte displacement of those ops
    // moves the block's saved byte range into current coordinates.
    //
    // "Above" means: a consuming local change (replace / delete) must end
    // at or before the block's first line; a pure local insertion claims
    // no saved line and lands above the mapped position when its insertion
    // point is at or before it (the inserted lines appear before that line
    // in the current text). Local changes below the block shift nothing.
    let mut edits = Vec::new();
    for op in incoming
        .ops()
        .iter()
        .filter(|op| op.tag() != DiffTag::Equal)
    {
        let old_range = op.old_range();
        let at = old_range.start;
        let byte_shift: isize = local
            .ops()
            .iter()
            .filter(|local_op| {
                let span = local_op.old_range();
                if span.is_empty() {
                    span.start <= at
                } else {
                    span.end <= at
                }
            })
            .map(|local_op| {
                // The op's byte displacement: new lines joined minus old
                // lines joined. Non-negative for an insertion, negative
                // for a deletion.
                span_len(local.new_slices(), &local_op.new_range()) as isize
                    - span_len(local.old_slices(), &local_op.old_range()) as isize
            })
            .sum();
        // The shift only sums displacements of local changes above the
        // block, so the mapped offsets can never fall below zero.
        let map = |offset: usize| (offset as isize + byte_shift) as usize;
        // The payload is the incoming lines joined verbatim — terminators
        // included, so the text stays byte-faithful (CRLF included).
        let text: String = incoming.new_slices()[op.new_range()].concat();
        let edit = if old_range.is_empty() {
            // A pure external insertion lands at the mapped line boundary.
            TextEdit::insert(map(starts[at]), text)
        } else {
            TextEdit::replace(
                map(starts[old_range.start])..map(starts[old_range.end]),
                text,
            )
        };
        edits.push(edit);
    }
    Ok(edits)
}

/// The saved-line intervals the diff's replace / delete blocks claim.
/// Equal segments describe unchanged lines; insert claims none.
fn changed_blocks(diff: &TextDiff<str>) -> Vec<Range<usize>> {
    diff.ops()
        .iter()
        .filter(|op| matches!(op.tag(), DiffTag::Delete | DiffTag::Replace))
        .map(|op| op.old_range())
        .collect()
}

/// The joined byte length of `lines[range]`.
fn span_len(lines: &[&str], range: &Range<usize>) -> usize {
    lines[range.clone()].iter().map(|line| line.len()).sum()
}

/// Half-open overlap of two line intervals.
fn overlap(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}
