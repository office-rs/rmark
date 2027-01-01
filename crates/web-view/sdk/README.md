# @office-rs/rmark

Rmark markdown viewer SDK — WebAssembly + WebGPU, with an automatic
CPU (vello_cpu) fallback. One kernel, two targets: the browser canvas
renders exactly what the native rmark kernel lays out (the golden digest
suite pins that).

- `@office-rs/rmark` — the full entry.
- `@office-rs/rmark/view` — the `/view` entry: same read-only API,
  backed by a wasm build made with `--no-default-features` (the
  small-volume delivery for hosts that never edit or export; editor
  methods live on `RmarkEditor` in the full entry, PDF export on
  `RmarkExporter`).
- `@office-rs/rmark/file` — the standalone markdown-file entry (pure
  TS, no wasm): byte-exact decode/encode, the dominant-EOL probe, and
  the open/save pickers. See "Files" below.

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

## Files (`@office-rs/rmark/file`)

The standalone file entry (Plan F) — pure TypeScript, never touches the
SDK core or the wasm, so it bundles on its own. Byte-exact: decode →
encode reproduces the original file bytes exactly, BOM or not; line
endings are never normalized (the caller owns the EOL policy).

```ts
import {
  decodeMarkdown, encodeMarkdown, dominantEol,
  pickMarkdownFile, pickSaveTarget, writeMarkdown,
} from '@office-rs/rmark/file';

const picked = await pickMarkdownFile();     // File System Access API,
// with a plain <input type=file> fallback (handle is null there)
if (picked) {
  // picked: { text, bom, eol, handle, name }
  editor.loadSource(picked.text);
  editor.markSaved();
  await writeMarkdown(picked.handle, picked.name, editor.source(), picked.bom);
}

const target = await pickSaveTarget('notes.md');  // save-as (null = no API)
await writeMarkdown(target, 'notes.md', editor.source(), picked?.bom ?? false);
// writeMarkdown: with a handle writes in place; with null it degrades to
// a download copy (browsers without the File System Access API).
```

Browsers have no file watching: external-change merge and autosave-to-
disk are native-host features; web hosts save manually, autosave into
an already-open `FileSystemFileHandle`, and guard with `beforeunload`.
Design notes: `docs/design/06-file-format-paste.md` §7.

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
  the kernel (`Rmark.init` with `editable: true`, or `initEditor`,
  resolves to an `RmarkEditor`).
- IME composition is supported on all platforms via a transparent
  `<textarea>` layer positioned at the caret every frame (Chinese,
  Japanese, Korean composition renders inline at the caret with a
  composition underline; committing inserts exactly once).
- Plain-text clipboard: Ctrl/Cmd+C copies, X cuts (copy + delete), V
  pastes through the kernel; line endings of pasted text follow the
  document's dominant style.
- HTML paste (Plan F): when the clipboard carries `text/html` — via the
  `paste` event or `paste()` reading `navigator.clipboard.read()` — the
  kernel converts it with `rmark-html` and inserts the markdown instead
  of the plain text (when the conversion is non-empty and differs from
  the plain text). Without the HTML flavor the plain text pastes as
  before. (Full entry only — `/view` has no editing.)
- Undo groups: 500 ms of continuous typing coalesces; paste, IME
  commits, selection replaces and deletes each form their own group.
- The host persists the text: watch `onChange` and save `source()`
  yourself; `isDirty()` / `markSaved()` track the save point, and
  `reload(text)` swaps the source wholesale (history cleared).
- `onCaretChange` reports the caret rectangle (viewport CSS px) whenever
  it moves — useful for status bars; it is also on the read-only API
  (reports `null` until editing is on).

## PDF export (full entry)

`exportPdf` ships only in the full entry (`@office-rs/rmark`); the
`/view` entry has no export — its type surface never names `exportPdf`
(a call there throws "use the full entry"). The instance types:
`Rmark.init` in the full entry resolves to an `RmarkExporter` (`Rmark`
plus `exportPdf`), and an editable init resolves to an `RmarkEditor`,
which carries it too.

```ts
const bytes = await viewer.exportPdf({
  pageSize: 'a4',            // 'a4' | 'letter' | { width, height } (px @96dpi)
  margins: { left: 40 },     // per-field overlay (defaults: 96 top/bottom, 72 sides)
  theme: 'light',            // 'light' | 'dark'
  pageNumbers: true,         // the `n / total` footer on every page
  title: 'Report',           // the PDF /Title metadata (never a date)
});
// bytes: Uint8Array — the whole PDF file; saving it is the host's job:
const blob = new Blob([bytes], { type: 'application/pdf' });
```

Every option is optional; the wasm side applies its defaults (A4, the
margins above, the light theme, page numbers on, no title). The export
always uses the instance's CURRENT source text and the registered
fonts, so the pages match the screen.

**Images**: by default `exportPdf` first fetches the document's image
urls through the instance's `imageLoader` (the same flow the view uses,
including relative-url resolution against `imageBase`) and hands the
bytes to the export engine, so images embed into the PDF.
`embedImages: false` skips that prefetch and exports with whatever the
instance already holds. CPU-fallback instances cannot hold image
brushes, so their exports draw image placeholders regardless.

**Fonts**: the export never discovers system fonts. Exporting without
any registered font throws `no fonts registered` — set fonts up first
(the `fonts` / `fontSlices` init options, or `registerFont`). Font
bytes registered through the SDK feed the export engine automatically
(deduplicated), so the PDF embeds the same faces the view shapes with.

The export is deterministic: identical source, options, fonts and
images encode to identical bytes (the metadata carries the title only,
never a date).
