# AGENTS.md

Guidance for AI coding agents working in this repo. Human contributors
should read the README / `docs/design/` instead.

## Project Overview

rmark is the office-rs family's markdown member: a Rust + GPU markdown
**library** (not an app). It owns source text, parsing, layout and
rendering; hosts own the window/event loop and forward events. One kernel,
two targets: native (imaging Scene → Vello) and web (WASM + WebGPU, vello_cpu
fallback) must lay out identically — the golden digest suite pins that
(native tests + the node-side `tools/digest-check.mjs`). Plans A+B+C are
DONE: the headless kernel, the web line (`rmark-web-view`,
`@office-rs/rmark` SDK, `rmark-web-app`) and the native adapter lines
(`rmark-xilem-view`/`rmark-gpui-view` + reference hosts). Editing is
phase 2.

## Golden Rules

1. **Layered architecture** (below) — dependencies point strictly upward,
   machine-checked by `cargo xtask layers`. Never reach past a facade:
   `rmark-component` for interactive hosts, `rmark-export` for headless
   hosts. `rmark-layout` never depends on parley / vello / imaging /
   syntect / pulldown-cmark; web-view never carries pulldown-cmark;
   wasm-digest never carries imaging/vello (xtask `FORBIDDEN_DEPS`).
2. **Source is the truth.** `rmark_doc::Source` is never normalized: line
   endings, whitespace, tabs — every byte the user wrote stays. The block
   tree is a derived read-only model; only the parser writes it.
3. **All changes land via branch → PR → squash-merge**, and only after the
   user has verified the result. Never commit directly on `main`.
4. Commit messages carry **no AI attribution** of any kind; squash merges
   concatenate bodies, so trailers multiply.
5. **Code comments are English**; docs under `docs/` may be Chinese.
6. **Doc audit after every major task**: usage docs + spec amendment +
   AGENTS.md stay truthful when an interface changes.
7. Constructors are **target-gated** (`new_native` / `new_wasm` under
   `#[cfg(target_arch = "wasm32")]`), not feature-gated; wasm callbacks are
   not `Send`.
8. `register_font_data`'s bytes are never cloned — the font stack keeps
   them as an `Arc`-backed `peniko::Blob`.
9. Unit tests live in `src/<module>_tests.rs` (mounted via
   `#[cfg(test)] #[path = "..."] mod`), integration tests in `crates/<x>/tests/`.
   The ratchet refuses in-file `#[cfg(test)]` blocks over 300 lines.
10. `cargo xtask layers` and `cargo xtask ratchet` must pass on every change.

## Commands

```bash
cargo test -j 2 --workspace      # -j 2 on this machine (link.exe 1102 above that)
cargo test -p rmark-layout       # crate-scoped
cargo test -p rmark-editor       # editing kernel (layer 5, std-only)
cargo test -p rmark-html -p rmark-file   # paste converter + file policies (Plan F)
cargo test -p rmark-export       # headless facade + PDF export (Plan G)
cargo test -p rmark-component --no-default-features   # editing feature OFF must compile (Plan A contract)
cargo test -p rmark-xilem-view -p rmark-gpui-view   # native adapter lines
cargo run -p rmark-xilem-app     # xilem reference host (GUI)
cargo run -p rmark-gpui-app      # gpui reference host (GUI, Windows-only build)
cargo clippy --no-deps           # lint target crates, not deps
cargo bench -p rmark-parser -p rmark-layout -p rmark-component -p rmark-export   # criterion benches; baseline docs/design/perf-baseline.md
cargo xtask layers               # layer rule (table in xtask/src/layers.rs)
cargo xtask ratchet              # size/in-file-test/clippy stock may only shrink
cargo xtask ratchet --update     # re-baseline after a deliberate shrink
cargo xtask wasm-size            # wasm artifact ratchet (baseline xtask/wasm-size-baseline.txt)

# web line
node tools/digest-check.mjs      # wasm-side golden digests (build the pkg first: see the script's header)
cd crates/web-view/sdk && npm ci && npm run build && npm test   # SDK (wasm-pack ×2 + tsc + vitest)
cd crates/web-app && npm ci && npm run dev      # reference host on :8090
cd crates/web-app && npm run type-check && npm test && npm run smoke:nogpu
```

