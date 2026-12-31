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

### rmark 实测（2026-12-31，Plan F Task 1：html-paste）

Plan F 的 HTML 粘贴（附录 G-4）让 web 完整构建带上 `rmark-html`（html5ever +
markup5ever_rcdom + 标签子集转换器，`rmark-web-view` 的 `editing` feature 映射
`rmark-component/html-paste`）。同口径干净重建 + `--record` 重落基线：

| 产物 | 原始字节 | 较 2026-12-30 | rword 预算 |
|---|---|---|---|
| full（`sdk/wasm/`，editing + html-paste） | **6,588,170** | +503,563（+8.3%） | 9,687,331（68.0%） |
| view（`sdk/wasm-view/`，`--no-default-features`） | **6,063,515** | +5,699 | ≤ full ✓ |

- full 的增量是 HTML 粘贴特性的体积成本：预算内、有意的增长（`--record` 由
  `RMARK_WASM_SIZE_UPDATE` 门控，基线文件头部有同日注记）。
- /view 不带编辑，也就不带转换器；+5,699 B 只是 `handlePaste` 签名变化后的
  codegen 位移。

### rmark 实测（2026-12-31，Plan F Task 9 收口：格式化 + 合并入面）

Task 2–8 落地后同口径干净重建 + `--record` 再落基线：

| 产物 | 原始字节 | 较 Task 1 基线 | rword 预算 |
|---|---|---|---|
| full（`sdk/wasm/`） | **6,588,693** | +523 | 9,687,331（68.0%） |
| view（`sdk/wasm-view/`） | **6,063,651** | +136 | ≤ full ✓ |

- full 的 +523 B 是编辑面的格式化模块（`rmark-editor::format`）与三方合并
  （`rmark-editor::merge`，含 `similar` 的差分调用面）随 `editing` feature
  进入完整构建——预算内、有意的增长（基线头部同日注记）。
- /view 的 +136 B 是 `handlePaste(text, html)` 桥接签名（Task 5）的
  codegen 位移——签名不受 feature 门控，/view 无编辑但桥面仍移动。
- 复测命令：`cd crates/web-view/sdk && rm -rf wasm wasm-view && npm run
  build:wasm && npm run build:wasm:view && cd ../../../.. && cargo xtask
  wasm-size --record`。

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

## 变换基线（Phase 2 Plan E，2026-12-31）

命令：`cargo bench -p rmark-component --bench transform`（criterion，
bench profile = 优化构建）。场景：1 MB markdown（与击键 bench 同一文档、
同一源码模式、同一循环形状——select → execute → render → undo），文档
中部一个词（5 字节选区）上 `execute(Transform::Bold)`。

| 场景 | 本次实测（优化构建） | spec §6.2 目标 | 达标 |
|---|---|---|---|
| `transform/bold_1mb`（中位） | **1.686 s**（criterion 中位 1.6862 s；主区间 1.6818–1.7008 s；均值 1.691 s，σ=48.6 ms；n=100，2 个 mild 高位离群） | ≤ 16 ms | **未达标（~105×）** |

### 如实说明

- 数字与击键基线同量级（击键 2.059 s vs 变换 1.686 s）是**预期**的：两者
  的循环里 99% 的成本是同一管线——施加后全量重解析 + 全量重排（源码模式
  逐行 ~2.3 万行）+ 场景重建。`execute(Bold)` 本身（派发 + 两次插入的
  `apply_edits`）是微秒级；变换不引入新的慢路径，但也被全量重排的阴影盖住。
  行块缓存 / 只重排受影响行落地前，16 ms 对 1 MB 文档不可及（同击键基线
  的结论）。
- **口径**：criterion 中位数；bench profile（优化构建）；机器同上（中档
  笔记本口径参考）。复跑：`cargo bench -p rmark-component --bench transform`。
- 该 bench 有意**钉在源码模式**（`Mode::Source`），与击键基线同口径——
  Plan D 时代 `set_editable(true)` 强制源码模式，Plan E（F-6）解除强制后，
  默认 config 是 Rendered，bench 若不显式钉模式就会测到不同的东西（见下）。

### 负债清单（Plan E 评审记账，2026-12-31）

1. **渲染模式下 caret_rect 的回退探测是 O(doc 字节 × 每次查询)——可到
   小时级**：`caret_rect` 对没有 rect 的插入符逐字节回退探测，每次探测是
   一次 `DocumentLayout::rect_of`（对块列表线性扫描；行内是逐视觉行线性
   扫描）。Task 6 落地时已知 End 路径的 `row_end_visible` 是 O(B²)（仅键
   盘路径）；本任务实测同一 family 的更重一例：插入符落在无 rect 的偏移
   上（大文档中部）时 `select`/光标回报单次调用可到分钟~小时级（实测
   ~70 次探测/秒 × 百万字节级回退距离）。任务 11 的 bench 因此钉在源码
   模式。修法方向：rect_of 按块 y 二分、回退探测按块跳。
