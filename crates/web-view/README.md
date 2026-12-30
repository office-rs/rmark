# rmark-web-view

The web adapter (spec §5.13, appendix C): wasm-bindgen factories over
`rmark-component`, WebGPU presentation via vello replay + blit, and a
vello_cpu canvas fallback when WebGPU is unavailable. The npm package
[`@office-rs/rmark`](sdk/) (TS SDK + both wasm builds) lives in [`sdk/`](sdk/).

## Layout

| Module | Role |
|---|---|
| `lib.rs` | the two async factories (WebGPU / CPU) + ordering contract |
| `wasm_markdown.rs` | `WasmMarkdown` handle: render_frame / resize / scale / callback slots |
| `wasm_markdown_methods.rs` | input & query surface (camelCase JS names) |
| `wasm_callbacks.rs` | the 7 JS callback slots + payload JSON builders (native-tested) |
| `options.rs` | JS vocabulary parsing: mode / theme (partial-JSON merge) / keys |
| `dual_target.rs` | generic WebGPU⇄CPU dispatch (native-tested with stubs) |
| `webgpu_render_target.rs` + `blit.wgsl` | wgpu surface + vello replay + fullscreen blit |
| `cpu_canvas_render_target.rs` / `cpu_raster.rs` / `raster_cap.rs` | vello_cpu whole-viewport fallback + pixel cap |

See [AGENTS.md](AGENTS.md) for the coordinate/callback/ordering contracts.

## Development

```bash
cargo test -p rmark-web-view                                   # native (ungated logic)
cargo check -p rmark-web-view --target wasm32-unknown-unknown  # cross-check
cd sdk && npm run build                                        # wasm-pack ×2 + dist
cd sdk && npm test                                             # SDK vitest
```

The wasm products (`sdk/wasm/`, `sdk/wasm-view/`) are gitignored build
outputs — sizes are pinned by `cargo xtask wasm-size`.
