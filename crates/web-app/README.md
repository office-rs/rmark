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
  run in every mode, Ctrl+Z/Y undo/redo, and Ctrl+S marks the save
  point (the status bar shows a • 未保存 dot and the caret 行:列; real
  persistence is Plan F).
- Outline pane with scroll-following active heading and click-to-jump.
- Open a local `.md`, drag-and-drop, or load from a URL (`?url=`).
- Copy-code button over code blocks (host-side hover affordance).
- Selection + copy with both text flavors (plain + markdown source).
- Status bar: mode, dirty dot, revision, caret line:col, selection size,
  CPU-fallback badge.

## Fonts

Slice-mode via the `@office-rs/font-runtime` vite plugin and the
`@office-rs/fonts-notosans` / `@office-rs/fonts-notosanscjksc` npm
asset packages — the demo is fully self-hosted, no CDN.

## Deploy (GitHub Pages)

`npm run build:pages` builds with `--base=/rmark/` into `dist/`; the
Pages workflow (Plan B Task 9) automates it.