2. **单个巨型段落（无空行的 1 MB）排版几何在 ~10 万字节后截断**：任务 11
   调试时实测（探针，未进 bench）——整篇一个段落的文档 `rect_of` 在约
   10 万字节之后全部 miss（`shape_line`/Parley 路径的内部上限，未继续深
   挖）。常规 markdown（段落间有空行）不触发；golden 语料也不含此形态。
   记为已知边界：巨型段落的渲染/几何完整性未保证，待 Plan F 排期。
3. **Task 1 留下的次要项**：`record_group` 的 `kind`/`caret_after`/`now_ms`
   参数当前被忽略（签名对称保留；要按 kind 记元数据需先给 `Group` 加字
   段）；`MarkerText` 表达不了有序+任务（`1. [ ]`）组合，有序任务变换需
   另行处理盒标记（枚举文档已注）。
4. Task 6 的其余 minors（不可见插入符处删除原始字节、Ctrl+词跨界落点、
   `move_vertically` 的 60 步探测上限、`focus_moved` 一帧滞后）见该任务
   报告，仍开放。
5. **component 的 `format_state()` 选区路径每次触发 O(整篇文档)**：逐块
   遍历选区覆盖的块、逐叶子克隆链接 dest 字符串，而拖选时每次 mousemove
   都触发一次（`component/src/transform.rs`）；修法方向：按选区范围裁剪
   遍历、dest 字符串惰性化或缓存。
6. **SDK 的 `source()` 新鲜度桥接每次编辑把整篇文档拷贝给 JS**（`sdk/src/
   core.ts` 的 onChange 路径全量复制文档文本）；修法方向：增量同步或按
   需拉取（revision 门之后只传差量）。
7. **（Plan F Task 2）caret/anchor 字节偏移跨格式化原样保留**：格式化
   是空白/定界符重写，同一视觉位置的字节偏移会漂移，而
   `format_block` / `format_document` 把 caret/anchor 字面带回
   （`TransformResult` 不做偏移映射）——表格/列表重排后插入符可能落到
   相邻字节。修法方向：格式化编辑按前缀字节长度映射偏移。
8. **（Plan F Task 2）EAW 区间表已知缺口**：`format/tables.rs` 的
   `east_asian_width` 自写区间表有几处 W 区间缺口（如 `0x3248..=0x324F`
   圈号按 1 计宽）。单元格对齐美观是唯一消费者，差一列不进渲染；补表
   即可，无紧急性。

## 合并基线（Phase 2 Plan F，2026-12-31）

命令：`cargo bench -p rmark-editor --bench merge`（criterion，bench
profile = 优化构建）。场景 `merge_three_way_1mb`：1 MB 文档（~1.6 万行
等长 ASCII 行），saved→current 本地 50 处（25 处改行 + 25 处插行）、
saved→incoming 外部 50 处（同构成、固定种子错位分布，两侧必不碰撞——
setup 断言合并成功，杜绝静默退化成冲突路径），`three_way` 端到端计时
（两侧按行差分 + 1 行边距检查 + 字节位移映射 + 产出编辑）。

| 场景 | 本次实测（bench profile） | 目标（Plan F Step 1） | 达标 |
|---|---|---|---|
| `merge_three_way_1mb/three_way`（中位） | **14.661 ms**（主区间 14.280–15.056 ms，~65 MiB/s；n=100，3 个 high mild 离群） | ≤ 50 ms | **达标（~3.4× 余量）** |

### 如实说明

- 达标口径是 bench profile（优化构建），与击键/变换基线同口径；debug
  口径未测。
- 成本主体是 `similar` 的两次按行差分（各 ~1.6 万行）；边距检查与映射
  是 O(改动数)，微秒级。50 处改动是 Plan F 外部修改场景的量级；改动数
  逼近行数量级时 diff 会退化（O(ND) 的 D 随改动数走），届时需换差分算
  法或分块——现状未覆盖，如实记账。
- 机器同上（中档笔记本口径参考）。复跑命令同上；criterion 报告在
  `target/criterion/merge_three_way_1mb/`。

## Phase 3 spike：krilla on wasm32（Plan G Task 1，2026-12-31）

Plan G（PDF 导出）的门控 spike：krilla 0.8（lockfile 落 0.8.2，与 rword 同
pin `features = ["pdf"]`）能否上 wasm32、体积代价、输出是否字节确定。三问
全部通过：

1. **wasm32 可编译**：`cargo build -p rmark-export --target
   wasm32-unknown-unknown`（dev profile，默认 feature ⇒ `pdf-export` 开）
   一次通过；`cargo check -p rmark-web-view --target wasm32-unknown-unknown`
   默认与 `--no-default-features` 双配置均通过。
