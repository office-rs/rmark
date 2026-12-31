# rmark-web-app

The rmark reference host: a Vite + Vue 3 single-page viewer over
[`@office-rs/rmark`](../web-view/sdk) — the same SDK a production host
would embed.

## Run

```bash
npm install
npm run build:sdk   # once (builds both wasm products + SDK dist)
npm run dev         # http://localhost:8090
```

## Features

- Rendered / Source mode toggle; light / dark theme (canvas + chrome).
- Formatting toolbar (Plan E): B / I / S / inline code / link (URL
  prompt) · H1–H3 · bullet / ordered / task lists · quote / code block ·
  hr / image / 2×2 table · in-table row/column ops; button states mirror
  the kernel's FormatState (`onFormatChange`). The three-state mode
  selector (渲染 / 实时预览 / 源码) disables 实时预览 while read-only.
- Editing (Plan D + E): the viewer starts editable — the 编辑/只读
  toolbar button toggles it, typing works in source mode with IME
  support (transparent input layer at the caret), structured transforms
  run in every mode, Ctrl+Z/Y undo/redo, and Ctrl+S saves (the status
  bar shows a • while dirty plus the caret 行:列).
- Outline pane with scroll-following active heading and click-to-jump.
- Open a local `.md`, drag-and-drop, or load from a URL (`?url=`).
- Export PDF (Plan G): the top bar's 导出 PDF button runs the SDK's
  `exportPdf` (A4 + kernel default margins, `n / total` page footers,
  title = the file stem or `document`, document images prefetched and
  embedded) and downloads `<stem>.pdf` as a Blob. The button disables
  while the export runs; the wasm export is synchronous on the main
  thread once it starts.
- Copy-code button over code blocks (host-side hover affordance).
- Selection + copy with both text flavors (plain + markdown source).
- Status bar: file name, dirty dot, saved time (已保存 HH:MM), mode,
  revision, caret line:col, selection size, CPU-fallback badge.

## File workflow (Plan F)

打开 / 保存 / 另存为 / 自动保存 live in the top bar, over the SDK's
`@office-rs/rmark/file` entry:

- 打开 uses `showOpenFilePicker` when the browser has it, so the file
  keeps a handle and 保存 writes back in place — byte-exact: the UTF-8
  BOM and the dominant line endings survive every round-trip. Drag-drop
  and `?url=` have no handle; those record the BOM (via
  `decodeMarkdown`) but 保存 on them routes to 另存为.
- 另存为 (`pickSaveTarget`) writes with the current BOM and adopts the
  returned handle; cancelling is a no-op.
- 自动保存 (on by default) debounces edits by 800 ms and writes only
  while still dirty AND a handle exists; programmatic loads never arm it.
- 离开守卫: `beforeunload` asks the browser to confirm while the
  document is dirty.

For machine acceptance, `window.__rmark.hostFile` (debug-only, Plan E
precedent) injects an OPFS `FileSystemFileHandle` — automation cannot
click the native picker dialog — plus `state()` and `saveNow()`.

## Fonts

Slice-mode via the `@office-rs/font-runtime` vite plugin and the
`@office-rs/fonts-notosans` / `@office-rs/fonts-notosanscjksc` npm
asset packages — the demo is fully self-hosted, no CDN.

## Deploy (GitHub Pages)

`npm run build:pages` builds with `--base=/rmark/` into `dist/`; the
Pages workflow (Plan B Task 9) automates it.
