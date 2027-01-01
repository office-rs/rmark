# rmark-web-view AGENTS.md

Platform glue only: wasm-bindgen factories over `rmark-component`, a
WebGPU presentation target (vello replay + blit), and a CPU canvas
fallback (vello_cpu whole-viewport raster). No layout, no parsing, no
scene composition — the kernel owns all of it.

## Coordinates (appendix C-2)

- The component, the viewport size, and every event/hit/rect coordinate
  are **CSS px**.
- The canvas backing store and the GPU surface are **device px**
  (CSS × dpr).
- The dpr reaches the adapter via `setScaleFactor` and is applied at
  replay time (`replay_transformed(Affine::scale(scale))`) — the kernel
  never sees it. `MarkdownConfig.scale_factor` is stored but unused.

## Callback contract (appendix C-7)

JS functions live in `Rc<RefCell<Option<js_sys::Function>>>` slots (no
`Closure`; all DOM listeners are TS-side). Rust calls into the slots
immediately; the JS side MUST defer every payload to a microtask —
`onLayoutComplete` to a MACROtask (`setTimeout 0`): a microtask can drain
inside the wasm→JS→wasm export sandwich while the export still holds the
instance RefCell, and a re-entrant call panics (rword 2026-10-27).
Payloads are serde-built JSON strings parsed with `js_sys::JSON::parse`
(byte-stable, no f32 widening). The builders in `wasm_callbacks.rs` are
ungated and native-tested.

## WebGPU ordering contract (appendix C-4)

Probe the adapter FIRST; only then `create_surface` (a canvas accepts one
context type for its lifetime — binding before probing would strand the
CPU fallback), then `request_device`, configure, blit pipeline, vello
Renderer. Every failure rejects with Err(String). Failures BEFORE
`create_surface` leave the canvas virgin — the SDK falls back to CPU on
the same canvas. A failure AFTER it leaves the canvas bound to webgpu —
the SDK's catch removes that canvas and falls back on a fresh element.

## Zero-size containers (review focus 1)

`resize` guards 0 (keeps the last good size); the factories clamp the
initial rect to 1×1. No 0×0 surface or raster is ever created.

## Ported from rword (`D:/code/rword/crates/web-view/src/`, read-only)

`webgpu_render_target.rs` + `blit.wgsl` (verbatim + label/base-color/
scale deltas), `dual_target.rs` (dispatch, minus draw_layers/note_state —
rmark has no page cache), `wasm_word.rs`/`wasm_word_callbacks.rs`
(handle/factory/callbacks shape, minus IME/zoom/docx). CPU raster +
pixel cap: `cpu_canvas_render_target.rs`/`raster_cap.rs` (next task).

## PDF export (Plan G task 5)

`exportPdf` exists only in the full build (`--no-default-features`
drops the whole surface, options parser included). The export engine
(`rmark_export::ExportEngine`, a `thread_local!` in `wasm_markdown.rs`)
is SEPARATE from the component — spec §5.1: the export font world never
shares the interactive FontStack — and is fed the SAME bytes by
`registerFont` / `registerFontSlice` / `provideImage` (engine-side
dedup by fingerprint; CPU instances feed neither world). The method is
synchronous, makes no JS calls while it holds the engine borrow, and
drops the engine-internal warnings at this surface.

## Commands

```bash
cargo test -p rmark-web-view                                   # native (ungated logic)
cargo check -p rmark-web-view --target wasm32-unknown-unknown  # cross-check
cd sdk && wasm-pack build --target web --out-dir wasm --profile release-wasm ..
```

wasm outputs (`sdk/wasm/`, `sdk/wasm-view/`, `sdk/dist/`) are gitignored
build products — never committed.