2. **体积**：同口径干净重建（`rm -rf sdk/wasm sdk/wasm-view && npm run
   build:wasm && npm run build:wasm:view`）：

   | 产物 | 原始字节 | 较 Task 9 基线 | rword 预算 |
   |---|---|---|---|
   | full（`sdk/wasm/`，本次起带 `pdf-export` 接线） | **6,589,622** | +929 | 9,687,331（68.0%） |
   | view（`sdk/wasm-view/`，`--no-default-features`） | **6,063,651** | ±0 | ≤ full ✓（krilla 不进 /view） |

   full 仅 +929 B：本任务只落依赖接线（`rmark-web-view` 的 `pdf-export`
   feature 拉 `rmark-export/pdf-export`），尚无真实 `exportPdf` 调用面，
   LTO 把 krilla 死码消除到只剩图注册。远在预算内，**未触发** Phase 3
   spec §3 的回退阶梯（关 html-paste → pdf-export 默认关）。
3. **输出字节确定**：探针（`crates/export/src/pdf/spike_tests.rs`，
   `#[test] #[ignore]`）用提交的 NotoSans golden 子集造两页同内容
   Document（矩形 + 文本 run），两次完整 `finish()` 字节相同——
   `cargo test -p rmark-export -- --ignored` 通过。krilla 0.8 满足
   Phase 3 spec 的确定性目标。

### ratchet 状态与后续

- `cargo xtask wasm-size` 现在**对 full 产物报 FAIL**：6,589,622 >
  基线 6,588,693（+929 B）。这是 spike 的**测量结果**而非违规——本任务
  禁止 `--record`；真实导出 API 落地的后续 Plan G 任务应同口径重落
  基线。此前基线：full 6,588,693 / view 6,063,651（Plan F Task 9）。
- CI（P7）：`.github/workflows/rust.yml` 的 wasm cross-check 已含
  `-p rmark-export`（默认 feature ⇒ pdf-export on ⇒ wasm32 编译 krilla
  上 runner 常态化），本任务未改 CI，仅本地复证。
- 复测命令：`cd crates/web-view/sdk && rm -rf wasm wasm-view && npm run
  build:wasm && npm run build:wasm:view && cd ../../../.. && cargo xtask
  wasm-size`（spike 后 full 行为 +929 B 为预期）。

## PDF 导出基线（Phase 3 Plan G，2027-01-01）

命令：`cargo bench -p rmark-export`（criterion，bench profile = 优化构建，
与 `--release` 探针互证一致）。场景：1 MB 确定性语料 `stress(7, 1 MB)`
（段落/标题/列表/代码/表格混合，无图片），golden 字体子集注册（NotoSans
+ NotoSansCJKsc，提交在 `crates/layout/tests/golden/fonts/`，永不读系统
字体），A4 默认边距，`ImagePolicy::Embedded`。`to_pdf_1mb` 计满路径：新
建引擎 + 注册字体 + parse → layout → paginate → 每页 `render_page` →
krilla 编码；`paginate_1mb` 布局在计时环外（P12 宽度配方），只计纯切片。

| 场景（1 MB markdown） | 本次实测（bench profile） | Plan G 目标 | 达标 |
|---|---|---|---|
| `pdf_stress_1mb/to_pdf_1mb`（中位） | **2.513 s**（2.495–2.532，≈389 KiB/s；n=100，2 个 mild 高位离群） | ≤ 1 s（native） | **未达标（~2.5×）** |
| `pdf_stress_1mb/paginate_1mb`（中位） | **0.603 ms**（0.585–0.623，≈1.55 GiB/s；n=100，4 个离群） | ≤ 50 ms | **达标（~83× 余量）** |

### 如实说明与热点

- **1 MB 语料产出 1281 页 / 3.58 MB PDF**（stress 每块之间都有标题，块
  多而小；页越多 render + encode 的页级固定成本越线性放大）。
- **未达标的成本主体（`--release` 探针分相）**：全量排版 ~1.52 s（62%，
  同一条"无块缓存、逐块 flatten+shape+break+place"的老债，见 Phase 1
  基线）+ krilla 编码 ~0.8 s（32%，1281 页的 glyph run/子集化）+ 每页
  `render_page` 合计 ~99 ms + parse ~29 ms；分页本身 ~1 ms、引擎构造与
  字体注册 ~1 ms，都可忽略。排版块缓存落地前，1 s 目标对 1281 页量级
  不可达；krilla 编码一侧可评估的方向是页 scene 的增量编码/并行页编码
  （未排期，记账即可）。
- **paginate 达标无悬念**：纯 y 切片不触碰字形，1 GiB/s 量级与设计预期
  一致；分页永远不是 PDF 导出的瓶颈。
- 机器同上（中档笔记本口径参考）；数字是 criterion 中位。复跑：
  `cargo bench -p rmark-export`，报告在 `target/criterion/pdf_stress_1mb/`。
