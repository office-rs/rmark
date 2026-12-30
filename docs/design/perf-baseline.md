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

## wasm 体积（2026-12-30）

rword 基线（rmark 的绝对预算门，`cargo xtask wasm-size` 机器检查）：

- `rword_web_view_bg.wasm` = **9,687,331 B**（原始 `.wasm` 字节）
- rword HEAD `49a45839`；本机 `crates/web-view/sdk/wasm/` 产物时间 2026-12-29 21:11
- 口径：`wasm-pack build --target web --profile release-wasm`（opt-level 2 / lto / 单 CGU），
  **不含字体与 `@office-rs/font-runtime`**（字体是独立资产，不计入体积预算，spec §3）

rmark 的门（Plan B Task 10 落数）：`full ≤ 9,687,331`、`view ≤ full`；基线文件
`xtask/wasm-size-baseline.txt`，`full`/`view` 两行由干净重建后 `--record` 写入。

### rmark 实测（2026-12-30，Plan B Task 10）

干净重建（`rm -rf sdk/wasm sdk/wasm-view && npm run build:wasm && npm run build:wasm:view`，
即 `wasm-pack build .. --target web --out-dir sdk/<dir> --profile release-wasm`，/view 加
`--no-default-features`），`cargo xtask wasm-size --record` 落基线：

| 产物 | 原始字节 | brotli（Node zlib 默认 q11） | rword 预算 |
|---|---|---|---|
| full（`sdk/wasm/`） | **6,057,816** | 2,134,277 | 9,687,331（62.5%） |
| view（`sdk/wasm-view/`，`--no-default-features`） | **6,057,816** | 2,134,277 | ≤ full ✓（相等） |

- `view == full`：一期没有 `editing` feature，两个构建内容一致（spec §5.14：
  双入口形态从一期落地，/view 的体积差异随二期 `rmark-editor` 出现）。
- 口径：原始 `.wasm` 字节（wasm-opt `-O4` 之后），不含字体与 font-runtime；
  brotli 仅为参考数字（`node:zlib brotliCompressSync` 默认参数）。
- 复测命令：`cd crates/web-view/sdk && rm -rf wasm wasm-view && npm run
  build:wasm && npm run build:wasm:view && cd ../../../.. && cargo xtask wasm-size --record`。

## 击键基线（Phase 2 Plan D，2026-12-30）

命令：`cargo bench -p rmark-component`（criterion，**release** profile）。
场景：1 MB markdown（~1.4 万行 ASCII），源码模式可编辑组件中部插入一个
字符——完整击键管线（编辑 → 重建 Source/行索引 → 全量重解析 → 源码模式
全量重排 → 场景重建 → 回放）。

| 场景 | 本次实测（release） | spec §6.2 目标 | 达标 |
|---|---|---|---|
| 击键到上屏（1 MB，中位） | **2.059 s**（2.027–2.099，n=100） | ≤ 16 ms | **未达标（~128×）** |

### 如实说明与热点假设

- **主热点是每次击键的全量重排**：`apply` 走 `Progressive::Off` 的
  `layout_blocks_full`——源码模式逐行建块（~1.4 万行），每击键全部重排，
  没有附录 E-11 的"按行块缓存重排"（未编辑行哈希复用）。按 ~2 s / 1.4 万
  行 ≈ 150 µs/行，与排版常数一致；这是下一步优化的首要项（行缓存 +
  只重排受影响行 + 视口优先），缓存落地前 16 ms 目标对 1 MB 文档不可及。
- 次级：全量重解析（Plan A 实测 debug ~44 ms，release 预计 ~10–20 ms——
  单独达标，但在 2 s 的阴影里无法在本 bench 中分离）；行索引重建是
  O(n) 一次遍历，预计亚毫秒到几毫秒。
- 小文档不受此影响：视口内行数决定成本，几百行文档的击键在毫秒级
  （未单独建基准——本表如实标注 1 MB 口径）。
- 场景是**中位**（criterion median），机器同上（中档笔记本口径参考）。

## wasm 体积（Phase 2 Plan D 后，2026-12-30）

编辑面落地后的重建记录（`RMARK_WASM_SIZE_UPDATE=1 cargo xtask wasm-size
--record`，产物为 Task 4 的 release-wasm 构建）：

| 产物 | 原始字节 | Plan B 基线 | rword 预算（9,687,331） |
|---|---|---|---|
| full（`sdk/wasm/`） | **6,084,607** | 6,057,816（+26,791） | 62.8% |
| view（`sdk/wasm-view/`，无编辑） | **6,076,629** | 6,057,816（+18,813） | 62.7% |

- full 的增长是 `rmark-editor` + 组件编辑管线（预期内）。
- **view 也涨了 18.8 KB**：插入符/预编辑 chrome（`Chrome.caret`/`preedit`
  + `LayoutEngine::shape_preedit` + 渲染端画法）**不受 feature 门控**，
  /view 构建也携带。rmark-editor 本体确实未链接（§5.14 字面达标），但
  这 19 KB 是"只渲染用户也拿到了编辑的绘制代码"——若要压掉，需给
  layout/renderer 也加 `editing` 门（计划未列，留给 Plan E 的体积梳理）。
- `view ≤ full` 仍成立（view 比 full 小 8 KB——编辑 API/管线的差量）。
