# 栏匠 / 随影 研发进度

> 最后更新：2026-12-07（v1.11 开发中，v1.10.1 为当前发布版）。
> 本文件只保留“新开对话需要立刻知道”的内容；历史细节看 `CHANGELOG.md` 与 `git log`，
> 需求基线看 `docs/01-requirements.md`，架构看 `docs/02-architecture.md`，改色机制看
> `docs/03-recolor-mechanism.md`。

## 1. 当前状态

- 仓库：`Yi-One1/BarWright`，MIT 协议不可变；栏匠与随影自 1.7.0 起共用版本号、同一 tag、
  同一个 Release。
- 版本：**1.10.1**（上一版 v1.10.0，2026-12-06）。两产品一起出包，共 4 个发布资产
  （2 个便携 exe + 2 个安装器；不再带 `.sha256`）。
- 发布：tag `v1.10.1`（commit `49268f3`）→
  [Release v1.10.1](https://github.com/Yi-One1/BarWright/releases/tag/v1.10.1)，
  4 个资产已上传（不再有 `.sha256`）；GitHub 页面显示时滤掉文件名中的中文，属正常现象。
- 测试基线：`cargo test --release --workspace` = **394 单元/集成 + 1 文档 = 395 passed /
  0 failed / 1 ignored**；`payload/build.sh` 编译通过；两产品 release 构建通过。
- 环境：Windows 11 26H2 Build 26300.9974，PowerShell 7，NSIS（`makensis`）。
- 发布方式：`build.ps1 -Product <shadebar|barwright>` 五项门禁 → `dist/` → `gh release create`。
- 预览：`1. 栏匠BarWright一键启动预览.bat` / `2. 随影ShadeBar一键启动预览.bat`，
  自动停旧实例、按载荷哈希决定是否重启 Explorer、实时跟随最新运行时日志、关闭窗口即退出软件。

## 2. 已完成的事项

### 2.0 v1.11（开发中，未发布）

- **日志轮转**：`wb-shell/logging.rs` 新增 `rotate_on_start`，两个产品在 `storage::prepare()`
  之后各调一次；单文件超 **2 MiB** 归档为 `*.log.1`，旧的顺延 `.2`/`.3`，只留 3 份。
  **只在启动时检查**——运行中换文件会让一键预览的 `Get-Content -Wait` 失去跟随目标。
  载荷自己的 `payload.log` 早已在 C++ 侧 256 KB 截断，本次不动。
- **崩溃恢复（轻量自愈，不加看门狗进程）**：新增 `wb-shell/session.rs`。
  运行期间在数据目录留 `running.session`（`Drop` 删除），启动时若发现标记仍在，
  说明上次没收尾 → 日志记一条「上次未正常退出（pid/时间/版本）」并清掉
  `config.json.tmp` / `config-export.json.tmp`。`logging::install_panic_hook` 把 panic 的
  线程名、文件行号与原因写进日志——release 是 `panic=abort`，钩子是崩溃前唯一机会。
  任务栏颜色/隐藏标签的还原仍由载荷 5 秒心跳看门狗兜底，宿主侧不重复实现。
  配置落盘本来就是「tmp + 改名」原子写并留 `.bak`，本次未改。
- **外观-主题改成磁贴**：主题四档由下拉改为四个带预览缩略图的磁贴（`Control::Tiles`），
  模仿 Barline 的「设置-外观-窗口主题」；文案仍是「浅色模式 / 深色模式」，主题色仍是
  五个圆角矩形色块。「自定义」磁贴的预览圆点跟随当前主题色。命令没变——磁贴与下拉共用
  `SetChoice`，后端只在 `dispatch` 里多认一种控件；`choiceWhen` 联动（主题色仅在自定义
  时可点）在前端同步认 `tiles` 的当前值。预览图全部由 CSS 绘制，不引图片。

### 2.1 v1.10.1（上一轮）

- **更新校验改用 GitHub 资产哈希**：`wb-shell` 更新器直接读 Release 资产 `digest`
  （`sha256:<hex>`），下载安装包后本地计算并比对；拿不到 sha256 摘要时不自动安装。
- **不再生成 `.sha256`**：`build.ps1` 删除 `Write-Checksum`，发布只上传 4 个 exe。
- **兼容代价**：1.8.1–1.10.0 的旧更新器只认 sidecar，需要手动安装一次 1.10.1。

### 2.2 v1.10.0

- **四态图标背景重新实现**：系统用 Storyboard 独占 `BackgroundElement`，普通属性写入会被
  持续刷掉；改为在同一父面板自建一层 `Border`（复制系统块的圆角 / 边距 / Grid 行列），
  四态背景与边框都画在自建层。背景总开关打开时隐藏系统块；**系统共享画刷零写入**。
- **即时响应**：悬停走 `TaskListButton.PointerEntered/Exited`，选中走
  `RunningIndicator.SizeChanged`，回调里立即 `UpdatePlate`；250 ms 轮询只作兜底。
- **通知闪烁**：自建层按 40 ms 采样系统画刷 alpha 驱动 `Opacity`，复刻原生节奏；
  读不到时退回 1 s、0.282 ↔ 1.0 的复刻曲线。
- **托盘隔离**：只对 `TaskbarFrameRepeater` 下的应用按钮建层/挂监听，托盘、`^`、
  开始/搜索不再串色。
- **固定但未启动的图标**：应用按钮判定不再要求 `RunningIndicator`，这类图标的悬停背景
  与边框也能正常染色。
- **通知/选中串色修复**：系统会复用同一支画刷；分类改为读当前 RGB（只有暖红/橙算通知），
  并保留 300 ms 余温，不再按画刷对象地址缓存。
- **四个背景改名**：（默认 / 悬停 / 选中 / 通知）→【图标背景·默认 / ·悬停 / ·选中 / ·通知】，
  配置键同步为 `color.bg-*-on-dark` / `on-light` 与 `color.bg-*-alpha`。
- **新增【图标背景】总开关**（配色区最上方，默认开）；关闭后四种背景与透明度滑块一起停用，
  任务栏恢复系统原样，边框开关独立。
- **默认值调整**：图标边框默认关；选中背景透明度 50%、通知 100%（系统实测），
  默认态 0%、悬停 50% 不变。老配置的 0% 通过一次性迁移标记修正，之后用户改回 0% 会保留。
- **预览脚本**：实时日志、关闭即退出（`KILL_ON_JOB_CLOSE` 作业对象）、按载荷哈希
  决定是否重启 Explorer，避免纯 UI 改动打断桌面。

### 2.3 更早里程碑（摘要）

- **1.9.0**：标题栏新版本提示、关于页展示 Release 更新内容、更新按钮收敛。
- **1.8.x**：自定义更新通道（MathJaxCDN）、单实例激活、外观页重做。
- **1.7.0**：两产品统一版本号与发布流程；C 组清理（实时预览 / 诊断页 / 配置导入导出）。
- **1.6.0**：C 组精简，主题色与明暗自适应接入两个产品；窗口壳统一。
- **1.0–1.5**：随影单产品阶段；完成 glom 注入、任务栏图标提取、四态背景与通知动画、
  XAML 诊断接口接入、全局注入等。
- **0.4.0 → 1.0**：从旧版单文件程序迁移到两产品 workspace，旧程序只认 0.2.1 通道。

## 3. 关键决策（不要再推翻）

1. **改色用合法 XAML 接口，不碰私有结构 / 机器码**：`IXamlDiagnostics` +
   `IVisualTreeService`，所有属性读写回 UI 线程（`PostToUi`）。
2. **任务栏图标四态：自建层，不改系统画刷**。系统 Storyboard 会持续覆盖普通写入；
   自建层几何复制系统块，系统块在背景开关打开时 `Visibility=Collapsed`。
3. **事件驱动优先，轮询兜底**：悬停/选中/尺寸变化在事件回调里立即重绘，保证跟手。
4. **系统共享画刷零写入**：托盘、`^`、任务按钮可能共享画刷；写一次就会串色。
5. **通知分类按“当前颜色”而不是对象地址**：画刷会被多态复用；暖红/橙才算通知，
   加 300 ms 余温防闪烁过零误判。
6. **应用按钮只看 `TaskbarFrameRepeater` 子树**，不要求状态条；托盘/`^` 不在其中。
7. **透明度默认对齐系统实测值**：选中 50%、通知 100%；旧配置用一次性标记迁移，
   不使用“0 就覆盖”的永久规则。
8. **预览启动器放在作业对象里**：关闭 cmd 必须连带退出软件；日志跟随“最新”文件，
   不能按固定顺序取第一个存在的旧文件。
9. **SemVer 2.0.0**：不兼容 → MAJOR；向下兼容新功能 → MINOR；修 bug → PATCH。
   1.10.0 为 MINOR，1.10.1 为 PATCH（只改校验方式）；修 bug 不得因“用户可见”升 MINOR。
10. **载荷常驻 explorer**：新载荷必须在重启 explorer 后加载；旧载荷在时新注入可能被跳过。
11. **截图必须先征得同意**（隐私红线）；安装软件也必须先询问。
12. **更新校验只认 GitHub Release 资产的 `digest`（sha256）**：不生成、不上传
    `.sha256` sidecar；旧版更新器需手动安装一次 1.10.1。

## 4. 未完成的待办 / 已知限制

- **v1.10.1 发布已完成**：两产品打包（体积随影 3730432 B / 栏匠 3742720 B）、
  打 tag `v1.10.1`、创建 GitHub Release 并上传 4 个资产；GitHub 资产的 digest
  与本地安装包哈希已核对一致。
- **旧载荷热替换**：未实现；换载荷必须重启 explorer（预览脚本已自动化这一步）。
- **隐藏标签 + 图标背景**：栏匠“隐藏标签”与任务按钮背景仍冲突，未改。
- **托盘溢出面板**：`^` 弹出面板不接管，保持系统原样（有意为之）。
- **Windows 10**：未验证；栏匠“隐藏标签”要求 Win11 Build ≥ 22631。
- **图标边框**：只改颜色，复用系统 1px 槽位，不改厚度；如需更粗边框要另开方案。
- **通知“静态红底”细节**：默认透明度取实测 100%，若系统主题/强调色不同可能需再采样。
- **垃圾文件清理**：待用户确认清单后执行（`debug.log`、旧 dist 资产等）。

## 5. 踩坑记录

- `Taskbar.TaskListButton` 没有 `IsPointerOver` / `IsActive` 等四态属性；
  `GetPropertyValuesChain` 也读不到悬停画刷。
- `BackgroundElement` 与 `Icon`、`RunningIndicator` 是兄弟节点；容器是
  `TaskListLabeledButtonPanel` 的模板根 Panel，不是 `IconPanel`。
- 系统画刷对象会被多态复用：同一指针先灰后红/蓝，按对象地址缓存分类必然误判。
- 隐藏系统层用 `Visibility=Collapsed`，不要和系统动画抢 `Opacity`。
- 运行时日志在 **exe 同级 `data`**（便携/预览）或 `%LOCALAPPDATA%`（安装版）；
  跟随日志必须取最新的一份，否则窗口看起来“卡死”。
- 关闭 cmd 想连带退出软件，需要作业对象（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`），
  `start` 出来的进程不会跟着 cmd 走。
- PowerShell 5.1 读 UTF-8 日志要加 `-Encoding UTF8`；非 ASCII 的 `.ps1` 无 BOM 会乱码。
- 批处理里 `for /f` 包 PowerShell 管道容易被 `^|` 转义坑到；能用简单回退就不用管道。
- 旧载荷常驻 explorer 时，新载荷可能不加载；预览脚本的哈希标记就是为减少无谓重启。

## 6. 常用命令

```powershell
# 载荷（C++，静态 CRT）
& "C:\Program Files\Git\bin\bash.exe" payload/build.sh

# 全量测试
cargo test --release --workspace

# 栏匠 release
cargo build --release --bin barwright-app

# 打包（五项门禁 + dist）
pwsh -NoProfile -File build.ps1 -Product shadebar
pwsh -NoProfile -File build.ps1 -Product barwright

# 预览（推荐，自动处理旧实例 / Explorer / 日志）
.\1. 栏匠BarWright一键启动预览.bat
.\2. 随影ShadeBar一键启动预览.bat
```

## 7. 文档索引

| 文档 | 用途 |
|---|---|
| `README.md` | 面向用户：功能、下载、安装、开发构建 |
| `CHANGELOG.md` | 版本变更历史（当前 1.10.0） |
| `docs/00-repo-layout.md` | 目录结构、构建命令、版本号来源 |
| `docs/01-requirements.md` | 需求基线（含已实现/未实现） |
| `docs/02-architecture.md` | 架构与模块职责 |
| `docs/03-recolor-mechanism.md` | 改色机制与真机实测数据 |
| `docs/release-notes-v1.10.0.md` | 本次 GitHub Release 文案 |
| `progress.md` | 本文件：接手用进度与决策 |