## Architecture

| Layer | Crate | Role |
|---|---|---|
| 1 data | `rmark-doc` | `Source` (truth) + derived tree + coordinates |
| 1 data | `rmark-theme` | pure-data theme tokens, semantic code colors |
| 2 parse | `rmark-parser` | pulldown-cmark → `Document` (single entry) |
| 2 paste | `rmark-html` | pasted HTML → markdown (`to_markdown` + `escape_text`, GFM tables) |
| 2 highlight | `rmark-highlight` | `(lang, code) -> semantic spans`; syntect behind a feature |
| 3 layout | `rmark-layout` | flatten → shape_line → first-fit break → blocks → geometry + digest + paginate |
| 3 render | `rmark-renderer` | `DocumentLayout` → `imaging::record::Scene` + chrome + per-page scenes |
| 5 editing | `rmark-editor` | TextEdit + History + motion + transforms + format + three-way merge (std-only) |
| 5 facade | `rmark-component` | `MarkdownComponent` (read-only phase 1) |
| 5 facade | `rmark-export` | `to_html` / `render_to_scene` / `to_pdf` behind `pdf-export` (peer of component) |
| 7 adapter | `rmark-xilem-view` | masonry `MarkdownWidget` + xilem `markdown()` view, command queue |
| 7 adapter | `rmark-gpui-view` | `MarkdownGpuiView` Entity/Element, two-half `GpuiSink`, `GpuiMarkdownHandle` (Windows-only build) |
| 7 web | `rmark-web-view` | wasm factories, WebGPU replay + vello_cpu fallback, callback bridge |
| 7 web | `rmark-wasm-digest` | node-side golden digest surface (`tools/digest-check.mjs`) |
| 7 file | `rmark-file` | byte-exact file IO, debounce, autosave policy, watcher (native IO only) |
| 8 host | `crates/xilem-app` | xilem reference host (toolbar/outline/status, rfd open, GPU preflight) |
| 8 host | `crates/gpui-app` | gpui reference host (Windows-only build) |
| 8 host | `crates/web-app` | Vite + Vue 3 reference host (npm package, not a crate) |
| dev | `rmark-corpus` | deterministic markdown corpus for tests/benches |
| dev | `xtask` | layers/ratchet/wasm-size rule enforcement |

Machine-checked: `cargo xtask layers`. Full layer table and rules:
`xtask/src/layers.rs`. Design authority: spec §5.1.

## Task Routing

Read the matching file BEFORE working in an area:

| Task area | Read first |
|---|---|
| Architecture questions / any design ruling | docs/superpowers/specs/2026-12-29-rmark-architecture-design.md (the spec) |
| Architecture overview / perf + wasm baseline | docs/design/01-architecture-overview.md · docs/design/perf-baseline.md |
| Web line (SDK/adapter/host) design | docs/design/02-web-sdk-and-adapters.md |
| Web adapter internals (contracts) | crates/web-view/AGENTS.md |
| Native adapter lines (xilem/gpui) design | docs/design/03-native-adapters.md |
| Native adapter internals (contracts) | crates/gpui-view/AGENTS.md |
| Editing kernel (Plan D) design | docs/design/04-editing-kernel.md |
| Structured editing (transforms / three modes / FormatState, Plan E) design | docs/design/05-structured-editing.md |
| File / format / paste (Plan F) design | docs/design/06-file-format-paste.md |
| PDF export (Plan G) design | docs/design/07-pdf-export.md |
| Next work | Plans A–F are DONE — **Phase 2 complete** (source / live preview / WYSIWYG editing + structured transforms + formatting + files + rich paste); Plan G (PDF export) DONE — Phase 3 continues per the owner's Plan H (SVG + extended syntax), plan pending (phase3 spec §6: docs/superpowers/specs/2026-12-31-rmark-phase3-design.md), plus the deferred review minors + perf debt in docs/design/perf-baseline.md |
| Family conventions, xtask patterns, golden digest shape | D:/code/rword (READ-ONLY reference repo; esp. its AGENTS.md, xtask/src, crates/layout digest + golden) |
| office-rs-fonts API (`shape_line`, `ShapedText`, `FontLoader`) | C:/Users/flw/.cargo/git/checkouts/fonts-eb59dd11ecbb8472/0d2a6da/crates/fonts/src/ — read it, never guess |
| Golden fonts regeneration | tools/golden_fonts.py (fonttools subsets; artifacts committed) |

