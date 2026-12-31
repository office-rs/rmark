# rmark-editor

The editing kernel (layer 5, spec §5.12 + appendix E-1): the operations
on the document's text — it holds **no text itself** (the text lives in
`rmark_doc::Source`); std-only. The one external dependency is `similar`
(the three-way merge's line diffs — an external crate, so the layer edge
stays workspace-clean).

- `TextEdit { range, text }` + `apply_edit` — the single edit unit and
  its inverse-producing application (char-boundary / range checks; the
  buffer is untouched on error).
- `History` — undo as groups of inverse `TextEdit`s with input
  coalescing: typing/backspace/delete runs merge within a rolling
  500 ms window while touching the running caret; selection replace,
  paste, IME commit and everything else always open a fresh group; any
  record after an undo drops the redo stack. A group's `inverse` applies
  left-to-right (newest record first), its `redo` the reverse; the
  caller owns the text, so `undo_done` / `redo_done` hand the produced
  inverses back (in application order — History stores them
  application-ready).
- `motion` — cursor-movement pure functions over source text: char steps
  (emoji/surrogate safe, non-boundary offsets snap), word starts (ASCII
  runs; one CJK char per stop), line bounds (LF and CRLF), and the
  double-click unit (`word_range_at`: ASCII word, CJK char, or
  whitespace run). Rendered-mode caret stops: `next_visible` /
  `prev_visible` / `nearest_visible` over a block's visible boundaries.
- `apply_edits(&mut String, &[TextEdit])` — a batch as one
  all-or-nothing step: everything validates first (any bad/overlapping
  range leaves the text untouched), then edits apply sorted by
  DESCENDING `range.start` (later edits never shift earlier offsets),
  returning inverses that rewind the whole application left-to-right.

## Structured transforms (`transforms`, Plan E)

Pure functions over `(doc: &Document, text: &str, target, args…)` →
`TransformResult { edits, caret, anchor }` (caret/anchor against the
TRANSFORMED text; `anchor: None` = collapsed caret). Structured
operations are source transforms (spec §5.12): compute the bytes, apply,
one undo group.

Inline (selection target): `toggle_inline` (bold/italic/strike — wrap or
unwrap a same-kind node, delimiter follows the block's majority
spelling), `toggle_code_span` (fence = longest backtick run + 1),
`wrap_link` (`[sel](url "title")`; empty → `[](url)`), plus
`delimiter_for` (block-majority delimiter lookup).

Block (selection-start target): `set_heading` (first-line prefix only;
setext converts to ATX), `toggle_list` (marker borrows an adjacent
list's spelling + numbering; exit strips prefixes and blank-line
separates), `toggle_blockquote` (`> ` per line after indent),
`make_code_block` (fence ≥ 3, longest-run + 1), `insert_horizontal_rule`,
`insert_image`, `insert_table`, `table_insert_row` / `table_insert_column`
/ `table_delete_row` / `table_delete_column` (append/remove cells —
NEVER re-align a table), `indent_item` (marker-width; depth-0 outdent
drops the marker).

Block-edit semantics behind Enter/Backspace/Tab (F-3): `split_block`
(Enter — item/quote/paragraph continuation, soft break) and `join_blocks`
(Backspace/Delete at a block edge — strips the separator newline and the
neighbor's prefix).

**Minimal-write convention** (spec §4.4): a transform writes only the
bytes its semantics require — it follows the file's existing style
(majority delimiters, neighbor markers/numbering, indent widths), keeps
lists tight/loose, and every table-driven test additionally asserts that
every byte OUTSIDE the target block is unchanged. Fixing a transform
means keeping those assertions green.

Consumed by `rmark-component` behind its `editing` feature; adapters and
hosts never depend on this crate directly. Design notes:
`docs/design/04-editing-kernel.md` (kernel) and
`docs/design/05-structured-editing.md` (transforms, modes, FormatState).

## Format (`format`, Plan F)

Explicit formatting (appendix G-3): `FormatOptions { tables, lists,
emphasis }` (default all on; each rule reads only its own switch), over
`format_block(doc, text, at, opts)` — the caret's TOP-LEVEL block — or
`format_document(doc, text, opts)`. Three rules:

1. **Tables** — every row unified to `| a | b |`, cells padded to the
   column's max display width (CJK counts 2 by East-Asian-Width W/F, a
   self-written interval table), the separator row padded to the same
   width with `---` / `:--` / `--:` / `:-:` per alignment. Ragged rows
   keep their extra cells and fill the missing ones; an escaped `\|` is
   never a separator.
2. **Lists** — one list, one marker (the first item's character wins);
   ordered lists renumber sequentially.
3. **Emphasis** — `__` → `**`, `_` → `*` (block-majority spelling, the
   minimal-write convention).

**Invariant — "the layout digest is equal"**: a format pass touches
whitespace and delimiter bytes only, so the RENDERING must be
byte-identical before and after. The pinned golden `layout_digest` folds
source byte offsets, which realignment legally shifts — compare with
`rmark_layout::layout_digest_visible` instead (it neutralizes the
flat→source map and footnote backref offsets; the component runs this
check on every golden fixture; the function never feeds a baseline).
Known debt: caret/anchor byte offsets come back LITERALLY (no offset
mapping) — see perf-baseline's debt list.

## Merge (`merge`, Plan F)

`three_way(saved, current, incoming, context_lines) -> Result<Vec<TextEdit>, Conflict>`
(appendix G-2): the external-change merge. Two line diffs against the
same base — `saved → current` (local) and `saved → incoming` (external)
— both in saved coordinates, so nothing depends on the History having
tracked the local work. `TextDiff::from_lines` keeps terminators inside
their lines, so CRLF text flows through without normalization and the
replacement payloads are the incoming lines joined verbatim.

- **Margin**: a local interval widens by `context_lines` (the component
  passes 1) on each side BEFORE the intersection check — overlapping, or
  within one line of each other, is a `Conflict` (nothing is produced,
  nothing anywhere is touched); a two-line gap merges.
- **Local pure insertions never conflict** (Task 3 ruling): an insertion
  claims no saved line — it cannot collide, it only displaces what sits
  below, which the byte-shift mapping accounts for. Conflicts can only
  come from replace/delete on both sides.
- **Mapping**: disjoint external changes map into current coordinates by
  the accumulated byte displacement of the local changes above them;
  the result is `TextEdit`s against the CURRENT text — applying them
  all-or-nothing carries the external change plus every local edit.
- `Conflict { saved_lines, local_lines, incoming_lines }` — line indices
  in the saved snapshot's coordinates; the local interval INCLUDES the
  margin; the first colliding pair wins (lowest external block, then
  lowest local block).

Bench: `cargo bench -p rmark-editor --bench merge`
(`merge_three_way_1mb`, target ≤ 50 ms — numbers in
`docs/design/perf-baseline.md`).
