# rmark-component

MarkdownComponent：只读交互门面（事件、选区、滚动、图片、渐进布局）。

状态：Phase 1 无头内核已落地。

## Editing (Plan D)

Editing ships behind the `editing` feature (default on): every keystroke
is a `TextEdit` applied to `rmark_doc::Source`'s text — replace_range,
rebuilt `Source` (fresh line index), full reparse, source-mode relayout,
repaint. The surface:

- `set_editable(on)` / `is_editable` (Plan E: on no longer forces source
  mode — all three modes are editable).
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

## Structured transforms + modes (Plan E)

- `execute(Transform) -> bool` — one entry for the toolbar commands:
  `Bold` / `Italic` / `Strike` / `Code` / `Link { url, title }` /
  `Heading(Option<u8>)` / `BulletList` / `OrderedList` / `TaskList` /
  `Blockquote` / `CodeBlock { lang }` / `HorizontalRule` /
  `Image { url, alt }` / `InsertTable { rows, cols }` / `InsertTableRow`
  / `InsertTableColumn` / `DeleteTableRow` / `DeleteTableColumn` /
  `Indent` / `Outdent`. Dispatches the pure `rmark-editor::transforms`
  kernel against the current selection (inline kinds) or the selection
  start (block kinds) and applies the result as ONE undo group
  (`GroupKind::Transform`, never merged with typing). Returns false —
  touching nothing — when not editable, the result is empty, or a
  wrapping transform is aimed at a caret with no inline content around
  it.
- `format_state() -> FormatState` / `on_format_change(cb)` — the
  formatting under the caret / across the selection (`bold`, `italic`,
  `strike`, `code`, `link`, `heading`, `list`, `task`, `quote`,
  `code_block`, `in_table`). Inline booleans aggregate "all": every
  covered visible text leaf must carry the property; a mixed or missing
  link collapses to `None`; a collapsed caret reads its own inline path,
  block properties read the caret's / selection-start's block. Fired
  right after every caret report (selection moves and edits both).
- Editing works in all three modes (F-6). Source keeps the Plan D
  raw-text semantics; Rendered / LivePreview walk VISIBLE offsets only —
  marker bytes (`**`, `- `, `> `) are never caret stops, Backspace /
  Delete never eat markers, Enter / Tab dispatch the block semantics
  (`split_block` / `indent_item`), block-edge deletes join via
  `join_blocks`; typing at an invisible caret snaps to the nearest
  visible offset first.
- `set_mode(Mode)` — `Rendered` / `Source` / `LivePreview`; the
  LivePreview focus (the caret's or selection start's top-level block)
  lays as source lines while everything else stays rendered (layout
  reads `LayoutOptions.focus`; moving the focus between blocks re-lays
  only two blocks).

See `docs/design/05-structured-editing.md` for the full design.
