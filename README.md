# rmark

Rust + GPU 的高性能 markdown 库（office-rs 家族成员）：一套内核，native 与
web 双目标逐像素一致；源码即真相，保真优先于一切。

设计与阶段划分见 [spec](docs/superpowers/specs/2026-12-29-rmark-architecture-design.md)。

## 当前状态

**Phase 1 无头内核已落地**（[计划](docs/superpowers/plans/2026-12-29-rmark-core-pipeline.md)）：
`Source` → pulldown-cmark 解析 → 排版（`office_rs_fonts::shape_line` + 极简
first-fit 断行器）→ 带源码映射的 `DocumentLayout` → `imaging::record::Scene`，
配黄金摘要锁定排版结果（native 复跑摘要恒定，改排版必须显式重基线）。
adapter（web / xilem / gpui）按 Plan B / C 陆续到来。

## 跑测试 / 基准

```bash
cargo test -j 2 --workspace   # 全量（-j 2 是本机 link.exe 的限制）
cargo test -p rmark-layout --test golden   # 黄金摘要（RMARK_GOLDEN_UPDATE=1 显式重基线）
cargo bench -p rmark-parser -p rmark-layout
```

分层与棘轮（CI 与本地同门）：`cargo xtask layers && cargo xtask ratchet`。
架构总览见 [docs/design/01-architecture-overview.md](docs/design/01-architecture-overview.md)，
性能基线见 [docs/design/perf-baseline.md](docs/design/perf-baseline.md)。
