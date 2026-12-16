# 栏匠 BarWright · 随影 ShadeBar

**两个 Windows 11 任务栏小工具。** 不弹 UAC、不改系统文件，退出即恢复原样。

[![Release](https://img.shields.io/github/v/release/Yi-One1/BarWright?label=release&color=2f81f7)](https://github.com/Yi-One1/BarWright/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/Yi-One1/BarWright/total?color=2ea043)](https://github.com/Yi-One1/BarWright/releases)
[![License](https://img.shields.io/github/license/Yi-One1/BarWright?color=2ea043)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows%2011-0078D4)](#系统要求)

## 这是什么

| 产品 | 做什么 | 什么时候需要它 |
|---|---|---|
| **随影 ShadeBar** | 任务栏上的时间、日期、托盘图标、运行中指示条，按背后壁纸的明暗自动选深色还是浅色 | 用 TranslucentTB 把任务栏调成透明/模糊后，时钟和图标糊在壁纸上 |
| **栏匠 BarWright** | 任务栏按钮不再强制合并、标签可以隐藏，另附同一套自适应着色 | 怀念 Win10 的任务栏，或想让任务栏更干净 |

两个产品同仓库、**同版本号、同 tag、同一个 Release**，一起出包；共用一套窗口与设置项，各提供便携版与安装版。

> 目录划分与新增功能的落位规则见 [`docs/00-repo-layout.md`](docs/00-repo-layout.md)，
> 接手进度与决策见 [`progress.md`](progress.md)。

<p align="center">
  <img src="docs/images/barwright-main.png" width="780" alt="栏匠主界面：左侧导航与卡片式设置项">
</p>

<p align="center"><sub>主界面（浅色主题，跟随系统；截图摄于 1.13.5，界面与本版一致）。深色与自定义强调色在设置 →「外观」里切换。</sub></p>

## 下载

最新版：[**v1.16.0**](https://github.com/Yi-One1/BarWright/releases/latest)。每个产品两份，按用途挑一份即可：

> 1.14.0 / 1.14.1 的原生窗口试验版已撤回：本版恢复为 Tauri 2 + WebView2 界面，保留 Rust 注入载荷；配置与数据目录不变。已安装 1.14.x 的版本可直接自动更新到本版。

| 你的情况 | 下哪个 | 装到哪 / 怎么更新 |
|---|---|---|
| 希望进开始菜单、能自动更新 | `栏匠BarWright-v1.16.0-x64-setup.exe` | 装到 `%LOCALAPPDATA%\Programs\BarWright`（当前用户、不弹 UAC），带开始菜单快捷方式与卸载项；**自动更新**静默下载安装 |
| 不想安装、放哪都能跑 | `栏匠BarWright-v1.16.0-x64-portable.zip` | 免安装，解压即用；**自动更新**只提示新版本并打开发布页，不替换文件 |

随影同理（`随影ShadeBar-v1.16.0-x64-setup.exe` / `-x64-portable.zip`）。

五点需要知道：

* **Release 上的文件名是英文**：GitHub 会重命名含非字母数字字符的资产名（官方文档明确），所以发布前把中文名复制成英文名再上传（如 `BarWright-v1.16.0-x64-setup.exe`）；本地 `dist\` 仍保留中文名，两者是同一份文件。
* **1.13.5 起资产名带架构、便携版改 zip**：安装版为 `BarWright-v1.16.0-x64-setup.exe`，便携版为 `BarWright-v1.16.0-x64-portable.zip`（内含 exe、`LICENSE.txt`、`使用说明.txt`，解压即用）。更新器只认带 `-x64-` 的新名。
* **旧客户端过渡只此一次**：≤1.13.4 的安装版认无架构的旧名，所以 1.13.5 的 Release 额外挂了一份 `BarWright-v1.13.5-setup.exe` / `ShadeBar-v1.13.5-setup.exe`；升到 1.13.5 后改认 `-x64-` 新名，之后不再发布旧名。
* **1.13.2 及更早的安装版需手动装一次**：它们只认下划线命名，没赶上 1.13.3 桥接包的，需要手动装一次 1.13.5（之后恢复自动更新）；这两个旧版本的 Release 页面保持原样，资产不删。
* **更老的安装版**：1.8.1–1.10.0 的更新器只认 `.sha256` 文件，需手动装一次 1.10.1 或更新版；栏匠 0.4.0 只认 `barwright-v*` tag，需手动装一次 1.7.0 或更新版。

## 功能

### 随影：任务栏自适应着色

实时采样任务栏自身的背景亮度，分区判断该用浅色还是深色，把结果直接写到元素画刷上——不需要手动挑颜色。

| 着色对象 | 说明 |
|---|---|
| 时间 / 日期 | 按时钟区背景亮度分别取浅色或深色 |
| 系统托盘图标 | 字形图标可着色；微信、QQ 等程序自绘的位图图标保持原样 |
| 「显示隐藏的图标」箭头 | 直接给 `SystemTray.ChevronIconView` 写前景色 |
| 运行中指示条 | 正常态 / 选中态可分别配色，系统强调色不再覆盖 |
| 图标背景 | 对应系统默认 / 悬停 / 选中 / 通知四态，各配暗底与亮底一色 |
| 图标边框 | 悬停 / 选中两态，复用系统 1px 槽位，只改颜色不改厚度 |

**不动的部分**：开始菜单、通知中心、应用内配色。影响面严格限制在任务栏。

四态背景有优先级：**通知 > 悬停 > 选中 > 默认**。悬停压在已选中图标上也显示悬停色；切换走 XAML 原生动效（70/50 ms），不逐帧写属性。系统悬停其实分两种值（未选中 50%、已选中 70%），配置只存基础值，运行时 +20、封顶 100%。

**判定粒度可切换**：默认「分区独立」——时钟区、托盘区、图标区各自采样各自判定，左深右浅的壁纸也能各段选对；也可切成「全任务栏统一」，三区取平均共用一个结论。粒度只影响明暗判断，不影响配色。

### 栏匠：任务栏松绑

* **合并任务栏图标**：可开可关，默认**不合并**（写 `TaskbarGlomLevel=2`，并广播 `WM_SETTINGCHANGE`；只写注册表不广播不生效）。首次改动前把原值记进 `data\glom-unmerge.state`，退出时照它还原。
* **隐藏任务栏标签**：默认开启（把任务栏按钮内 `LabelControl` 的 `Visibility` 置为 `Collapsed`）。要求 Build ≥ 22631。
* **颜色自适应**：与随影同一份载荷、同一套判定，默认开启（采样间隔 1.0s、图标区宽度 33%、图标区起点默认「跟随系统」：任务栏图标左对齐时从左侧取样、居中时以图标区为中心，系统设置一改下一拍就跟随）。这些默认值只属于栏匠。

设了默认值之外的东西也不用担心跑丢：亮度阈值与平滑系数不显示在界面上，但值仍落盘、仍参与换算，隐藏的只是入口。

## 安装与上手

1. 下载上面的 exe，双击。
2. 托盘出现图标即已生效——没有安装向导，也没有「应用」按钮。
3. 托盘图标**左键单击 / 双击**的动作可在设置里分别选择（无操作 / 打开软件界面）；打开软件界面会回到上次关闭前的界面（含所在节）、窗口大小与位置（重启软件回到默认 880×620 居中）。**右键**是菜单：主界面 / 设置 / 版本号 / 退出。

窗口点关闭默认**关掉界面并释放 WebView2 内存**，进程留在托盘；想让它连进程一起退出，在设置 →「通用」→「关闭窗口时」改成「退出程序」。

系统通知（例如重复启动时的「已在运行」气泡，以及随影首次启动的引导气泡）统一使用产品自身的白底图标：通知归属身份绑定为 `Yi-One1.BarWright` / `Yi-One1.ShadeBar`，不再出现 Windows 默认的蓝色信息圈或深底反色图标。

## 界面

两个产品共用同一套窗口（`crates/wb-ui`，Tauri 2 + React），**只有一个窗口、窗口内分两页**。顶部是自绘标题栏（左侧产品名与版本号，右侧最小化 / 最大化 / 关闭；整条可拖动、双击最大化）。功能页左栏顶部是品牌区，左下角「设置」进设置页。

**设置页三节**（两产品一致）：

* **通用**：开机自启动、启动时最小化（**只对开机自启生效**，手动打开始终显示主界面）、关闭窗口时（隐藏到托盘 / 退出程序）、左键单击托盘图标、左键双击托盘图标（各自可选「无操作 / 打开软件界面」）、数据目录（可改到别处，配置 / 日志 / 载荷一起搬）。
* **外观**：四档主题（跟随系统 / 浅色模式 / 深色模式 / 自定义），用带预览的磁贴并排；自定义可选橙 / 粉 / 绿 / 蓝 / 紫五套主题色，其余主题下该项灰显。
* **关于**：版本与作者、仓库与许可、更新。发现新版本时状态下方展开更新内容，按钮由「检查更新」变为「更新」（安装版）或「手动更新」（便携版）。

设置页左栏有搜索框（按节名 / 卡片名 / 行标题过滤，`Ctrl+F` 聚焦）；每个功能节与设置的通用 / 外观都能「恢复默认设置」（只重置本节，已是默认值时置灰）。

**随影的功能页**只有「颜色自适应」：基本 / 配色 / 判定区域三张卡。图标背景四态、图标边框两态、两种指示条、托盘图标、时间日期，各一组「暗底 / 亮底」取色与独立透明度。总开关关闭时其下全部灰显（总开关本身仍可操作）。

**栏匠的功能页**是「任务栏图标」+「颜色自适应」。只有两三个短选项的项（如判定粒度、图标区起点）用**分段按钮**直接点选，不展开下拉。

配置改动即生效并落盘到数据目录的 `config.json`，不需要「应用」按钮。文件是结构化 JSON（`schema: 2`，按「任务栏 / 着色 / 外观 / 通用」分段），两个产品同一套结构；旧版的位置数组会在首次启动时自动迁移并写回，**回退到 1.15 及更早版本会读到不认识的格式**：程序不崩溃，把旧文件改名成 `.bak` 后用默认值启动。

## 工作原理

```text
任务栏自身条带（顶边下 3/5/7 px，三行取中位数）
      │  分区：时钟 93~99% / 托盘 84~93% / 图标区可调
      ▼
感知亮度 → EWMA 平滑 → 双阈值迟滞 → 二值化（亮 / 暗）
      ▼
浅色端 / 深色端（五类内容各自配置，默认 #FFFFFF / #000000）
      ▼
共享内存 IPC（80 字节）→ 已注入 explorer 的载荷
      ▼
CoreDispatcher 编组到 XAML UI 线程 → IVisualTreeService::SetProperty 改画刷
```

四条关键约束，都是真机踩出来的：

* **必须采任务栏自身的条带**。TranslucentTB 模糊后任务栏显示的颜色与它上方的壁纸并不相同，采上方会判反。
* **元素按 Name 定位**（`TimeInnerTextBlock`、`DateInnerTextBlock`、`RunningIndicator` 等），不依赖符号、偏移或版本号。
* **每条写完都回读校验**，避免「返回 S_OK 但屏幕没变」。
* **退出时逐层还原**：指示条选中态的画刷有多层，先按画刷对象记录原色，退出时按内容映射写回，再用句柄表兜底。因此退出后**不需要重启资源管理器**。

走的是官方 `IXamlDiagnostics` + `IVisualTreeService` 接口，没有内存补丁。

机制细节、元素定位表与全部实测数据见 [`docs/03-recolor-mechanism.md`](docs/03-recolor-mechanism.md)；
想看大白话版（每个区域怎么改、出问题怎么查）读 [`docs/04-recolor-guide.md`](docs/04-recolor-guide.md)。

## 系统要求

| 项 | 要求 |
|---|---|
| 操作系统 | Windows 11（26H2 Build 26300.9974 实测）；Windows 10 未验证；栏匠「隐藏标签」需 Build ≥ 22631 |
| 架构 | x86_64 |
| 运行库 | **无需安装 VC++ 运行库**（静态 CRT） |
| 权限 | 普通用户，`asInvoker`，**全生命周期 UAC = 0** |
| 网络 | 仅检查更新时访问 `api.github.com` / `github.com`（失败回退 `releases.atom`）；无遥测、无后台上传 |
| 体积 | 单 exe 约 3.6–3.7 MB（硬上限 4096 KB）。载荷 DLL 内嵌，运行时释放到各自数据目录 |
| CPU | 托盘常驻约 **0.05%** |

打开窗口后由 WebView2 另起渲染进程，所以「常驻内存 ≤ 20 MB」的旧口径不再适用。

## 与其它工具共存

* **TranslucentTB**：可共存。两者都连 XAML 诊断，它的 `ExplorerTAP` 若后连接会独占增量事件流；随影会在首连后自动重连，并在它每次启动时重新夺回席位。透明/模糊照常生效，随影只改元素颜色。
* **CTM 类工具**：会抢同一个 `TextBlock`，同时开启颜色会打架，建议只留一个。随影不检测也不改动别人的设置。
* **栏匠的「隐藏标签」与着色**：**已知限制——同一 explorer 只能有一个 XAML 实时消费者。** 后连接者拿到增量事件流，先连接者**静默失效**（不报错，表现是「设置看起来开着却不生效」）。本版不做共存仲裁，也不自动检测；换用哪一边之后，重启资源管理器可清掉旧载荷再重新生效。

## 命令

| 命令 | 行为 |
|---|---|
| 双击 / 无参数 | 单实例常驻托盘并生效；连续双击进程数恒为 1 |
| `--main` | 启动并直接打开主界面（一键预览脚本用） |
| `--settings` | 启动并直接打开设置页 |
| `--status` | 打印数据目录 / 互斥体 / 管道名 / 关键开关 |
| `--check-update` | 查一次更新（联网，不打开窗口） |
| `--version` | 打印 `随影 ShadeBar v1.16.0`（栏匠打印自己的名字） |
| `--help` | 打印用法 |

## 常见问题

**会被杀软或 SmartScreen 拦吗？**
可能。注入 explorer 的行为天然敏感，未签名程序首次运行也会触发 SmartScreen。被拦时任务栏恢复系统默认外观，不会卡死；载荷日志（便携版在 `data\payload.log`）会记 `远程 LoadLibraryW 失败`。

**为什么「隐藏标签」和着色不能同时开？**
不是设计取舍，是 explorer 的硬限制：一个进程里只能有一个 XAML 实时消费者。两个载荷各订阅一次时，先连的那个只剩快照，开关会「看起来打开但没反应」。所以栏匠的两个功能已经并进了同一份载荷，但与随影同时开仍会互抢。

**退出后我的设置还在吗？**
在。退出只把系统还原成启用前的样子（注册表写回原值、任务栏标签恢复、颜色逐层写回），配置本身不动。下次启动仍按你上次的选择重新应用——「退出」等于「先不生效」，不等于「把设置忘了」。

**任务栏突然变回原样，是崩了吗？**
大概率是载荷被系统回收或被杀软拦下。载荷有 5 秒心跳看门狗，宿主不在就自行还原，所以不会把任务栏留在半改状态。看 `payload.log` 能确认原因。

**支持多显示器吗？**
1.x 只处理含任务栏的主屏。

**数据存在哪？日志会不会越滚越大？**
默认在 exe 同级的 `data`（便携版 = 解压目录，安装版 = 安装目录），含 `config.json`、日志与载荷 dll。可在设置 →「通用」→「数据目录」改到别处，配置 / 日志 / 载荷会一起搬过去；新位置记在 `HKCU\Software\BarWright\DataDir`。日志单个超过 2 MiB 时在**下次启动**归档为 `.1`、`.2`、`.3`，只留 3 份。

**怎么彻底关掉开机自启？**
自启只是 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下的一个值（`ShadeBar` / `BarWright`），在设置里关掉即可；也可以在任务管理器「启动」页停用。全程不弹 UAC、不生成额外文件。

**为什么不给微信、QQ 的托盘图标改色？**
位图无法单色化，硬染会丢掉图标本身的辨识度。

## 构建

需要 Rust（`rust-toolchain.toml` 锁定 stable 与 `x86_64-pc-windows-msvc`，实测 1.99.1）、Visual Studio 2022 Build Tools 的「Desktop development with C++」工作负载（提供 MSVC 链接器与 Windows SDK）、Windows 11 SDK。注入载荷 `crates/shadebar-inject` 是纯 Rust cdylib（静态 CRT），不再编译或加载 C++ 载荷。

**前端不用装 Node 也能编**——`crates/wb-ui/ui/dist` 已入库。只有改界面时才需要：

```bash
cd crates/wb-ui/ui && npm ci && npm run build   # 改完把 dist 一起提交
npm test                                        # 51 项契约测试（串行）
```

改界面前先读 [`PROJECT-DESIGN.md`](PROJECT-DESIGN.md)（选了哪套设计系统、哪些地方与 Windows 官方不同及理由）与 `crates/wb-ui/ui/src/styles.css` 顶部的主题分工注释。`npm test` 锁住字号梯度、圆角两级、间距网格、阴影变量、光标与主题悬停；红了先看是不是「改了值却没登记例外」。

**测试**（提交前两条都要跑）：

```bash
cargo test --release --workspace   # 446 passed / 1 ignored
cd crates/wb-ui/ui && npm test     # 51 passed / 7 个文件
```

**编译顺序不能反**：

```bash
# 1) 先编 Rust 注入载荷（产出 ShadeBarTap.dll，两产品共用）
bash payload/build.sh

# 2) 再编宿主
cargo build --release
```

两个 app 的 `build.rs` 都会读取 `payload/build/ShadeBarTap.dll` 并计算内容指纹，指纹进入载荷文件名。内容一变文件名就变，explorer 里不会因为「同名模块已加载」而静默跑旧代码。

**出包**：`.\build.ps1 -Product shadebar|barwright`，跑完五项门禁后产出到 `dist\`：

```text
dist\栏匠BarWright-v1.16.0-x64-setup.exe
dist\栏匠BarWright-v1.16.0-x64-portable.zip
```

便携 zip 里固定三项：`栏匠BarWright.exe`（或 `随影ShadeBar.exe`）、`LICENSE.txt`、`使用说明.txt`，解压到任意目录双击即可。`dist\` 根目录**只放当前版本**，历史件在 `dist\历史版本\`，同名不覆盖（新构建写成 `.new.exe` / `.new.zip` 保留原件）。换版本后把上一版挪进去。

自动更新的 SHA-256 直接读 GitHub Release 资产的 `digest`，**不再生成或上传 `.sha256`**。安装器用 `makensis`（Tauri 缓存里的 NSIS 或系统 NSIS 3）；本机没有 makensis 时脚本明确报错，不会静默跳过。

**版本号只有一个来源**：各产品 crate 的 `[package] version`。workspace 的 `[workspace.package] version` 只管内部库，不代表产品版本——因此文件名 / 关于页 / exe 属性三处不会漂移。

**验收与预览**：右键 `1. 栏匠BarWright一键启动预览.ps1` 或 `2. 随影ShadeBar一键启动预览.ps1`
→「使用 PowerShell 运行」（若系统用 Windows PowerShell 5.1 打开，脚本会自动切到
PowerShell 7 并新开一个窗口）。脚本会先关掉已运行的实例，再重新编译并启动 `target\`
里的最新版（不覆盖 `dist\` 里的打包 exe）；启动后终端窗口实时滚动显示本次实例的日志，
方便核对软件做了什么。软件被放进「关闭即终止」的作业对象——**关掉该窗口会同时退出软件，
软件退出时窗口也会自动关闭**。只有载荷 DLL 变化时才重启资源管理器。

## 项目结构

```text
crates/wb-core/       家族共享核心：引擎、几何、直方图、判定 + 身份 + 功能契约
crates/wb-recolor/    着色本体：采样 / 判定 / IPC / 注入 / 服务线程（两产品共用）
crates/wb-settings/   配置模型：Settings 结构 + serde + schema 2 落盘与旧格式迁移（两产品共用）
crates/wb-glom/       「不合并按钮 + 隐藏标签」（栏匠专用）
crates/wb-shell/      产品无关的壳：配置落盘、托盘、单实例、消息循环、日志、载荷释放
crates/wb-ui/         共享窗口层：Tauri 2 + 节清单 + IPC + 内嵌 React（dist 已入库）
crates/shadebar-app/  随影主程序
crates/barwright-app/ 栏匠主程序
crates/shadebar-inject/ 注入载荷（Rust cdylib：着色 + 隐藏标签，两产品共用）
payload/              载荷构建脚本与产物目录（build.sh 调 cargo 产出 ShadeBarTap.dll）
installer/            NSIS 安装脚本（两产品各一份）
resources/            图标、清单、Win32 资源脚本
tools/                回归检查（14 个 check_*.py）、真机取证、探针与预览脚本
docs/                 需求 / 架构 / 改色机制 / 设计评审 / ADR / 历史 Release 文案
evidence/             真机证据（改色与还原截图、载荷日志）
dist/                 发布产物（不进仓库，只走 GitHub Releases）
```

完整说明见 [`docs/00-repo-layout.md`](docs/00-repo-layout.md)。

## 已知限制

1. **需要注入 explorer**：这是元素级着色的唯一可行路径。写错会让任务栏重启——不损坏系统，重启资源管理器即恢复；订阅失败时载荷立刻收手。
2. **可能被杀软 / SmartScreen 标记**：见「常见问题」。
3. **Windows 大版本更新后可能失效**：元素按 Name 定位，比按偏移稳，但微软仍可能改名。失效表现是「颜色不再变化」，不会崩溃。
4. **第三方托盘位图图标不改色**：无法单色化。
5. **仅主屏**：多显示器的副屏任务栏不处理。
6. **状态条选中态**改的是画刷自身的 `Color` 而非元素 `Fill`，因此不受视觉状态优先级影响（v1.1.3 起支持）。
7. **一份历史结论已作废**：v1.0.0 曾判定「任务栏改色不可用」，被证伪的是当时两条自制路线（叶函数近跳转、`OnApplyTemplate` 期间走查 XAML），共同错误是在任务栏构建期重入并跨时点持有瞬态指针。过程见 [`docs/03-recolor-mechanism.md`](docs/03-recolor-mechanism.md)。

## 许可

[MIT](LICENSE)。变更记录见 [`CHANGELOG.md`](CHANGELOG.md)。
