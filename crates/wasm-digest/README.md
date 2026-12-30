# rmark-wasm-digest

The node-side golden digest surface (spec §6.1, appendix C-8): the same
layout digest the native golden suite computes
(`crates/layout/tests/golden/`), exported over wasm-bindgen so
[`tools/digest-check.mjs`](../../tools/digest-check.mjs) can prove the
wasm32 build lays out bit-identically.

## Exports

- `digest(markdown, mode, sans, cjk, width) -> hex` — one document's
  digest on a cold `new_wasm` engine with both fonts registered
  (`mode`: 0 = Rendered, else Source). Same path as `tests/golden.rs`.
- `fnv1a(bytes) -> hex` — raw FNV-1a 64 (manifest reconciliation).
- `version() -> string`.

## Usage

```bash
cd crates/wasm-digest
wasm-pack build --target nodejs --out-dir pkg --profile release-wasm
node tools/digest-check.mjs   # from the repo root
```

A digest drift on wasm is a **finding** (a platform float path diverged),
never a re-baseline — the script has no `--update` on purpose. CI runs
this as the `digest-wasm` job. Presentation crates (imaging / vello) are
machine-forbidden here by `cargo xtask layers`.
