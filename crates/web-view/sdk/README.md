# @office-rs/rmark

Rmark markdown viewer SDK — WebAssembly + WebGPU, with an automatic
CPU (vello_cpu) fallback. One kernel, two targets: the browser canvas
renders exactly what the native rmark kernel lays out (the golden digest
suite pins that).

- `@office-rs/rmark` — the full entry.
- `@office-rs/rmark/view` — the `/view` entry: same API, backed by a
  wasm build made with `--no-default-features` (the small-volume
  delivery for hosts that never edit; both builds are identical in
  phase 1, editor methods arrive on `RmarkEditor` in phase 2).

## Browser requirements

WebGPU: Chrome / Edge 113+. Without WebGPU the SDK falls back to a CPU
rasterizer automatically (whole-viewport software raster, 8M-pixel cap,
image placeholders). `cpuFallback: false` turns the fallback into a hard
error.

## Quick start

Render-only hosts:

```ts
import { Rmark } from '@office-rs/rmark/view';

const viewer = await Rmark.init(document.getElementById('root'));
await viewer.loadSource('# Hello\n\nworld');
```

Hosts that will edit (phase 2 keeps the same init; today both entries
are read-only):

```ts
import { Rmark } from '@office-rs/rmark';

const viewer = await Rmark.init(el, {
  mode: 'rendered',
  theme: 'dark',
  progressive: 'idle',
  onLinkClick: (t) => {
    if (t.kind === 'url') window.open(t.url, '_blank', 'noopener');
  },
});
await viewer.loadSource(markdownText);
```

## Options (`Rmark.init(el, opts)`)

| Option | Default | Meaning |
|---|---|---|
| `mode` | `'rendered'` | `'rendered'` \| `'source'` \| `'live-preview'` (blend: the editing-focus block lays as source — without a focus, everything renders) |
| `theme` | `'light'` | `'light'` \| `'dark'` \| partial theme JSON |
| `progressive` | `'idle'` | viewport-first layout + idle backfill (`'off'` = lay everything at once) |
| `showFrontmatter` | `false` | show the YAML/`+++` frontmatter block |
| `showHtmlBlocks` | `false` | show raw HTML blocks |
| `cpuFallback` | `true` | CPU raster when WebGPU is unavailable |
| `fontSlices` | `{ manifests: [], includeDefaultNoto: false, preloadCommon: true }` | slice-mode fonts; `null` = flow off |
| `fonts` | `[]` | whole-font channel: `{url}` or `{data}`, registered in order before the first frame |
| `imageBase` | `document.baseURI` | base for relative image urls |
| `imageLoader` | `fetch` | `(url) => Promise<Uint8Array \| null>` (null = failure) |

## Callbacks

`onChange(revision)` · `onOutlineChange(items)` ·
`onSelectionChange([start, end] | null)` · `onLinkClick(target)` ·
`onImageStateChange(url, state, error?)` · `onLayoutComplete()` ·
`onScrollChange(y)` · `onFontError(err)` · `onFormatChange(state)`
(full entry only — the format state under the caret / selection).

All callbacks are deferred (microtask; `onLayoutComplete` macrotask) —
calling instance methods from inside one is safe.

## Fonts

The SDK defaults to **zero network**: a bare `init` loads nothing and
renders with the kernel's fallback. Three slice channels, one per
family:

1. **CDN opt-in** — `fontSlices: { includeDefaultNoto: true }` loads the
   family Noto manifest from jsDelivr.
2. **vite plugin + npm asset packages** (self-hosted demos) —
   `@office-rs/font-runtime/vite` with `@office-rs/fonts-notosans` /
   `@office-rs/fonts-notosanscjksc`; pass the plugin's manifest URL via
   `fontSlices.manifests`.
3. **Self-sliced manifests** — your own slice manifests in
   `fontSlices.manifests`.

Whole fonts ride the separate `fonts` channel (`{url}` fetch or `{data}`
bytes). Slices arriving after `loadSource` register and re-lay the
document in the background — the first frame never waits on fonts.

## Copy & selection

The canvas owns keyboard focus (`tabIndex=0`). Drag-select / Ctrl+A /
Shift+arrows set a source selection; the `copy` event delivers both
`text/plain` (visible text) and `text/markdown` (raw source).
`selectedText()` / `selectedSource()` are available to hosts too.

## CPU fallback notes