## Environment Gotchas (this dev machine)

- Workspace-level `cargo test` needs `-j 2` (link.exe error 1102 above that).
- clippy needs `--no-deps` (dies in the dependency stage otherwise).
- `npm`/`node` PATH quirks: verify a modern npm (11/12); the lockfiles of
  `crates/web-view/sdk` and `crates/web-app` must resolve to the PUBLIC
  registry (npmjs) — a dev-machine mirror in `resolved:` breaks `npm ci` on
  runners.
- wasm-pack outputs (`crates/web-view/sdk/wasm*/`, `crates/wasm-digest/pkg/`)
  are gitignored build products — never commit them.
- CPU-fallback instances cannot draw images (`provideImage` → false):
  blocks stay placeholders on the CPU path.
- `py -3.1` is the launcher for Python 3.14; bare `python`/`pip` on PATH is
  Cygwin 2.7 — NEVER bare `pip`.
- Golden tests use `FontLoader::new_wasm()` + committed font subsets, so
  they never read system fonts and never skip on a bare machine.
- The gpui two crates (`rmark-gpui-view`, `rmark-gpui-app`) build on
  Windows only; CI's Linux sweep excludes them and the `adapter-lines`
  job (windows-latest) compiles + tests both adapter lines. A kernel
  change touching `ViewEvent` semantics must keep that job green.
- 三线输入改动必须双线编译 + 测试：touching `Key`/`ViewEvent`/编辑管线要同时
  过 `cargo test -p rmark-xilem-view -p rmark-gpui-view` 与
  `cargo check -p rmark-web-view --target wasm32-unknown-unknown` +
  `--no-default-features`（/view 无编辑必须继续编译）。
- main 有一处与本机 pinned rustfmt 的既有漂移（component images/selection、
  doc 部分 tests、web-view options.rs 等）——只 fmt 本任务触碰的文件
  （`rustfmt --edition 2021 <files>`），不要 `cargo fmt -p <crate>` 全 crate
  扫（会把漂移卷进提交）。
- 变换改动必须跑表驱动测试的"块外字节不变"断言（inline_tests.rs /
  block_tests.rs 的 property 断言）：任何变换只许写目标块内的字节，改
  transform 内核后这些断言红了就是最小写入被破坏，先修变换再谈其他。
- Tab 在原生线是焦点遍历键：xilem 线 masonry 在 widget 不 `set_handled`
  时会把 Tab 抢走做焦点遍历（可编辑时必须 handled）；gpui 线要在可编辑时
  `cx.stop_propagation()`，且宿主 keymap 绑定先于 listener 派发——只注册
  listener 拦不住 keymap 已绑定的 Tab。改 Tab 语义两线都要跑各自的同名
  测试（xilem `tab_in_list_item_indents_and_widget_keeps_focus` / gpui
  `tab_in_list_item_indents_and_view_keeps_focus`）。
- 自己保存后的 notify 事件要走抑制窗口（echo 规则：重读文件与
  last_written 相同则吞掉）。
- CFHTML 剥包络只认 StartFragment/EndFragment（无信封 → 去 head）。
- 导出引擎永不读系统字体——确定性：`ExportEngine::new` 在任何目标都不得做
  系统字体发现（wasm 语义）；字体必须由宿主显式注册，未注册导出报
  `NoFonts`，同一输入 + 同一注册序列必须产出字节相同的 PDF。
- 页几何 = 屏幕几何 + 平移：内容宽度 = 页宽 − 边距（P12 配方：
  `spec.content_width() + 2×theme.layout.viewport_padding`）；绝不为 PDF
  调整任何排版参数——doc→page 只是 viewport 平移，绘制代码零特例。
- bare `cargo test -p rmark-renderer` compiles but skips the scene_fold
  reconciliation tests (0 tests), and a single `-p rmark-export` never runs
  another crate's test targets — the net is the workspace sweep
  `cargo test -j 2 --workspace` (feature unification via rmark-export's
  `test-support` dev-dep; `-p rmark-export -p rmark-renderer` also works)
  or `cargo test -p rmark-renderer --features test-support` directly.
