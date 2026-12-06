# 栏匠 / 随影 研发进度

> 最后更新：2026-12-07（v1.11.0）。
> 本文件只保留“新开对话需要立刻知道”的内容；历史细节看 `CHANGELOG.md` 与 `git log`，
> 需求基线看 `docs/01-requirements.md`，架构看 `docs/02-architecture.md`，改色机制看
> `docs/03-recolor-mechanism.md`。

## 1. 当前状态

- 仓库：`Yi-One1/BarWright`，MIT 协议不可变；栏匠与随影自 1.7.0 起共用版本号、同一 tag、
  同一个 Release。
- 版本：**1.11.0**（上一版 v1.10.1，2026-12-06；本版为 MINOR）。两产品一起出包，
  共 4 个发布资产（2 个便携 exe + 2 个安装器；不带 `.sha256`）。
- 发布：tag `v1.11.0`（commit `8d8570d`）→
  [Release v1.11.0](https://github.com/Yi-One1/BarWright/releases/tag/v1.11.0)，
  4 个资产已上传（随影 3736576 B / 栏匠 3748864 B 便携，两安装器；无 `.sha256`），
  GitHub 资产的 `digest` 与本地安装包哈希已逐一核对一致。
  **发布资产名必须是英文**（`BarWright_v1.11.0.exe` / `BarWright_v1.11.0_setup.exe` …）：
  自动更新器按 `<英文名>_v<版本>_setup.exe` **精确匹配**资产名，中文名会直接导致更新失败。
- 测试基线：`cargo test --release --workspace` = **408 单元/集成 + 4 文档 = 412 passed /
  0 failed / 1 ignored**；`payload/build.sh` 编译通过；两产品 release 构建 + 五项门禁通过。
- 环境：Windows 11 26H2 Build 26300.9974，PowerShell 7，NSIS（`makensis`），Node（前端构建）。
- 发布方式：`build.ps1 -Product <shadebar|barwright>` 五项门禁 → `dist/` → `gh release create`。
- 预览：`1. 栏匠BarWright一键启动预览.bat` / `2. 随影ShadeBar一键启动预览.bat`，
  自动停旧实例、按载荷哈希决定是否重启 Explorer、实时跟随最新运行时日志、关闭窗口即退出软件。

## 2. 已完成的事项

### 2.0 开发中（未发布，v1.11.0 之后）

- **通知默认透明度 100% → 70%**（2026-12-07 验收第 1 条）：系统那个 `0xFFE9AFAA` 是**闪烁
  峰值**，常驻 100% 太抢眼，默认降到 70%（与悬停同档）。改动：`ATTENTION_ALPHA_DEFAULT = 70`、
  `PolicyCfg::default().attention_alpha = 0xB2`、随影 `S-79` 默认 70。
  **顺带修了两处随影的不一致**：`S-78`（选中）默认一直是 0%、`S-79`（通知）也是 0%，与栏匠
  和系统原生都不对，一并改成 50% / 70%（`S-77` 默认态仍 0%，那是系统原生）。
  **老配置要迁移**：栏匠加标记 `ITEM_ATTENTION_ALPHA_70`、随影加标记 `S-82`，都只迁一次。
  另外修掉一个随影的迁移 bug：判据原来写 `len < SETTING_COUNT`，每加一个标记项数就变，
  老配置会被反复迁移（用户调回 50% 也覆盖）；现在按标记项的下标判断。
- **通知闪烁改成"闪两下就停"**（2026-12-07 验收第 1 条）：原来 `RepeatBehavior.Forever`
  一直闪，系统原生是闪 2 下后保持高亮。改为 `Count = 2` + `AutoReverse`（一次迭代 = 一去
  一回），起点取满、终点取低，两下之后正好停回满不透明（`FillBehavior` 默认 HoldEnd）。
  单程 **750 ms**（一去一回 1.5 s），两下共 **3 s**；低点仍是 0.3。
  **这 3 秒是按观感对齐的，不是量出来的**——系统的闪烁时长读不到，三轮取证都失败：
  ① 折叠系统块 → 动画不跑；② 放出来被 `UpdatePlate` 每 250 ms 折回去 → 仍不跑；
  ③ 全局冻结 + `FlashWindowEx` 自主触发 + 六通道采样（画刷 A / 画刷 Opacity / 背景元素
  Opacity+Visibility / 按钮 Opacity+Visibility）→ **六列全部恒定**。结论：系统那条动画
  不写 XAML 属性，走合成层内部实现，诊断接口读不到。取证代码留在 `SHADEBAR_ATTN_TRACE`
  （默认 0，预处理剔除），**不要再花时间量系统时长**。
- **悬停默认透明度 50% → 70%**（验收第 5 条）：取证日志里系统悬停画刷是 `0xB3FFFFFF`
  （70%），`0x80FFFFFF`（50%）是**选中**态的值，v1.11 之前把两个态抄混了。改动三处：
  `HOVER_ALPHA_DEFAULT = 70`、`HOVER_ALPHA = 0xB2`（70% 截断，差 1/255）、随影 `S-66`
  默认 70。**老配置要迁移**——配置里存的是旧值 50%，只改常量界面上不会变：
  - 栏匠：新增尾部标记 `ITEM_HOVER_ALPHA_70`，旧配置缺此项时把悬停透明度设成 70；
  - 随影：新增尾部标记 `S-81`（界面上不出现），`from_parsed` 发现数组短于当前项数时迁移。
  两处都只迁移一次：写过标记后，用户主动调回 50% 会被尊重。
- **一键预览的旧黑窗口不再残留**（验收第 4 条）：启动器原来用 `Get-Content -Wait` 跟日志，
  它不会因为进程退出而结束；末尾还有 `pause`。于是每次再点一次 bat，旧窗口都留在那里
  （旧实例被新一次的第 1 步杀掉，但两个窗口都不关）。现在：
  `tools/preview-launch.ps1` 改成自己轮询（读新增字节 + 每 200 ms 查一次进程），进程没了就
  收工；bat 末尾改成 2 秒后自动关（Ctrl+C 可保留）。日志轮转导致文件变短时会自动从头读。
- **新增 `docs/04-recolor-guide.md`**（验收第 6 条）：给不写代码的人看的改色说明书——
  6 个被改的位置、深浅判定四步、每个元素的默认值与透明度、为什么图标背景必须自建层、
  动画节奏、`现象 → 看哪条日志 → 对应代码` 的排查表、已知边界、代码地图。


- **悬停过渡改用 XAML 原生动效**：前两版都是软件补间（110/140 ms、70/55 ms），分别被验收
  为"太慢""还是卡顿"。根因在链路：逐帧 `put_Color` + "主循环 → `PostToUi` → UI 线程"两跳
  投递，任务栏一忙就掉帧。现改为**颜色一次设到位，过渡只动 `Opacity`**——`DoubleAnimation`
  属于独立动画，由动画线程插值，UI 线程只在状态变化时 `Begin()` 一次。进入 70 ms / 离开
  50 ms，`CubicEase` 缓出，`From` 传 null（从当前值接着走，快速扫过反向不跳）；
  新图标进入时把别的残影压到 25 ms 收尾，配合"单指针不变量"保证同一时刻只亮一个。
  两个坑已写进注释：目标态不可见时不许改画刷颜色（否则等于瞬灭）；进通知态前必须
  `Storyboard.Stop()`（动画值优先于本地值，不停会被压回去）。
  `tools/check_hover_response.py` 守住这些不变式，并禁止逐帧补间回归。
- **悬停/通知/选中的三处互相干扰已修**（2026-12-07 验收）：
  ① **切图标时选中背景闪一下**——抢占原来遍历全部图层、把 `targetOp > 0` 的一律压下，
    选中层也被按掉，要等下一次全量扫描才亮回来。现在只收"上一个悬停且正在淡出"的那一个
    （`YieldPrevHover`，O(1)），选中/通知的 `targetOp` 不是 0，天然不会被碰到。
  ② **快速扫过时通知更卡**——指针回调每次都置 `g_dirty`，主循环随即在 250 ms 内补一次
    全量扫描；实测一次全扫光"指示条"就 34 ms（每条 4~6 ms），通知的 40 ms 脉动帧被整段
    挤掉。事件路径已完成重绘，不再置 `g_dirty`。
  ③ **悬停轻微不跟手**——每次事件都调 `ClassifyIconBg`（读系统画刷多次 COM）和
    `PlateAttached`（取 children + IndexOf）。现在通知态走 `g_atCache`（全量扫描刷新），
    图层存活校验降到 2 秒一次。
- **第二轮追加（同日，commit 待提交）**：上一轮修完仍有两条没解决，继续深挖：
  ④ **脉动接管必须只做一次**——`SyncPulse` 每次指针事件都调 `StopPlateFade`（内部
    `put_Opacity(1.0)` + `Stop`），鼠标每划过通知图标一次就把闪烁拉回满不透明，扫过去
    看着"闪一下卡住"。这是"扫过时通知更卡"的真正直接原因，已加 `if (!g_pulsing.count())` 守卫。
  ⑤ **指示条跳过重复写**——全量扫描里 14 条指示条每条都重设同一个共享画刷，实测各 4~6 ms
    （一次全扫 34 ms）。`SetProperty` 幂等，现已先比对 Fill 句柄，相同就跳过；
    共享画刷换色时元素自动跟着变，不需要重写。
  ⑥ **过渡路径去固定开销**——`0.0`/`1.0` 两个 `IReference<double>` 预建并缓存（原来每次
    `RoGetActivationFactory` + 建对象）；`From` 只在创建时设一次；`Duration` 只在变化时写。
  ⑦ 时长与曲线微调：进入 80→70 ms、离开 60→50 ms，缓动 `QuadraticEase`→`CubicEase`。
- **第三轮追加（同日）**：验收仍报"扫过时通知变卡、悬停轻微不跟手"，继续收缩 UI 线程负载：
  ⑧ **通知闪烁改成 XAML 往复动画**（`AutoReverse`，单程 500 ms、低端 0.3；次数后来在
    2.0 段里从 Forever 改成 `Count = 2`，见本节开头）。原做法每 40 ms 采样系统 alpha 再写 `Opacity`：只有 25 fps，且每帧读系统画刷
    要 5~6 次 COM、全在 UI 线程上，鼠标扫过时这些帧被挤掉 —— 这才是"扫过时通知明显更卡"的
    根因。现在 `UiPulseProc` / `ReadSystemBgAlpha` / `g_pulseActive` / `UiPulse` 全部删除，
    主循环统一 `Sleep(120)`，不再为脉动每 40 ms 醒一次。
  ⑨ 悬停与通知共用同一条 Storyboard：靠 `Stop()` + 改 `AutoReverse`/`RepeatBehavior` 在
    "一次性过渡"与"往复闪烁"之间切换，不额外占资源。
- **关于"能否直接改系统原生背景色"的结论（2026-12-07 取证）**：不行。`payload.log` 里同一
  背景元素悬停时 `argb=B3FFFFFF`、离开时 `80FFFFFF` —— 系统每次状态变化都把**整个 Color**
  （白 + 不同 alpha）重写一遍，动画值优先于本地值，我们写进去的 RGB 会被立刻覆盖；而且那
  个画刷对象跨元素共享（托盘、`^` 都在用），改一次会连它们一起变色。自建层是唯一同时满足
  "可自定义颜色"和"不串色"的做法。

### 2.1 v1.11.0（本版）

- **外观「主题」改磁贴**：四档（跟随系统 / 浅色模式 / 深色模式 / 自定义）由下拉换成四个
  带预览缩略图的磁贴，选中描边高亮；预览图全由 CSS 画，不引图片。主题色仍是五个圆角
  矩形色块，只在自定义主题下可点；「自定义」磁贴的预览圆点跟随当前主题色。窗口层新增
  `Control::Tiles`，与下拉共用 `SetChoice` 命令。
- **日志轮转**：`wb-shell/logging.rs` 的 `rotate_on_start` 在启动时检查，单文件超 2 MiB
  归档为 `.1`，旧的顺延 `.2`/`.3`，只留 3 份；**运行中不换文件**（会打断一键预览的实时跟随）。
- **崩溃恢复（轻量自愈）**：`wb-shell/session.rs` 运行期间留 `running.session`，`Drop` 删除；
  启动时发现残留即记一条「上次未正常退出（pid/时间/版本）」并清掉 `config.json.tmp` /
  `config-export.json.tmp`。`logging::install_panic_hook` 把 panic 的线程名、文件行号与
  原因写进日志（release 是 `panic=abort`，钩子是崩溃前唯一机会）。
  任务栏颜色/隐藏标签的还原仍由载荷 5 秒心跳看门狗兜底，宿主侧不重复实现。

### 2.2 v1.10.x（摘要）

- **1.10.1**：更新校验改读 Release 资产 `digest`（sha256），不再生成/上传 `.sha256`；
  1.8.1–1.10.0 的安装版需手动装一次 1.10.1 才能恢复自动更新。
- **1.10.0**：四态图标背景改为**自建层 + 事件驱动**（不再与系统 Storyboard 抢
  `BackgroundElement`，系统共享画刷零写入，托盘 / `^` 不再串色）；新增【图标背景】总开关；
  四个背景统一改名 `color.bg-*`；选中 / 通知默认透明度对齐系统实测（50% / 100%）。

### 2.3 更早里程碑（摘要）

- **1.9.0**：标题栏新版本提示、关于页展示 Release 更新内容。
- **1.8.x**：自定义更新通道、单实例激活、外观页重做。
- **1.7.0**：两产品统一版本号与发布流程；C 组清理。
- **1.6.0**：主题色与明暗自适应接入两个产品；窗口壳统一。
- **1.0–1.5**：随影单产品阶段；完成 glom 注入、任务栏图标提取、四态背景与通知动画、
  XAML 诊断接口接入。
- **0.4.0 → 1.0**：从旧版单文件程序迁移到两产品 workspace。

## 3. 关键决策（不要再推翻）

1. **改色用合法 XAML 接口**：`IXamlDiagnostics` + `IVisualTreeService`，所有属性读写回
   UI 线程（`PostToUi`），不碰私有结构 / 机器码。
2. **任务栏图标四态：自建层，不改系统画刷**。系统 Storyboard 会持续覆盖普通写入；
   自建层几何复制系统块，系统块在背景开关打开时 `Visibility=Collapsed`。
3. **事件驱动优先，轮询兜底**：悬停 / 选中 / 尺寸变化在事件回调里立即重绘，保证跟手。
4. **系统共享画刷零写入**：托盘、`^`、任务按钮可能共享画刷，写一次就串色。
5. **通知分类按“当前颜色”而不是对象地址**：暖红 / 橙才算通知，加 300 ms 余温防误判。
6. **应用按钮只看 `TaskbarFrameRepeater` 子树**，托盘 / `^` 不在其中。
7. **透明度默认值**：悬停 70%、选中 50%、通知 70%、默认态 0%。悬停与选中是系统实测
   值（`0xB3FFFFFF` / `0x80FFFFFF`）；通知的系统值 `0xFFE9AFAA` 是闪烁峰值，常驻取 70%。
   改默认值必须配一次性迁移标记，且**按标记项下标判断有没有迁过**——不能用
   `len < SETTING_COUNT`，每加一个标记项数就变，老配置会被反复覆盖。
8. **预览启动器放在作业对象里**：关闭 cmd 必须连带退出软件；日志跟随“最新”文件。
9. **SemVer 2.0.0**：不兼容 → MAJOR；向下兼容新功能 → MINOR；修 bug → PATCH；
   两产品一起按最高影响级别升版，修 bug 不得因“用户可见”升 MINOR。
10. **载荷常驻 explorer**：新载荷必须在重启 explorer 后加载；旧载荷在时新注入可能被跳过。
11. **更新校验只认 GitHub Release 资产的 `digest`（sha256）**；发布不带 `.sha256`。
12. **发布资产名一律英文**：GitHub **不会**自动滤掉中文（旧文档这句是错的），历史资产是
    上传时改的英文名；更新器按英文名精确匹配，改名即断更。
13. **日志只在启动时轮转**：运行中换文件会让 `Get-Content -Wait`（一键预览）失去目标。
14. **崩溃恢复只做“留证据 + 清理”，不加看门狗进程**：多一个 exe 会牵动打包、安装器与
    体积；任务栏 / 标签的还原本来就由载荷心跳看门狗负责。
15. **磁贴与下拉共用 `SetChoice`**：不为“长什么样”新增命令，`Control` 的变体只决定画法。
16. **通知闪烁的时长按观感对齐，不再试图量化系统**。系统那条动画走合成层、不写 XAML
    属性，诊断接口读不到（三轮取证确认）。闪两下、单程 750 ms、低点 0.3，以及"闪完显式
    `Stop()` + 写 1.0"的收尾，都是约定值；要改先跟用户确认观感。
17. **悬停/选中配色一次写死，渐变只动 `Opacity`（XAML 原生动效）**。逐帧 `put_Color`
    必然掉帧（110/140 与 70/55 两版都被验收打回）；`DoubleAnimation` 走动画线程，是唯一
    顺滑路径。通知脉动与过渡共用 `Opacity`，靠 `Storyboard.Stop()` 交接。
    "单指针不变量"保留：进新按钮时旧悬停记录当场作废，不等 `PointerExited`。
18. **截图先问、装软件先问、PowerShell 只用 7**：红线在
    `G:\50_Dev\Projects\Active\AGENTS.md`，本文件不复制全文。

## 4. 未完成的待办 / 已知限制

- **旧载荷热替换**：未实现；换载荷必须重启 explorer（预览脚本已自动化这一步）。
- **隐藏标签 + 图标背景**：栏匠“隐藏标签”与任务按钮背景仍冲突，未改。
- **同一 explorer 只允许一个 XAML 实时消费者**：栏匠「隐藏标签」与随影 / CTM 工具同时开启
  会互抢，后连接者生效、先连接者静默失效；本版不做共存仲裁。
- **托盘溢出面板**：`^` 弹出面板不接管，保持系统原样（有意为之）。
- **Windows 10**：未验证；栏匠“隐藏标签”要求 Win11 Build ≥ 22631。
- **图标边框**：只改颜色，复用系统 1px 槽位，不改厚度。
- **通知“静态红底”细节**：底色默认 70%（2026-12-07 从 100% 调的）；换主题 / 强调色可能
  需重采样。
- **垃圾文件清理**：待用户确认清单后执行（仓库根 `debug.log` 实为输入法日志、`dist/` 里
  1.10.x 及更早的 exe 与 `.sha256`）。
- 已闭合、不要再开工：日志轮转、panic 留证、异常退出自检（v1.11.0 已完成）。

## 5. 踩坑记录

- `Taskbar.TaskListButton` 没有 `IsPointerOver` / `IsActive` 等四态属性；
  `GetPropertyValuesChain` 也读不到悬停画刷。
- `BackgroundElement` 与 `Icon`、`RunningIndicator` 是兄弟节点；容器是
  `TaskListLabeledButtonPanel` 的模板根 Panel，不是 `IconPanel`。
- 系统画刷对象会被多态复用：同一指针先灰后红 / 蓝，按对象地址缓存分类必然误判。
- 隐藏系统层用 `Visibility=Collapsed`，不要和系统动画抢 `Opacity`。
- 运行时日志在 **exe 同级 `data`**（便携 / 预览）或 `%LOCALAPPDATA%`（安装版）；
  跟随日志必须取最新的一份，否则窗口看起来“卡死”。
- 关闭 cmd 想连带退出软件，需要作业对象（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`）。
- PowerShell 5.1 读 UTF-8 日志要加 `-Encoding UTF8`；非 ASCII 的 `.ps1` 无 BOM 会乱码
  （`build.ps1` 因此保持纯 ASCII，中文名由码点拼出来）。
- 批处理里 `for /f` 包 PowerShell 管道容易被 `^|` 转义坑到；能用简单回退就不用管道。
- 旧载荷常驻 explorer 时，新载荷可能不加载；预览脚本的哈希标记就是为减少无谓重启。
- **GitHub 不会过滤中文文件名**：`gh release upload` 传什么名就是什么名；发布前先把
  `dist/` 的中文名复制成英文名再上传。
- release 构建是 `panic=abort`：崩溃前只有 panic 钩子能写日志；强杀 / 断电只能靠运行标记识别。
- 载荷的 `payload.log` 在 C++ 侧按 256 KB 原地截断；宿主日志由 `rotate_on_start` 归档。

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
| `CHANGELOG.md` | 版本变更历史（当前 1.11.0） |
| `docs/00-repo-layout.md` | 目录结构、构建命令、版本号来源 |
| `docs/01-requirements.md` | 需求基线（含已实现/未实现） |
| `docs/02-architecture.md` | 架构与模块职责 |
| `docs/03-recolor-mechanism.md` | 改色机制与真机实测数据（技术向取证） |
| `docs/04-recolor-guide.md` | **改色说明书（大白话）**：每个区域改什么、怎么判深浅、出问题怎么查 |
| `docs/release-notes-v1.11.0.md` | 本次 GitHub Release 文案 |
| `progress.md` | 本文件：接手用进度与决策 |
