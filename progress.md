# 栏匠 / 随影 研发进度

> 最后更新：2026-12-08（v1.12.0 已发布；文档与取证脚本漂移已清理）。
> 本文件只保留“新开对话需要立刻知道”的内容；历史细节看 `CHANGELOG.md` 与 `git log`，
> 需求基线看 `docs/01-requirements.md`，架构看 `docs/02-architecture.md`，改色机制看
> `docs/03-recolor-mechanism.md`。

## 1. 当前状态

- 仓库：`Yi-One1/BarWright`，MIT 协议不可变；栏匠与随影自 1.7.0 起共用版本号、同一 tag、
  同一个 Release。
- 版本：**1.12.0**（上一版 v1.11.0，2026-12-07；本版为 MINOR）。两产品一起出包，
  共 4 个发布资产（2 个便携 exe + 2 个安装器；不带 `.sha256`）。
- 发布：tag `v1.12.0`（commit `57b6706`）→
  [Release v1.12.0](https://github.com/Yi-One1/BarWright/releases/tag/v1.12.0)，
  4 个英文名资产已上传并核对 `digest`：
  栏匠 3758592 B / 安装器 1515724 B，随影 3745792 B / 安装器 1511161 B；
  不带 `.sha256`。自动更新器按 `<英文名>_v<版本>_setup.exe` **精确匹配**，
  中文名会直接导致更新失败。
- 测试基线：`cargo test --release --workspace` = **418 passed / 0 failed / 1 ignored**；
  `payload/build.sh` 编译通过；两产品 release 构建 + 五项门禁通过；
  `check_plate_box.py`、`check_hover_response.py`、`check_inject_retry.py`、
  `check_hover_priority.py`、`check_log_isolation.py` 全 PASS。
- 工作区：本版代码、文档与自检脚本已提交；`git status` 应只剩 gitignore 内的构建产物。
- 环境：Windows 11 26H2 Build 26300.9974，PowerShell 7，NSIS（`makensis`），Node（前端构建）。
- 发布方式：`build.ps1 -Product <shadebar|barwright>` 五项门禁 → `dist/` → `gh release create`。
- 预览：`1. 栏匠BarWright一键启动预览.bat` / `2. 随影ShadeBar一键启动预览.bat`，
  自动停旧实例、按载荷哈希决定是否重启 Explorer、只跟随本次实例的日志、关闭窗口即退出软件。

## 2. 已完成的事项

### 2.0 v1.12.0（本版，两组需求均已验收）

- **悬停优先于选中 + 悬停透明度回 50%**：四态优先级改为
  **通知 > 悬停 > 选中 > 默认**；配置只存基础悬停透明度 50%，悬停在已选中图标上时
  载荷运行时 +20（封顶 100%）。老配置一次性迁回 50，之后尊重用户设置。
  事件路径与全量扫描共用 `ComputePlateTargets`，修掉“悬停已选中图标慢半拍”。
- **图标边框透明度**：新增【边框·悬停】【边框·选中】两个滑块，默认各 50%；
  悬停在已选中图标上时边框 alpha 与背景一起 +20。栏匠配置尾部追加两项，随影追加
  `S-84/S-85`（总数 74）；颜色与透明度打包成 `0xAARRGGBB` 下发。
- **边框 + 背景尺寸**：只开背景 38×38；边框 + 背景外 40×40、背景 38×38。
  根因是系统背景块 `BorderThickness=1` 只把颜色画在边框内侧，而自建层此前固定把
  1px 折算进 margin。现在 `IconPlate` 记住系统原始 margin / 边框厚度，
  `ApplyPlateGeometry` 按边框开关切换布局盒；`check_plate_box.py` 锁住两种尺寸。
- **盒模型整套抄系统块**：`CopyBoxModel` 复制宽 / 高 / 最小最大宽高 / 对齐 / 内外边距 /
  圆角共 11 项，禁止硬编码 Stretch；非 Stretch 时用系统实测尺寸兜底（必须在折叠前读）。
- **一键预览不再显示测试日志**：单测的日志出口（`Runtime::note`、着色日志、
  随影 `config::note`）在 `cfg!(test)` 下不落盘；预览脚本只查本产品目录，并在启动后
  优先跟随“本次启动后被写过”的日志。新增 `check_log_isolation.py` 锁住。
- **载荷日志路径**：`payload.log` 优先写在载荷模块所在目录（与宿主 `data` 一致），
  已真机确认 `data/payload.log` 有内容；不再依赖会被资源管理器重启清空的
  `%LOCALAPPDATA%\ShadeBar`。

### 2.1 v1.11.0 基线

- 外观「主题」改磁贴（四档预览、主题色五色块）。
- 日志超 2 MiB 下次启动归档 `.1`~`.3`；运行中不换文件。
- 崩溃可追溯：`running.session`、panic 钩子记录线程 / 行号 / 原因。
- 通知闪烁“闪两下就停”（单程 750 ms，低点 0.3，共 3 s）。

### 2.2 更早里程碑（摘要）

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
15. **磁贴与下拉共用 `SetChoice`**：`Control` 变体只决定画法，不为外观新增命令。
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

## 4. 未完成的待办 / 已知限制

### 4.0 收尾现状

1. **第 1、2 组已验收**，代码与自检脚本已提交。
2. **v1.12.0 已发布**：版本号、CHANGELOG、Release notes、`dist` 打包、tag、
   4 个英文名资产均已上传并核对 `digest`。
3. **垃圾文件清理已执行**（2026-12-07），结果见 §4.2。
4. **载荷日志路径**：已真机确认 `data/payload.log` 有内容，此项闭合。

### 4.1 已知限制 / 长期待办

- **旧载荷热替换**：未实现；换载荷必须重启 explorer（预览脚本已自动化）。
- **隐藏标签 + 图标背景**：栏匠“隐藏标签”与任务按钮背景仍冲突，未改。
- **同一 explorer 只允许一个 XAML 实时消费者**：栏匠「隐藏标签」与随影 / CTM 工具同时开启
  会互抢，后连接者生效、先连接者静默失效；本版不做共存仲裁。
- **托盘溢出面板**：`^` 弹出面板不接管，保持系统原样（有意为之）。
- **Windows 10**：未验证；栏匠“隐藏标签”要求 Win11 Build ≥ 22631。
- **图标边框**：只改颜色，复用系统 1px 槽位，不改厚度。
- **通知“静态红底”细节**：底色默认 70%；换主题 / 强调色可能需要重采样。
- 已闭合、不要再开工：日志轮转、panic 留证、异常退出自检（v1.11.0 已完成）。

### 4.2 清理结果（2026-12-07）

- **已删除**：仓库根 `debug.log`；`dist/verify`、`dist/data`；1.12.0 的 4 个英文名副本；
  `payload/build` 里的 `GlomTap.*` 与 `ShadeBarTap.obj/.exp/.lib`；
  `.screenshots`；`evidence/tap-consume-20261127`。合计释放约 51.1 MB。
- **保留**：`dist` 内全部历史版本（54 个文件，约 102.3 MB）与 1.12.0 的 4 个中文名正式件；
  `payload/build/ShadeBarTap.dll`（构建必需）；`.trae/`、`.workbuddy/`；
  `target/` 与 `node_modules`（构建缓存，删后需重编译 / 重新安装依赖）。
- 项目外可选：`%LOCALAPPDATA%\ShadeBar` 的旧日志与旧载荷 DLL，本次未动。

### 4.3 文档 / 取证脚本漂移（2026-12-08 已清理）

1. **Q-1 归档闭合**：需求文档仍记「manifest 注释残留 `runas`」为待办，实际两份 manifest
   早已是 `asInvoker`，全仓 grep `runas` 0 命中。`docs/01-requirements.md` §4.7 / §11 已加
   闭合标注并追加变更记录 1.7。
2. **取证脚本日志路径**：`check_payload_sync` / `check_indicator_restore` /
   `check_indicator_coldboot` / `check_chevron_diag` / `check_hittest_probe` 原来固定读
   `%LOCALAPPDATA%\ShadeBar\payload.log`，而 1.12.0 起日志在载荷 DLL 旁边（预览/便携 =
   `dist\data\payload.log`）。现改为候选列表挑**最新存在**的一份：
   `--log` → `SHADEBAR_PAYLOAD_LOG` → `dist\data` → 仓库 `data` → `%LOCALAPPDATA%\ShadeBar`
   → `%LOCALAPPDATA%\BarWright`。五个脚本仍是「有真机日志才有结论」，没日志时老实报
   「日志不存在」而不是给出假结论。
3. **`check_reconnect_logic.py` R7 断言过期**：原断 `g_restore.indSelectedBrush`，该字段在
   自建背景层改造后已删。改断当前真实缓存：`ResetSharedBrush()`、`g_chevronHandle = 0`、
   `g_atCache` / `g_indSelState` / `g_hoverActiveCache` / `g_bgStateCache` 全清。
   `--self-test` 反向自测同时通过（改坏会红）。
4. **`dist` 残留**：4 个 `*_v1.11.0*.new.exe`（合计 10.04 MiB）属历史打包中间件，
   本次处理结果见 §4.2 之后追加条。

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
- **GitHub 不会过滤中文文件名**：`gh release upload` 传什么名就是什么名；发布前先把
  `dist/` 的中文名复制成英文名再上传。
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
| `CHANGELOG.md` | 版本变更历史（当前 1.12.0） |
| `docs/00-repo-layout.md` | 目录结构、构建命令、版本号来源 |
| `docs/01-requirements.md` | 需求基线（含已实现/未实现） |
| `docs/02-architecture.md` | 架构与模块职责 |
| `docs/03-recolor-mechanism.md` | 改色机制与真机实测数据（技术向取证） |
| `docs/04-recolor-guide.md` | **改色说明书（大白话）**：每个区域改什么、怎么判深浅、出问题怎么查 |
| `docs/release-notes-v1.12.0.md` | 本次 GitHub Release 文案 |
| `progress.md` | 本文件：接手用进度与决策 |

自检脚本（`tools/`，纯源码文本检查，不跑程序）：

| 脚本 | 锁住的不变式 |
|---|---|
| `check_plate_box.py` | 自建层整套抄系统盒模型、禁止硬编码 Stretch、只背景 38×38 / 边框+背景外 40×40 内 38×38、`ApplyPlateGeometry` 随开关切换 |
| `check_hover_response.py` | 悬停用 XAML 独立动画、禁止逐帧补间回归 |
| `check_inject_retry.py` | `ERROR_NOT_FOUND` 立即返回、三档退避都在 |
| `check_hover_priority.py` | 优先级 通知>悬停>选中>默认（唯一实现 `ComputePlateTargets`）、`BoostAlpha` 封顶、alpha=0 不加深、边框悬停优先且悬停已选中也 +20、事件路径与全量扫描共用 |
| `check_log_isolation.py` | 测试不写真实日志、预览只查本产品目录并优先跟随本次启动后的日志 |
