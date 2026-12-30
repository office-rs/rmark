# rmark-component

MarkdownComponent：只读交互门面（事件、选区、滚动、图片、渐进布局）。

状态：Phase 1 无头内核已落地。

## Editing (Plan D)

Editing ships behind the `editing` feature (default on): every keystroke
is a `TextEdit` applied to `rmark_doc::Source`'s text — replace_range,
rebuilt `Source` (fresh line index), full reparse, source-mode relayout,
repaint. The surface:

- `set_editable(on)` (on switches to source mode) / `is_editable`.
- `apply(TextEdit) -> bool` — the single fallible edit entry; `undo` /
  `redo` / `can_undo` / `can_redo` (coalescing per appendix E-6: 500 ms
  typing runs merge, selection ops / paste / IME commits are their own
  groups).
- `cursor` / `set_cursor` / `select` (source byte offsets, char-boundary
  snapped); `caret_rect()` (viewport CSS px, resolves unrendered offsets
  like the virtual trailing line); `tick_blink` + blink-aware
  `needs_frame`; `reload` (swap source, clear history, clean, caret 0).
- `ViewEvent::{ImePreedit, ImeCommit, Paste}` and the extended `Key`
  (Char/Enter/Backspace/Delete/Tab/Escape) are **not** feature-gated —
  adapters translate them identically in every build.
- `on_caret_change` reports the caret rectangle (un-gated; read-only
  hosts see `null` until editing turns on).

Without the feature the methods above do not exist at compile time and
`set_editable` keeps returning false (the Plan A contract). See
`docs/design/04-editing-kernel.md` for the full design.
