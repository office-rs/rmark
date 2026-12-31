# rmark-xilem-app

rmark 的 xilem 参考宿主（spec §5.13，Plan C）。纯 xilem，无 winit 层：
编辑面全部经 `rmark-xilem-view` 的 `markdown()` 视图与命令队列。

## 运行

```bash
cargo run -p rmark-xilem-app
```

- 启动前做 GPU 预检（`src/preflight.rs`，附录 D-9）：只剩 WARP/软件适配器
  时弹窗退出，避免 vello 在 WARP 上的 0xc0000005。
- 窗口：工具栏三行——第 1 行文件/模式区（打开 / **编辑: 开关** /
  **标记已保存** / 主题 / 复制 + 三态模式选择 渲染 / 实时预览 / 源码，
  只读时“实时预览”禁用），第 2 行格式按钮（B / I / S / 行内代码 / 链接 ·
  H1–H3 · 无序 / 有序 / 任务列表 · 引用 / 代码块 · 分隔线 / 图片 /
  2×2 表格 · 表格内加行加列删行删列，按下态跟随 `FormatState`），第 3 行
  按需出现的链接/图片 URL 输入行（Enter 确认、Esc 取消）+ 大纲侧栏
  （点击标题跳转锚点）+ markdown 视图 + 状态栏（文件名 / 模式 / 未保存点
  / 修订 / 选区字符数 / 状态）。
- 编辑（Plan D + E）：“编辑: 开”切到源码模式，接受键盘文本与 IME；
  结构化变换（Plan E）在任意模式下可用，Ctrl+Z/Y 撤销重做，
  Ctrl+X/C/V 剪贴板；“标记已保存”记录保存点（真实落盘是 Plan F），
  状态栏显示 “• 未保存”。
- 打开文件：`rfd` 选 `.md/.markdown`，读取时剥离 UTF-8 BOM；图片相对
  所打开文件所在目录解析（附录 D-6 收件箱）。
- 启动时加载内置示例文档，方便无文件快速查看。

## 导出 PDF（Plan G task 6）

工具栏“导出 PDF”按钮：

- 对话框：`rfd` 另存为对话框（`.pdf` 过滤，默认名 `<文件名主干>.pdf`），
  与打开/另存为一样跑在 worker 线程（UI 线程不进模态循环）；导出中按钮
  禁用。
- 引擎：宿主启动时创建一次 `rmark_export::ExportEngine` 并注册一次
  默认字体（`C:/Windows/Fonts` 下存在即注册：segoeui / segoeuib /
  consola / msyh / msyhbd；缺失的跳过）。这是**参考宿主的便利**，不是
  库的默认——库永远不做系统字体发现；一个都没注册到时导出时报
  `NoFonts`，按钮不预拦截。
- 导出：A4（默认页边距 96/72/96/72）、页码页脚、标题 = 文件名主干或
  `document`、图片内嵌；排版/整形/编码跑在 `std::thread` 上（导出期间
  UI 可响应），完成经槽位回主线程。
- 图片：导出前把文档引用的图片按视图 loader 同样的规则（相对
  image_base 解析）读回字节喂进 `engine.provide_image`；读不到的按
  `ImageMissing` 画占位。
- 反馈：状态栏显示“导出中… → 已导出 …name.pdf”；警告（块超高 / 缺图）
  与失败原因同样列在状态栏。

## 测试

```bash
cargo test -p rmark-xilem-app
```

覆盖 `src/host/document_io.rs`（BOM 剥离、错误文本、image base）、
preflight 的适配器分级与 `src/host/export_pdf_tests.rs`（标题主干、
文档图片 url 收集、图片回灌、同一文档两次导出字节相同——金片子集字体，
不读系统字体）。
