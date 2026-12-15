# ADR-0002：窗口层改回原生 Rust（Win32 + Direct2D），运行时去前端化

- 状态：已采纳（2026-12-15，用户拍板）
- 取代：[ADR-0001](0001-adopt-tauri-webview2.md)（Tauri 2 + React / WebView2）
- 影响版本：1.14.0（2026-12-15 用户验收通过并随该版本发布）

## 背景

用户提出两项要求：

1. 软件后台占用太多，要求大幅优化性能（实测口径，重点是后台内存占用）；
2. 运行时尽量只保留 Rust 一种语言。

现状（Tauri 2 + WebView2）的问题：

- 窗口一旦打开过，WebView2 的多个后台进程（浏览器 / GPU / 渲染 / 工具）常驻，
  实测整个进程树常驻工作集约 **488 MB**（其中 WebView2 约 410 MB）；
- 运行时涉及 Rust、TypeScript/TSX、CSS、HTML、JavaScript，另有 Node/npm 构建链；
- 注入载荷仍是 C++（单独在下一组处理）。

## 决策

- `crates/wb-ui` 的窗口层改为**纯 Rust 的原生 Win32 + Direct2D + DirectWrite** 实现：
  - 窗口、消息循环、命中区、悬停 / 拖动 / 滚动 / 模态弹窗 / 搜索编辑框全部 Rust；
  - 布局、主题、绘制命令是平台无关的纯逻辑（`native/{layout,theme,draw}.rs`），
    可单测；渲染层（`native/render.rs`）只执行绘制命令；
  - 视觉与交互保持原界面：同样的标题栏、左栏、卡片行、控件尺寸、配色 token、
    文案与页面结构，设计数值仍以 `PROJECT-DESIGN.md` 为准；
- 删除 Tauri 依赖、`build.rs`、`tauri.conf.json`、capabilities 与整个前端目录
  `crates/wb-ui/ui`（React / TypeScript / Vite / CSS），运行时不再启动 WebView2；
- `wb-ui` 的 `model` / `field` 去掉 serde 派生与 JSON 契约测试，改由 Rust 层单测锁住；
- 窗口直接建在进程主线程，复用已有的 Win32 消息循环，不再单开窗口线程；
- 原生窗口隐藏 / 最小化时释放 Direct2D 渲染目标，只保留模型与窗口状态。

## 代价

| 项 | Tauri + WebView2 | 原生 Rust UI |
|---|---|---|
| 后台常驻内存 | WebView2 多进程常驻，实测约 488 MB | 进程内绘制，窗口隐藏后仅进程自身内存（实测见 `progress.md`） |
| 运行时语言 | Rust + TS/HTML/CSS/JS（构建另有 Node） | 仅 Rust（1.14.0 起 C++ 载荷也已迁移为 Rust cdylib） |
| 界面改动成本 | 改 TSX/CSS 后重建前端 | 改 Rust 后重编 |
| 可测试性 | vitest 契约测试（依赖 Node） | `cargo test` 内的布局 / 主题 / 命令单测 |
| 已知取舍 | 浏览器排版能力强 | 自绘排版、IME 输入只能靠原生 EDIT 子窗口承载搜索框 |

## 被否掉的选项

1. **继续用 Tauri，只做内存优化（延迟创建 / 主动销毁 WebView2）**——运行时仍依赖
   WebView2 多进程与 Node 前端构建，语言种类不减，后台内存也无法降到同量级。
2. **换更轻的 WebView 壳或外部 UI 框架**——仍引入非 Rust 运行时与额外依赖，
   且与「保持现有视觉与交互」需要重新对齐大量样式。

## 后果

- `wb-ui` 依赖 `windows = "=0.58.0"`（Win32 / Direct2D / DirectWrite / DWM）与 `png`。
- 前端目录已物理删除；`npm test` 不再是提交前门禁，界面契约由 `wb-ui` 的 Rust 单测覆盖。
- 历史 ADR-0001 保留原文，仅作决策记录；当前实现以本 ADR 为准。
- 1.14.0 实测结果见 `CHANGELOG.md` 与 `progress.md` §8C：后台工作集约 455.8 MB → 73.8 MB，后台进程 7 → 1。
