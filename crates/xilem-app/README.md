# rmark-xilem-app

rmark 的 xilem 参考宿主（spec §5.13，Plan C）。纯 xilem，无 winit 层：
编辑面全部经 `rmark-xilem-view` 的 `markdown()` 视图与命令队列。

## 运行

```bash
cargo run -p rmark-xilem-app
```

- 启动前做 GPU 预检（`src/preflight.rs`，附录 D-9）：只剩 WARP/软件适配器
  时弹窗退出，避免 vello 在 WARP 上的 0xc0000005。
- 窗口：工具栏（打开 / 模式 / 主题 / 复制）+ 大纲侧栏（点击标题跳转锚点）
  + markdown 视图 + 状态栏（文件名 / 修订 / 选区字符数 / 状态）。
- 打开文件：`rfd` 选 `.md/.markdown`，读取时剥离 UTF-8 BOM；图片相对
  所打开文件所在目录解析（附录 D-6 收件箱）。
- 启动时加载内置示例文档，方便无文件快速查看。

## 测试

```bash
cargo test -p rmark-xilem-app
```

覆盖 `src/host/document_io.rs`（BOM 剥离、错误文本、image base）与
preflight 的适配器分级。
