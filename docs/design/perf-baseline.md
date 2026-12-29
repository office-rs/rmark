# 性能基线（Phase 1，2026-12-30）

机器：Windows 11 (10.0.26300) x64，开发机（中档笔记本口径的参考，非标准测试机）。
工具链：Rust 1.98.1，debug 构建（cargo bench 默认 profile：**未开优化**）。
命令：`cargo bench -p rmark-parser -p rmark-layout`（criterion，1 MB 确定性语料 `stress(7, 1 MB)`）。

| 场景（1 MB markdown） | 本次实测（debug） | spec §6.2 目标（release，中档本） | 达标 |
|---|---|---|---|
| 解析（pulldown + 建树） | ~44 ms 中位（42.5–45.3） | ≤ 20 ms（release 口径） | 未评——debug 口径不可比，release 后复测 |
| 全文档排版（800 px，Rendered） | ~1.21 s 中位 | ≤ 300 ms（release 口径） | 未达标（debug + 未做块缓存；见下） |
| 视口优先首屏（visible 0..600）+ 后台补全到完成 | ~1.46 s 中位（含补全循环） | 首屏 ≤ 50 ms；补全 ≤ 300 ms | 未达标（同上；首屏部分单独计时未测，补全循环与全量同量级） |

## 如实说明

- **debug 构建**：`cargo bench` 在 dev profile 下跑，无优化。解析的 44 ms 在 release 下通常有 3–10× 提升；
  排版同理。基线数字只在同口径下可比，跨口径比较无效。
- **全文档排版未达 300 ms 目标**：当前实现每个块独立 flatten + shape + break + place，没有 spec §5.4 的
  块缓存（相同块哈希复用结果）。1 MB 语料约 1 万段，逐块整形的开销是主要项。块缓存是后续任务的
  首要优化项，其次是把 bench 迁到 release profile 再对标。
- **viewport_first 的口径**：该基准把"首屏 + 循环补全到完成"整体计时（1.46 s ≈ 全量 1.21 s + 步进开销），
  并不是 spec §6.2 的"首屏 ≤ 50 ms"口径。真正的首屏计时（只 `layout_viewport`，不步进）需要单独的
  基准组，本表未覆盖——不编数字。
- 目标本身（spec §6.2）是 release、中档笔记本口径；Phase 0 的 wasm 实测随 Plan B 落地。

## 复跑

```bash
cargo bench -p rmark-parser -p rmark-layout
```

criterion 报告存于 `target/criterion/`。
