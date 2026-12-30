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
| `mode` | `'rendered'` | `'rendered'` \| `'source'` |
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
`onScrollChange(y)` · `onFontError(err)`.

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
