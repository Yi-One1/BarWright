# ADR-0001：窗口层改用 Tauri 2 + React（WebView2）

- 状态：已被 [ADR-0002](0002-native-rust-ui.md) 取代（2026-12-15，原生 Rust 窗口）
- 影响版本：栏匠 0.4.0 / 随影 1.6.0（窗口层整体替换）

## 背景

两个产品当前各有自己的窗口实现，且都是 Win32 + Direct2D **手绘**：

- 随影：`crates/shadebar-app/src/{ui,render,window}.rs`，约 4500 行，自绘控件、
  720×560 四页签（任务栏 / 采样 / 托盘 / 诊断），无一处分层主题系统，无深色模式。
- 栏匠：**没有窗口**，只有托盘右键两个开关。

用户要求：两个产品用**同一套窗口**，随影旧窗口彻底舍弃，界面参考同作者的
PointHub（Tauri 2 + React + TypeScript + Vite）但**不能长得一样**，要有自己的风格。

## 决策

窗口层统一改用 **Tauri 2 + React 18 + TypeScript + Vite**，落在一个新 crate `wb-ui` 里，
两个产品各自依赖它、用**能力集**（capabilities）决定显示哪些节。

## 代价（都是实测/估算，不修饰）

| 项 | 原生 D2D（现状） | Tauri + WebView2 | 变化 |
|---|---|---|---|
| exe 体积 | 526 KB（栏匠） | 预计 3–5 MB | 明显变大 |
| 窗口打开时的内存 | 进程内绘制，增量几十 MB | 多一个 WebView2 渲染进程，约 50–100 MB | 窗口开着时才有 |
| 运行时依赖 | 无 | Win11 自带 WebView2；Win10 需另装 | 新增一项前置条件 |
| 改一个界面的成本 | 改 Rust → 重编 → 重发 | 改 TSX/CSS → 重编前端资源 | 快一个数量级 |
| 两个产品共用窗口 | 不可能（各自手绘） | 天然（同一套 crate + 前端） | 这是本轮目标的根 |

**托盘常驻的 NFR-02（≤20 MB）不受影响**：窗口没打开时 WebView2 进程不存在，
托盘仍走原有原生路径。

## 被否掉的选项

1. **继续 D2D，只借视觉语言** —— 体积和依赖不变，但同样完成度的界面工作量是数倍，
   而且"两个产品共用一套窗口"这个目标要靠复制粘贴实现，违反用户明确要求。
2. **裸 WebView2（不引 Tauri）** —— 体积小一点，但没有前端构建链与 IPC 抽象，
   PointHub 的 TSX 经验只能"看着改"，得不偿失。

## 后果

- 新增 `crates/wb-ui`（Rust 侧）与其内嵌前端 `crates/wb-ui/ui`。
- 前端构建产物 `ui/dist` **入库**：`cargo build` 不依赖 Node，新克隆可直接编。
  改前端后必须 `npm run build` 并一起提交。
- 旧的 `ui/render/window` 三个模块在 G3 物理删除（不保留、不做兼容开关）。
- 回滚只能靠 Git：G3 的提交必须单独、干净。

## 附：为什么窗口起在独立线程

两个产品的主线程都在跑自己的 Win32 消息循环（托盘的 `Shell_NotifyIcon` 回调、
第二实例激活、`TaskbarCreated` 广播都挂在上面）。Tauri 的事件循环会**独占**一条线程。

选择：**保留既有消息循环不动，Tauri 起在专门的窗口线程上**。

- 好处：托盘的既有行为（已实机验收多轮）零改动，窗口出问题也不拖垮托盘。
- 代价：多一条线程、多一处跨线程状态（用 `Arc<Mutex<Runtime>>` 串起来）。

**必须显式调 `tauri::Builder::any_thread()`，否则必崩**——这一条是踩出来的：

```text
thread 'wb-ui-window' panicked at tao-0.38.0/src/platform_impl/windows/event_loop.rs:176:
Initializing the event loop outside of the main thread is a significant
cross-platform compatibility hazard. If you absolutely need to create an EventLoop
on a different thread, you can use the `EventLoopBuilderExtWindows::any_thread` function.
```

tao 默认**拒绝**在非主线程建事件循环（跨平台一致性考虑），Tauri 为此暴露了
`Builder::any_thread()`。release 下 `panic = "abort"`，所以漏了这一行不是"窗口打不开"，
而是**整个进程当场消失**，日志停在最后一条、什么都不留。

`any_thread()` 只存在于 Windows/Linux——macOS 没有对应物，本项目也不出 macOS 版。

若将来要改回主线程，改动点是 `wb_ui::Window::open`，外加两个 `main.rs` 的循环结构。
