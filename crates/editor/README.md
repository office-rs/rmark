# rmark-editor

The editing kernel (layer 5, spec §5.12 + appendix E-1): the operations
on the document's text — it holds **no text itself** (the text lives in
`rmark_doc::Source`); std-only, zero dependencies.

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
