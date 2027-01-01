# rmark-gpui-app

rmark 的 gpui 参考宿主（spec §5.13，Plan C）。`MarkdownGpuiView` 实体 +
`GpuiMarkdownHandle` 直接驱动（无命令队列，附录 D-7）。

## 运行

```bash
cargo run -p rmark-gpui-app
```

- 窗口：工具条三行——第 1 行文件/模式区（打开 / **编辑: 开关** /
  **标记已保存** / 主题 / 复制 + 三态模式选择 渲染 / 实时预览 / 源码，
  只读时“实时预览”禁用），第 2 行格式按钮（B / I / S / 行内代码 / 链接 ·
  H1–H3 · 无序 / 有序 / 任务列表 · 引用 / 代码块 · 分隔线 / 图片 /
  2×2 表格 · 表格内加行加列删行删列，按下态跟随 `FormatState`），第 3 行
  按需出现的链接/图片 URL 输入行（确定/取消）+ 大纲侧栏（点击标题滚动
  锚点）+ markdown 视图 + 状态栏（文件名 / 模式 / 未保存点 / 修订 /
  选区字符数 / 状态）。
- 编辑（Plan D + E）：“编辑: 开”切到源码模式；普通字符经 gpui
  input-handler 通道、中文经 `EntityInputHandler` IME 桥（附录 E-7）；
  结构化变换（Plan E）在任意模式下可用；Ctrl+Z/Y 撤销重做，
  Ctrl+X/C/V 剪贴板。
- 打开文件：`cx.prompt_for_paths`，读取时剥离 UTF-8 BOM；图片相对所打开
  文件所在目录解析（附录 D-6 收件箱）。
- 含 `**粗体**` 的文档在字体无粗体面时仍显示为粗体——adapter 以
  `font_embolden` 双绘合成粗体（附录 D-3）。
- 无 GPU 预检（附录 D-9）：gpui 自身携带失败路径。
- 启动时加载内置示例文档。

## 导出 PDF（Plan G task 6）

工具栏“导出 PDF”按钮（与本仓库 xilem 宿主刻意平行，互不共享代码）：

- 对话框：`rfd` 另存为对话框（`.pdf` 过滤，默认名 `<文件名主干>.pdf`），
  与打开/另存为同一阻塞式宿主习惯；导出中按钮禁用。
- 引擎：Shell 启动时创建一次 `rmark_export::ExportEngine` 并注册一次
  默认字体（`C:/Windows/Fonts` 下存在即注册：segoeui / segoeuib /
  consola / msyh / msyhbd；缺失的跳过）。这是**参考宿主的便利**，不是
  库的默认——库永远不做系统字体发现；一个都没注册到时导出时报
  `NoFonts`，按钮不预拦截。
- 导出：A4（默认页边距 96/72/96/72）、页码页脚、标题 = 文件名主干或
  `document`、图片内嵌；排版/整形/编码跑在 `std::thread` 上（导出期间
  UI 可响应），完成经 async channel 由前台任务收回主线程。
- 图片：导出前把文档引用的图片按视图 loader 同样的规则（相对
  image_base 解析）读回字节喂进 `engine.provide_image`；读不到的按
  `ImageMissing` 画占位。
- 反馈：状态栏显示“导出中… → 已导出 …name.pdf”；警告（块超高 / 缺图）
  与失败原因同样列在状态栏。

## 测试

```bash
cargo test -p rmark-gpui-view   # gpui-app 本体无单元测试（纯 UI 策略）
```

仅在 Windows 构建运行（CI `adapter-lines` job；Linux sweep 排除）。
