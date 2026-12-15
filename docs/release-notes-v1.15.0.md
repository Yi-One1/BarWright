# 栏匠 BarWright / 随影 ShadeBar v1.15.0

本版为 MINOR：**窗口层恢复为 Tauri 2 + WebView2，保留 Rust 注入载荷；新增托盘左键单击 / 双击独立设置，并记住上次界面**。
配置结构自动迁移，不需要手工改 `config.json`。两产品同版本、同 tag、同一个 Release。

## 改了什么

### 窗口层恢复为 Tauri 2 + WebView2

1.14.0 / 1.14.1 试过原生 Rust 窗口（Win32 + Direct2D），但界面观感没有达到预期，本版撤回该改动：
窗口层回到之前的 Tauri 2 + WebView2 实现。功能、设置项、配置结构与数据目录不变。

注入载荷仍为 Rust cdylib（`crates/shadebar-inject`），不再编译或加载 C++ 载荷；
并修复了宿主退出后待命状态反复写日志的问题。

### 托盘左键单击 / 双击独立设置

设置 →「通用」新增两项：

| 设置项 | 选项 | 默认 |
|---|---|---|
| 左键单击托盘图标 | 无操作 / 打开软件界面 | 无操作 |
| 左键双击托盘图标 | 无操作 / 打开软件界面 | 打开软件界面 |

旧版「托盘左键动作」配置按原选择自动迁移：
单击模式 → 单击打开 / 双击无操作；双击模式 → 单击无操作 / 双击打开。
「打开软件界面」会回到上次隐藏到托盘前的页面与所在节；重启软件仍从主界面开始。

### 其他

- 项目署名统一为「毅One」（Cargo / LICENSE / exe CompanyName / 安装器 Publisher）。
- `docs/images/barwright-main.png` 仍为 1.13.5 的 Tauri 界面截图，与本版界面一致。

## 下载

| | 文件名 |
|---|---|
| 安装版（能自动更新） | `栏匠BarWright-v1.15.0-x64-setup.exe` |
| 便携版（解压即用） | `栏匠BarWright-v1.15.0-x64-portable.zip` |

随影同理，把产品名换成 `随影ShadeBar`。Release 资产使用英文名
（`BarWright-v1.15.0-x64-setup.exe`、`BarWright-v1.15.0-x64-portable.zip` 及 ShadeBar 对应文件），
本地 `dist\` 的中文名与它是同一份文件。本版只挂两产品各一份安装包与便携 zip 共 4 个资产。

## 兼容与升级

- **无需手工迁移**：`config.json`、数据目录与设置项保持兼容；旧版托盘左键动作会自动迁移。
- **1.13.5 与 1.14.x 安装版**：照常通过 `-x64-setup.exe` 自动更新到本版。
- **1.13.2 及更早安装版**：先经 1.13.5 Release 的一次性旧名兼容包升到 1.13.5，再自动升级；
  未走桥接包的需要手动装一次 1.13.5 或更新版。
- **便携版**：下载新 zip 解压覆盖即可；自动更新只提示并打开发布页。

## 验证

- `cargo test --release --workspace`：442 passed / 0 failed / 1 ignored
- `cargo test --profile release-inject -p shadebar-inject`：10 passed
- `npm test`：45 passed / 6 个文件
- 两产品 `build.ps1` 的 formal / verify 五项门禁全绿，程序 FileVersion 均为 1.15.0.0
- 两个便携 zip 解压后运行 `--version`，均输出 v1.15.0
