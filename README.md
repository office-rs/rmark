# rmark

Rust + GPU 的高性能 markdown 库（office-rs 家族成员）：一套内核，native 与
web 双目标逐像素一致；源码即真相，保真优先于一切。

设计与阶段划分见 [spec](docs/superpowers/specs/2026-12-29-rmark-architecture-design.md)。

## 当前状态

**Phase 1 内核 + Web 线已落地**：`Source` → pulldown-cmark 解析 → 排版
（`office_rs_fonts::shape_line` + 极简 first-fit 断行器）→ 带源码映射的
`DocumentLayout` → `imaging::record::Scene`，配黄金摘要锁定排版结果
（native 与 wasm 在 node 里对同一基线逐位对账）。浏览器侧 `@office-rs/rmark`
SDK（WebGPU + vello_cpu 回退、字体切片流、双入口）与参考宿主
`crates/web-app` 可用；native 适配线（xilem / gpui）进行中。

## Live Demo

<https://office-rs.github.io/rmark/>（GitHub Pages，手动 dispatch 部署；
浏览器要求 WebGPU——Chrome/Edge 113+，无 WebGPU 自动 CPU 回退。）

## Web Quick Start

只渲染（体积最小，`/view` 入口）：

```ts
import { Rmark } from '@office-rs/rmark/view';

const viewer = await Rmark.init(document.getElementById('root'));
await viewer.loadSource('# Hello\n\nworld');
```

将来要编辑（完整入口；一期两者 API 相同，编辑方法随二期出现在
`RmarkEditor`）：

```ts
import { Rmark } from '@office-rs/rmark';

const viewer = await Rmark.init(el, {
  mode: 'rendered',
  theme: 'dark',
  onLinkClick: (t) => t.kind === 'url' && window.open(t.url, '_blank', 'noopener'),
});
await viewer.loadSource(markdown);
```

字体默认**零网络**；三条切片通道与整字体通道见
[SDK README](crates/web-view/sdk/README.md)，web 线设计见
[docs/design/02-web-sdk-and-adapters.md](docs/design/02-web-sdk-and-adapters.md)。

## 跑测试 / 基准

```bash
cargo test -j 2 --workspace   # 全量（-j 2 是本机 link.exe 的限制）
cargo test -p rmark-layout --test golden   # 黄金摘要（RMARK_GOLDEN_UPDATE=1 显式重基线）
node tools/digest-check.mjs   # wasm 侧黄金摘要对账（先 wasm-pack build，见该脚本）
cargo bench -p rmark-parser -p rmark-layout
```

分层与棘轮（CI 与本地同门）：`cargo xtask layers && cargo xtask ratchet &&
cargo xtask wasm-size`。
架构总览见 [docs/design/01-architecture-overview.md](docs/design/01-architecture-overview.md)，
性能基线（含 wasm 体积）见 [docs/design/perf-baseline.md](docs/design/perf-baseline.md)。
