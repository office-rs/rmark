# rmark-web-app AGENTS.md

The Vite + Vue 3 reference host (spec §5.13). Private demo — never a
library. It wires `@office-rs/rmark` (the SDK), the font-runtime vite
plugin channel, and the chrome (outline / top bar / status / drop).

## Layout

- `src/lib/` — pure logic (loadSource resolution, outline tree,
  host theme) under vitest.
- `src/composables/useRmark.ts` — the single Rmark instance + state refs.
- `src/components/` — chrome; `MarkdownView.vue` owns mounting and the
  copy-code hover (host-side hitTest + rectOf → floating button).
- `src/config/fonts.ts` — font channel: vite plugin manifest only
  (appendix C-1, channel 2 — the Pages demo never touches a CDN).

## Conventions

- The canvas's own rendering/scroll is the kernel's; the chrome never
  reads canvas pixels — state comes from the SDK callbacks and methods.
- All listener-based chrome uses the SDK's abort wiring or Vue lifecycle;
  the drop overlay attaches window listeners in onMounted only.
- Port 8090 (rword's host owns 8080).

## Commands

```bash
npm run build:sdk   # wasm-pack both builds + tsc + dist assembly (run first)
npm run dev         # vite on :8090 — SDK transpiled from TS sources
npm run test        # vitest (lib logic)
npm run type-check  # vue-tsc --noEmit
npm run smoke:nogpu # headless Chrome CPU-fallback smoke (needs build first)
```

Dev serves the SDK's TS sources via aliases (`@office-rs/rmark`,
`@office-rs/rmark/outline`) — no dist round-trip; rebuild wasm only when
the Rust crate changed.