No WebGPU → the CPU target rasterizes the whole viewport with vello_cpu
(downscaled above 8M pixels, blitted back up). Images cannot be drawn on
this path (`provideImage` reports `false`) — blocks stay as placeholder
boxes with alt text.

## License

Apache-2.0

## Editing (full entry)

Editing ships only in the full entry (`@office-rs/rmark`); the `/view`
build has no editing at all — `Rmark.init(el, { editable: true })` there
throws ("use the full entry"), and its type surface has no editor API.

```ts
import { initEditor } from '@office-rs/rmark';

const editor = await initEditor(el, { mode: 'source' });
editor.focus();                       // the transparent input layer
editor.loadSource('# hello');
editor.setEditable(true);
// editor.undo() / redo() / cursor() / setCursor() / select() /
// reload() / isDirty() / markSaved() / isComposing() / cut() / paste()
```

### Structured transforms

The editor carries toolbar-style commands, each applied to the current
selection / caret as ONE undo group and returning `false` when refused
(not editable, or the transform has no target — e.g. bold on a bare
caret in empty space):

```ts
editor.bold(); editor.italic(); editor.strike(); editor.code();
editor.link('https://example.com', 'Example');   // title optional
editor.heading(2); editor.heading(null);          // null clears the level
editor.bulletList(); editor.orderedList(); editor.taskList();
editor.blockquote(); editor.codeBlock('rust');    // lang optional
editor.horizontalRule();
editor.image('/p.png', 'alt');                    // alt optional
editor.insertTable(3, 2);
editor.insertTableRow(); editor.insertTableColumn();
editor.deleteTableRow(); editor.deleteTableColumn();
editor.indent(); editor.outdent();
```

`formatState()` / `onFormatChange(state)` report the formatting under
the caret / across the selection:

```ts
const s = editor.formatState();
// { bold, italic, strike, code, link, heading, list, task, quote,
//   codeBlock, inTable } — e.g. { bold: true, heading: 2,
//   list: 'ordered', link: null, task: null, ... }
```

Inline booleans aggregate "all" over the selection (every covered leaf
must carry the property; a mixed or missing `link` collapses to `null`).

### Modes

`mode` is a layout policy (`'rendered' | 'source' | 'live-preview'`);
editing works in all three, and `setEditable(true)` no longer forces
source mode. `setMode(mode)` switches at runtime (and updates the
instance's `mode` option):

- `'rendered'` — laid from the tree; editable = WYSIWYG.
- `'source'` — one line per source row (the Plan D behavior,
  unchanged).
- `'live-preview'` — laid from the tree, but the FOCUS block (the
  caret's or selection start's top-level block) lays out as source
  lines; moving the focus between blocks re-lays only the two blocks.

Editing semantics follow the mode. In `'rendered'` / `'live-preview'`
the caret stops only on VISIBLE offsets — marker bytes (`**`, `- `,
`> `) are never caret stops; Backspace/Delete delete one visible
cluster and never eat markers (block-edge deletes join with the
neighbor block, stripping its prefix); Enter continues the block
(list items carry the marker, ordered numbering increments, quotes get
`> `, empty item = exit the list; Shift+Enter = soft break); Tab
indents a list item by marker width (Shift+Tab outdents; depth-0
outdent drops the marker). Typing, IME commits and paste at an
invisible caret snap to the nearest visible offset first. `'source'`
keeps raw byte semantics: every offset stops the caret, Enter inserts
one line ending, Backspace/Delete delete raw chars, Tab inserts
line-style indent.

- `editable: true` starts in source mode; every keystroke goes through
  the kernel (`RmarkEditor.init` resolves to an `RmarkEditor`).
- IME composition is supported on all platforms via a transparent
  `<textarea>` layer positioned at the caret every frame (Chinese,
  Japanese, Korean composition renders inline at the caret with a
  composition underline; committing inserts exactly once).
- Plain-text clipboard: Ctrl/Cmd+C copies, X cuts (copy + delete), V
  pastes through the kernel; line endings of pasted text follow the
  document's dominant style.
- Undo groups: 500 ms of continuous typing coalesces; paste, IME
  commits, selection replaces and deletes each form their own group.
- The host persists the text: watch `onChange` and save `source()`
  yourself; `isDirty()` / `markSaved()` track the save point, and
  `reload(text)` swaps the source wholesale (history cleared).
- `onCaretChange` reports the caret rectangle (viewport CSS px) whenever
  it moves — useful for status bars; it is also on the read-only API
  (reports `null` until editing is on).
