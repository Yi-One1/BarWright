# 栏匠 / 随影 研发进度

> 最后更新：2026-12-08（v1.13.0 已发布）。
> 本文件只保留“新开对话需要立刻知道”的内容；历史细节看 `CHANGELOG.md` 与 `git log`，
> 需求基线看 `docs/01-requirements.md`，架构看 `docs/02-architecture.md`，改色机制看
> `docs/03-recolor-mechanism.md`，给不写代码的人看的改色说明书是 `docs/04-recolor-guide.md`。

## 1. 当前状态

- 仓库：`Yi-One1/BarWright`（**公开**，MIT 协议不可变）；栏匠与随影自 1.7.0 起共用版本号、
  同一 tag、同一个 Release。
- 版本：**1.13.0**（上一版 v1.12.0，2026-12-08；本版为 MINOR）。两产品一起出包，
  共 4 个发布资产（2 个便携 exe + 2 个安装器；**不带 `.sha256`**）：
  栏匠 3759616 B / 安装器 1516924 B，随影 3746816 B / 安装器 1512098 B。
- 发布：tag `v1.13.0`（commit `22539fd`）→
  [Release v1.13.0](https://github.com/Yi-One1/BarWright/releases/tag/v1.13.0)；
  4 个英文名资产已上传，`digest` 与本地 `sha256` 逐一核对相同。
- 测试基线：`cargo test --release --workspace` = **427 passed / 0 failed / 1 ignored**。
- 门禁：`build.ps1 -Product shadebar|barwright` 各五项全绿；`payload/build.sh` 编译通过。
  自检脚本 7 个全 PASS：`check_plate_box` / `check_hover_response` / `check_inject_retry` /
  `check_hover_priority` / `check_log_isolation` / `check_reconnect_logic` / `check_shutdown_logic`。
- 环境：Windows 11 26H2 Build 26300.9974，PowerShell 7，NSIS（`makensis`），Node（前端构建）。
- 发布方式：`build.ps1 -Product <shadebar|barwright>` 五项门禁 → `dist/`（中文名正式件）
  → 复制成英文名 → `gh release create`。自动更新器按 `<英文名>_v<版本>_setup.exe`
  **精确匹配**，资产名一改就断更。
- 预览：`1. 栏匠BarWright一键启动预览.bat` / `2. 随影ShadeBar一键启动预览.bat`，
  自动停旧实例、按载荷哈希决定是否重启 Explorer、只跟随本次实例的日志、关闭窗口即退出软件。

## 2. 已完成的事项

### 2.0 v1.13.0（本版，三组需求 + 1 个回归修复均已验收）

- **分段控件替代下拉**：「关闭窗口时」「托盘左键动作」「判定粒度」「图标区起点」四处改为
  分段按钮，外观照抄曲栏 Barline（**7% 文字色凹槽 + 白底选中块 + 1px 描边 + 轻阴影**，
  深色档选中块 `#333`）。语义仍是单选组：整组只进一次 Tab、方向键切换并同步配置。
  后端 `Control` 新增 `Segmented` 变体，命令仍是 `SetChoice`（只决定画法，不新增命令）。
- **图标区宽度默认 50% → 33%**（两产品同时生效）：随影 `S-21` + 新增迁移标记 `S-86`
  （设置项总数 74 → 75），栏匠 `NUMBER_DEFAULTS[5]` + `ITEM_WIDTH_33`。
  迁移**只迁恰好等于旧默认 50** 的配置，用户手动拖成 30 / 60 的原样保留。
- **「启动时最小化」只在开机自启动时生效**：注册表 Run 项命令改为 `"<exe>" --autostart`，
  只有这条路径看该开关；手动双击 / 快捷方式 / `--main` / `--settings` 一律打开窗口。
  老注册表命令在下一次启动时被 `reconcile` 自动改写。
- **回归修复**：分段控件上线后，「判定粒度＝分区独立」时下方三个分区被永久灰掉。
  根因是前端只在 `choice` / `tiles` 两种控件里收集“当前选项值”，漏了 `segmented`，
  `color.mode` 永远读成空。改为按控件类型**穷举取值（`never` 兜底）**，新增控件种类漏写即编译失败。

### 2.1 v1.12.0 基线（摘要）

- 悬停优先于选中（四态优先级 通知 > 悬停 > 选中 > 默认）、悬停基础透明度回 50%
  （悬停已选中图标时载荷 +20）。
- 图标边框透明度两个滑轨（默认各 50%）；边框 + 背景 40×40 / 只背景 38×38；
  自建层盒模型整套抄系统块（11 项）。
- 一键预览不再显示测试写脏的日志；`payload.log` 改写在载荷 DLL 旁（与宿主 `data` 一致）。

### 2.2 更早里程碑（摘要）

- **1.11.0**：外观「主题」改磁贴；日志超 2 MiB 下次启动归档；`running.session` 崩溃留证；
  通知闪烁“闪两下就停”（单程 750 ms，低点 0.3，共 3 s）。
- **1.10.x**：四态图标背景改自建层 + 事件驱动，系统共享画刷零写入；更新校验改读
  Release 资产 `digest`（sha256），不再上传 `.sha256`。
- **1.9.0**：标题栏新版本提示、关于页展示 Release 更新内容。
- **1.8.x**：自定义更新通道、单实例激活、外观页重做。
- **1.7.0**：两产品统一版本号与发布流程；C 组清理。
- **1.6.0**：主题色与明暗自适应接入两个产品；窗口壳统一。
- **1.0–1.5**：随影单产品阶段；glom 注入、任务栏图标提取、四态背景与通知动画、
  XAML 诊断接口接入。
- **0.4.0 → 1.0**：从旧版单文件程序迁移到两产品 workspace。

## 3. 关键决策（不要再推翻）

1. **改色用合法 XAML 接口**：`IXamlDiagnostics` + `IVisualTreeService`，所有属性读写回
   UI 线程（`PostToUi`），不碰私有结构 / 机器码。
2. **任务栏图标四态用自建层，不改系统画刷**。系统 Storyboard 会持续覆盖普通写入；
   自建层几何复制系统块，系统块在背景开关打开时 `Visibility=Collapsed`。
3. **事件驱动优先，轮询兜底**：悬停 / 选中 / 尺寸变化在事件回调里立即重绘，保证跟手。
4. **系统共享画刷零写入**：托盘、`^`、任务按钮可能共享画刷，写一次就串色。
5. **通知分类按“当前颜色”而不是对象地址**：暖红 / 橙才算通知，加 300 ms 余温防误判。
6. **应用按钮只看 `TaskbarFrameRepeater` 子树**，托盘 / `^` 不在其中。
7. **透明度默认值**：悬停 50%（已选中图标上运行时 +20 = 70%）、选中 50%、
   通知 70%、默认态 0%。改默认值必须配一次性迁移标记，且**按标记项下标判断**，
   不能用 `len < SETTING_COUNT`（每加一项项数就变，会反复覆盖用户设置）。
8. **预览启动器放在作业对象里**：关闭 cmd 必须连带退出软件。日志只跟随**本产品、
   本次启动后被写过**的那一份——不能跨产品、也不能只按历史修改时间挑“最新”。
9. **SemVer 2.0.0**：不兼容 → MAJOR；向下兼容新功能 → MINOR；修 bug → PATCH；
   两产品一起按最高影响级别升版。
10. **载荷常驻 explorer**：新载荷必须在重启 explorer 后加载；旧载荷在时新注入可能被跳过。
11. **更新校验只认 GitHub Release 资产的 `digest`（sha256）**；发布不带 `.sha256`。
12. **发布资产名一律英文**：GitHub **不会**自动滤掉中文（旧文档这句是错的）；
    更新器按英文名精确匹配，改名即断更。
13. **日志只在启动时轮转**：运行中换文件会让一键预览的实时跟随失去目标。
14. **崩溃恢复只做“留证据 + 清理”，不加看门狗进程**：任务栏 / 标签还原由载荷心跳负责。
15. **下拉 / 磁贴 / 分段共用 `SetChoice`**：`Control` 变体只决定画法，不为外观新增命令。
16. **自建背景层盒模型整套抄系统块**，不许“抄一半 + 强制 Stretch”；非 Stretch 时用实测
    尺寸兜底，且必须在折叠系统块之前读。
17. **通知闪烁时长按观感对齐，不再量化系统**：那条动画走合成层、不写 XAML 属性。
    闪两下、单程 750 ms、低点 0.3 是约定值；要改先跟用户确认观感。
18. **颜色一次写死，渐变只动 `Opacity`（XAML 原生动效）**：逐帧 `put_Color` 必然掉帧；
    通知脉动与过渡共用 `Opacity`，靠 `Storyboard.Stop()` 交接。“单指针不变量”保留。
19. **四态优先级：通知 > 悬停 > 选中 > 默认**。边框跟背景同一条优先级。
    事件路径与全量扫描必须共用 `ComputePlateTargets`，不许各写一份。
20. **红线**：截图先问、装软件先问、PowerShell 只用 7；规则在全局 `AGENTS.md`，
    本文件不复制全文。
21. **图标边框透明度与背景同口径**：两个滑轨默认各 50%；悬停已选中图标时边框 alpha
    与背景一起 +20，封顶 100%；颜色与透明度打包成 ARGB 下发。
22. **自建层布局盒随边框开关切换**：只背景时外层缩进系统边框厚度（38×38）；
    边框 + 背景时回到系统布局盒（外 40×40、背景 38×38）。由 `ApplyPlateGeometry`
    统一切换，不能固定缩进或固定不缩。
23. **测试进程不写真实日志**：单测没有初始化产品身份，数据目录会落到默认身份；
    所有产品日志出口在 `cfg!(test)` 下直接返回，预览脚本按产品目录 + 本次启动时间选日志。
24. **分段控件的外观口径**：容器是**灰槽**（7% 文字色），选中项是**白底小块 + 1px 描边
    + 轻阴影 + 600 字重**，不做整块染色（整块染色会让一排按钮都像被按下）。与曲栏 Barline
    同一套值；深色档槽用 7% 白、选中块 `#333`。
25. **前端取“选项当前值”必须按控件种类穷举**：`choiceWhen` 依赖它，漏一种就等于把依赖
    它的整组设置永久灰掉。用 `switch` + `never` 兜底，让新增种类在编译期报错。
26. **「启动时最小化」只对开机自启生效**：靠注册表命令里的 `--autostart` 标志区分，
    Windows 不给“是不是系统拉起”的可靠信号。手动启动永远开主界面。
27. **图标区宽度默认 33%，迁移只认“恰好等于旧默认 50”**：真机上存在用户手调的 30%，
    无条件迁移会覆盖用户选择。迁移仍按标记项下标判断、只跑一次。

## 4. 未完成的待办 / 已知限制

### 4.1 已知限制 / 长期待办

- **旧载荷热替换**：未实现；换载荷必须重启 explorer（预览脚本已自动化）。
- **隐藏标签 + 图标背景**：栏匠“隐藏标签”与任务按钮背景仍冲突，未改。
- **同一 explorer 只允许一个 XAML 实时消费者**：栏匠「隐藏标签」与随影 / CTM 工具同时开启
  会互抢，后连接者生效、先连接者静默失效；不做共存仲裁。
- **托盘溢出面板**：`^` 弹出面板不接管，保持系统原样（有意为之）。
- **Windows 10**：未验证；栏匠“隐藏标签”要求 Win11 Build ≥ 22631。
- **图标边框**：只改颜色，复用系统 1px 槽位，不改厚度。
- **通知“静态红底”细节**：底色默认 70%；换主题 / 强调色可能需要重采样。
- **前端没有单测框架**：渲染层回归只能靠穷举 `switch` 在编译期拦（决策 25），
  `tsc --noEmit` + `vite build` + 真机验收是当前唯一手段。要真回归测试需引 vitest（需先问）。
- 已闭合、不要再开工：日志轮转、panic 留证、异常退出自检（v1.11.0）、
  文档/取证脚本漂移（v1.13.0，见 §4.2）。

### 4.2 2026-12-08 收尾记录

- **文档同期**：`README` 版本段 / 命令表 / 体积、`docs/00` 的 exe 版本与 workspace 版本、
  `docs/01` S-03（启动时最小化生效范围）与 S-21（宽度默认 33% + 迁移口径）、变更记录 CR-07 / CR-08、
  `CHANGELOG` 定版 1.13.0、新增 `docs/release-notes-v1.13.0.md`。历史文档（`02`/`03`/`qa-report`/
  `spike-report`/旧 release notes）按既定口径**不改写**。
- **Q-1 归档闭合**：manifest 注释里的 `runas` 早已不存在（两份都是 `asInvoker`，全仓 grep 0 命中）。
- **取证脚本日志路径**：5 个脚本改为候选挑最新（`--log` → 环境变量 → `dist\data` → 仓库 `data`
  → `%LOCALAPPDATA%\ShadeBar` / `BarWright`）；`check_reconnect_logic` R7 断言换成当前真实缓存。
- **垃圾清理**：仓库根 `debug.log`、`dist/verify`、`dist/data`、`.screenshots`、
  `payload/build` 的中间物（累计约 51 MB）。`dist` 历史版本本地保留、不入库。
- **仍未处理**：`dist` 里 4 个 `*_v1.11.0*.new.exe`（约 10 MB）未删；本会话 PowerShell 沙箱禁
  `Add-Type` / COM，无法送回收站，需人工在资源管理器删。

## 5. 踩坑记录

- `Taskbar.TaskListButton` 没有 `IsPointerOver` / `IsActive` 等四态属性；
  `GetPropertyValuesChain` 也读不到悬停画刷。
- `BackgroundElement` 与 `Icon`、`RunningIndicator` 是兄弟节点；容器是
  `TaskListLabeledButtonPanel` 的模板根 Panel，不是 `IconPanel`。
- 系统画刷对象会被多态复用：同一指针先灰后红 / 蓝，按对象地址缓存分类必然误判。
- 隐藏系统层用 `Visibility=Collapsed`，不要和系统动画抢 `Opacity`。
- 运行时日志在 **exe 同级 `data`**（便携 / 预览）或 `%LOCALAPPDATA%`（安装版）；
  跟随日志必须选本产品本次实例的那一份，否则窗口看起来“卡死”或串台。
- 关闭 cmd 想连带退出软件，需要作业对象（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`）。
- PowerShell 5.1 读 UTF-8 日志要加 `-Encoding UTF8`；非 ASCII 的 `.ps1` 无 BOM 会乱码
  （`build.ps1` 因此保持纯 ASCII，中文名由码点拼出来）。
- 批处理里 `for /f` 包 PowerShell 管道容易被 `^|` 转义坑到；能用简单回退就不用管道。
- 旧载荷常驻 explorer 时，新载荷可能不加载；预览脚本的哈希标记就是为减少无谓重启。
- **`gh release upload` 传什么名就是什么名**：发布前先把 `dist/` 的中文名复制成英文名再上传
  （“GitHub 会自动滤掉中文”是旧文档里的错误说法）。
- release 构建是 `panic=abort`：崩溃前只有 panic 钩子能写日志；强杀 / 断电只能靠运行标记识别。
- 载荷的 `payload.log` 在 C++ 侧按 256 KB 原地截断；宿主日志由 `rotate_on_start` 归档。
- **布局矩形相同 ≠ 肉眼相同**：系统 `Border` 的 `BorderThickness=1` 会让 `Background`
  只涂在边框内侧，可见面积比布局盒小 2px。这类问题先读 `[Geom]` / 量像素，别靠目测。
- **边框开 / 关会改变外层尺寸**：不能固定折算 1px；正确做法是 `ApplyPlateGeometry`
  随开关切换。`[Geom]` 的 `ours` 行带 `border=`，可直接看出当前按哪种状态算的。
- **系统原生悬停有两个值**：未选中图标 50%、已选中图标 70%。配置只存基础值 50 + 运行时 +20。
- **优先级里悬停必须排在选中前面**：否则光标压在当前窗口图标上时悬停底色完全不生效。
- **事件路径与全量扫描必须共用同一套优先级**：否则指针进入已选中图标时要等 ≥250 ms
  才变悬停色，肉眼就是“慢半拍”。
- **通知图标被悬停时先显示悬停色，是系统画刷切换导致的，不是优先级写反**。
  用户明确表示这是想要的效果，保留，不要改。
- **测试会写真实日志**：单测没有初始化产品身份，数据目录落到默认身份；日志出口必须
  在 `cfg!(test)` 下静默，否则 fixture 文案会出现在一键预览窗口里。
- **白底套白底 = 看不见**：分段控件最初把容器底色设成 `--card`（与卡片同色），只剩一圈
  灰边，观感像“一排白按钮贴了条线”。正解是灰槽 + 白块选中（见决策 24）。
- **新增控件种类会漏**：`Control` 加变体后，前端“收集当前选项值”的地方漏了一种，
  依赖它的三项联动全灰。凡“按控件种类分支”的位置都要穷举（决策 25）。
- **迁移会覆盖用户手调值**：默认 50 → 33 时若无条件迁移，真机上手调的 30% 会被改掉。
  迁移判据要收窄到“恰好等于旧默认”（决策 27）。
- **本机沙箱限制**：PowerShell 禁 `Add-Type` 与 COM 实例化 → 没法把文件送回收站；
  `reg.exe` 在黑名单里，要读注册表用 PowerShell `Get-ItemProperty`。

## 6. 常用命令

```powershell
# 载荷（C++，静态 CRT）
& "C:\Program Files\Git\bin\bash.exe" payload/build.sh

# 全量测试
cargo test --release --workspace

# 前端（改完必须重建，dist 进仓库）
cd crates\wb-ui\ui; npm run build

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
| `CHANGELOG.md` | 版本变更历史（当前 1.13.0） |
| `docs/00-repo-layout.md` | 目录结构、构建命令、版本号来源 |
| `docs/01-requirements.md` | 需求基线（含已实现/未实现、历次裁定） |
| `docs/02-architecture.md` | 架构与模块职责（历史文档，不改写） |
| `docs/03-recolor-mechanism.md` | 改色机制与真机实测数据（技术向取证） |
| `docs/04-recolor-guide.md` | **改色说明书（大白话）**：每个区域改什么、怎么判深浅、出问题怎么查 |
| `docs/release-notes-v1.13.0.md` | 本次 GitHub Release 文案 |
| `progress.md` | 本文件：接手用进度与决策 |

自检脚本（`tools/`，纯源码文本检查，不跑程序）：

| 脚本 | 锁住的不变式 |
|---|---|
| `check_plate_box.py` | 自建层整套抄系统盒模型、禁止硬编码 Stretch、只背景 38×38 / 边框+背景外 40×40 内 38×38、`ApplyPlateGeometry` 随开关切换 |
| `check_hover_response.py` | 悬停用 XAML 独立动画、禁止逐帧补间回归 |
| `check_inject_retry.py` | `ERROR_NOT_FOUND` 立即返回、三档退避都在 |
| `check_hover_priority.py` | 优先级 通知>悬停>选中>默认（唯一实现 `ComputePlateTargets`）、`BoostAlpha` 封顶、alpha=0 不加深、边框悬停优先且悬停已选中也 +20、事件路径与全量扫描共用 |
| `check_log_isolation.py` | 测试不写真实日志、预览只查本产品目录并优先跟随本次启动后的日志 |
| `check_reconnect_logic.py` | 重连 12 条不变式（含 R7 四态缓存全清） |
| `check_shutdown_logic.py` | 退出时逐层还原、先还原再停注入 |

取证脚本（需真机日志，没日志时只会老实报“日志不存在”）：`check_payload_sync` /
`check_indicator_restore` / `check_indicator_coldboot` / `check_chevron_diag` / `check_hittest_probe`，
默认日志路径按候选挑最新，不再固定读 `%LOCALAPPDATA%\ShadeBar`。

## 8. 进行中的界面优化（2026-12-12，未定版）

> 背景：v1.13.0 评审（`docs/05-design-review.md`）发现界面数值成体系偏离 Windows 官方
> 类型梯度。用户拍板“全套改”，并按官方修正了 `win11-desktop-ui-standards`（新增 §0.1
> 官方基准硬值表与偏离登记制度）。
> **版本号、`CHANGELOG.md` 未动**，等收尾阶段再由用户决定升版口径。

分五组推进，每组独立跑测试并提交：

| 组 | 内容 | 状态 |
|---|---|---|
| 1 | 字体基线：字体族 `Segoe UI Variable`、字号 12/14/18/20、字重只 400/600、行高按官方配对 | ✅ 完成 |
| 2 | 排版复核：字号变大后逐处核对挤压、换行、截断、垂直居中 | 待办 |
| 3 | 几何归位：卡片 12→8、控件 8→4、主题色块 44×26、间距收 4 的倍数 | 待办 |
| 4 | 颜色：6 处硬编码暖棕阴影收进变量，随主题切换 | 待办 |
| 5 | 文档：新建 `PROJECT-DESIGN.md`（登记例外）、更新 README 与本文件 | 待办 |

### 8.1 组 1 已落地（字体基线）

- **字体族原来是错的**：`"Segoe UI Variable Text"` 不是存在的族名——注册表
  `HKLM\...\Fonts` 里只有一条 `Segoe UI Variable`（单一变量字体，含 wght 与 opsz 两个轴）。
  写错族名等于整站回退到 `Segoe UI`，此前“用上了 Variable 字体”的说法都不成立。
  现改为 `"Segoe UI Variable"` + `font-optical-sizing: auto`，保留旧名与 `Segoe UI` 作回退。
- 字号归位：13.5→14、13→14、12.5→12、11.5→12、11→12；对话框标题 16→18（16 不在官方梯度上）。
- 字重：组标题 650→600、行标签 500→400、`·` 前缀 700→600；全站只剩 400/600。
- 行高：每个设了 `font-size` 的规则都补了官方配对行高（12/16、14/20、18/24、20/28），
  只有 `about-notes-body` 保留比值 1.7（长文阅读面板，已列入测试白名单）。
- **新增前端测试**：`crates/wb-ui/ui/tests/type-scale.test.ts`（vitest，6 项）锁住字号白名单、
  字号下限 12、字重 400/600、行高配对、字体族唯一、六个骨架位置的字号。用 `npm test` 跑。
- 顺带修掉两处：`toast-close` 的 `line-height: 1`（14px 文字配 1px 行高会把 × 挤变形）、
  `.row` 注释里过期的 13.5px 字样。
