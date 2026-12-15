# 栏匠 BarWright / 随影 ShadeBar v1.14.0

本版为 MINOR：**运行时改为纯 Rust**——窗口层不再使用 Tauri / WebView2，注入载荷不再使用 C++。
界面、交互、配置结构与数据目录都不变，不需要迁移；后台内存占用约降 84%，exe 体积约降 68%。
两产品同版本、同 tag、同一个 Release。

## 改了什么

### 后台占用大幅下降

同机、相同空白配置（功能开关关闭，仅常驻托盘）、窗口关闭后静置 10 秒采样：

| 指标 | 改前（Tauri + WebView2） | 改后（原生 Rust） | 变化 |
|---|---|---|---|
| 后台进程数 | 7（主进程 + 6 个 WebView2） | 1 | 少 6 个 |
| 后台工作集 | 约 455.8 MB | 约 73.8 MB | 约 -84% |
| 后台私有提交 | 约 219.4 MB | 约 38.1 MB | 约 -83% |
| 可见窗口工作集 | 约 432.6 MB | 约 82.4 MB | 约 -81% |
| exe 体积 | 3.77 MB | 1.22 MB | 约 -68% |
| 启动到窗口可见 | 约 125~175 ms | 约 113~121 ms | 相当 / 略快 |
| 空闲 CPU | 0.0% | 0.0% | 持平 |

最大占用来源 WebView2 的 6 个子进程（约 378 MB）已完全移除。注入 explorer 的载荷 DLL
从 C++ 改为 Rust（约 409 KB，原 304 KB），仍以静态 CRT 构建，不依赖 VC++ 运行库。

### 运行时不依赖浏览器和前端

- 窗口层改为 Win32 + Direct2D / DirectWrite 原生绘制：窗口、消息循环、布局、命中区、
  悬停 / 拖动 / 滚动、弹窗、搜索框全部由 Rust 实现；窗口隐藏 / 最小化时释放渲染资源。
- 删除 Tauri、WebView2 与整个 React / TypeScript / Vite / CSS 前端目录，不再启动
  `msedgewebview2.exe`，也不需要 Node / npm。
- 注入载荷改写为 Rust cdylib（`crates/shadebar-inject`），与宿主共享内存 IPC 保持兼容；
  着色与隐藏标签仍由同一份载荷完成。

### 界面保持原来的观感

- 按旧版 SVG 原始路径重绘设置齿轮、外观等图标，恢复圆头描边细节。
- 文字与控件按 DirectWrite 字体真实 `ascent/descent` 计算行基线，恢复与旧版一致的垂直对齐。
- 窗口 / 任务栏图标改为从高清 logo 按 DPI 生成多尺寸图标，恢复白色圆角底板。
- 去掉 `WS_THICKFRAME` 下偶发的 1px 灰色边框。
- 禁用态的开关、滑块、分段项、磁贴、色块、路径与按钮按原 CSS 组透明度口径预混，恢复一致的变灰效果。
- 宿主退出后载荷只还原一次并静默待命，不再反复还原和刷写 `payload.log`。

## 兼容与升级

- **无需迁移**：`config.json`、数据目录、设置项与功能行为不变，可直接覆盖安装或替换便携版 exe。
- **1.13.5 安装版**：照常通过 `-x64-setup.exe` 自动更新到本版。
- **1.13.4 及更早安装版**：先经 1.13.5 Release 的一次性旧名兼容包升到 1.13.5，之后自动升到本版；
  1.13.2 及更早若未走桥接包，需手动装一次 1.13.5 或更新版。
- **便携版**：只提示新版本并打开发布页，下载新 zip 解压覆盖即可。

## 下载

| | 文件名 |
|---|---|
| 安装版（能自动更新） | `栏匠BarWright-v1.14.0-x64-setup.exe` |
| 便携版（解压即用） | `栏匠BarWright-v1.14.0-x64-portable.zip` |

随影同理，把产品名换成 `随影ShadeBar`。Release 资产使用英文名
（`BarWright-v1.14.0-x64-setup.exe`、`BarWright-v1.14.0-x64-portable.zip` 及 ShadeBar 对应文件），
因为 GitHub 会重命名含非字母数字字符的资产名；本地 `dist\` 的中文名与它是同一份文件。
本版不再发布无架构旧名资产，只挂两产品各一份安装包与便携 zip 共 4 个资产。

## 验证

- `cargo test --release --workspace`：455 passed / 0 failed / 1 ignored
- `cargo test --profile release-inject -p shadebar-inject`：10 passed
- 两产品 `build.ps1` 的 formal 门禁与随影 verify 门禁全绿，FileVersion 均为 1.14.0.0
- 两个便携 zip 解压后运行 `--version`，均输出 v1.14.0
