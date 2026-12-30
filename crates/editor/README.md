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
  whitespace run).

Consumed by `rmark-component` behind its `editing` feature; adapters and
hosts never depend on this crate directly. Design notes:
`docs/design/04-editing-kernel.md`.
