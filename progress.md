# 栏匠 / 随影 研发进度

> 最后更新：2026-12-16（v1.16.0 已通过验收并发布；本文件已按收尾口径整理）。
> 本文件只写「新开对话立刻要知道」的内容；逐版本历史看 `CHANGELOG.md` 与 `git log`。
> 需求基线 `docs/01-requirements.md`，架构 `docs/02-architecture.md`，改色机制 `docs/03-recolor-mechanism.md`，
> 改色说明书（大白话）`docs/04-recolor-guide.md`，界面设计记录与例外清单 `PROJECT-DESIGN.md`。

## 1. 当前状态

- 仓库：`Yi-One1/BarWright`（**公开**，MIT 协议不可变）；栏匠与随影自 1.7.0 起共用版本号、
  同一 tag、同一个 Release。
- 版本：**1.16.0**（MINOR：配置层升级为结构化 schema 2、关闭窗口即销毁 WebView2 并重开还原）。
  **2026-12-16 已通过用户验收，按 `收尾.md` 执行发布**：tag `v1.16.0`，Release 文案写在 GitHub Release；
  上一个已发布版本是 1.15.0（1.14.x 原生窗口试验版已撤回）。
- 测试基线（2026-12-16 实测）：
  - `cargo test --release --workspace` = **436 passed / 0 failed / 1 ignored**（含 `shadebar-inject` 载荷 10 项）
  - `cargo test --profile release-inject -p shadebar-inject` = **10 passed**
  - `npm test`（`crates/wb-ui/ui`）= **48 passed / 7 个文件**（字号、排版预算、几何、颜色、光标、主题观感、初始视图七份契约）
  - `python tools/check_author_name.py`、`python tools/check_release_naming.py` = 通过
- 本版内容（已并入 1.16.0）：
  - 关闭窗口即销毁窗口，WebView2 进程随之退出、内存释放；进程退回托盘，重开时在原线程按需重建（决策 37）。
  - 重开还原上次关闭前的页面 + 所在节 + 窗口大小/位置/最大化；重启软件回默认主界面、880×620 居中。
  - 窗口以隐藏态建出、前端首次读到模型再显示（5 秒兜底），避免 WebView2 加载期白底。
  - 提交：`19430c8`（销毁与页面/节记忆）、`28cc0e1`（几何与首帧）。
  - 验收修复（2026-12-15 晚，用户实测三项）：
    ①**最大化记忆失效**——前端点 × 走 `ui_request_close`，直接销毁、不经过 `CloseRequested`，
    而 `note_maximized` 只写在 `CloseRequested` 里；改为在 `destroy_webview` 里统一读
    `is_maximized` 并快照 `outer_position` / `inner_size`（还原后再关也准），首帧显示前先 `maximize`
    再 `show`（隐藏态调 `maximize()` 不可靠）。
    ②**关窗后内存不回落**——WebView2 加载过的页留在宿主工作集里，任务管理器「内存」列一直显示
    开窗时的高位（实测关窗后 ~78 MB）；销毁后延迟 1 秒调 `SetProcessWorkingSetSize(-1, -1)`，
    实测降到 ~5 MB，Private Bytes 始终 41 MB 不增长。
    ③**随影「恢复默认设置」漏颜色**——`COLOR_SECTION_KEYS` 只列了旧槽位 S-16~S-22 / S-30~S-37，
    没列界面真正读写的 S-52~S-60 / S-64~S-80 / S-84~S-85，导致暗底/亮底颜色与透明度不重置；
    补齐 54 项并加断言（栏匠走整体 `settings.color` 替换，无此问题）。
- **配置层升级到 schema 2**（组 1–3，已并入本版）：两产品共用一份设置模型。
  - 新增 `crates/wb-settings`：`Settings { color, endpoints, appearance, app, taskbar }`，
    两个产品共用同一份结构、序列化、默认值与 `to_runtime_cfg()`；
    `ColorSettings` 的 serde 实现按稳定键生成字段名（无手写"第 N 项"表）。
  - 应用级枚举（`Accent` / `CloseAction` / `ThemeChoice` / `TrayAction`）从 `wb-ui` 下移到
    `wb-settings`，`wb-ui` 只 re-export，避免两份定义漂移。
  - `SLIDER_FIELDS` 补上亮度阈值与平滑系数（读写可用；两个产品界面都不画这两行，
    只用于承接随影的旧值，栏匠读不到、写默认）。
  - 随影已接入（组 2）：`config.rs` 只剩「旧槽位 → 字段」的一次性迁移与 schema 2 读写，
    `ui.rs` 直接读写 `Settings` 的字段，`recolor.rs` 不再有第二套映射表；
    迁移成功立刻写回 schema 2，损坏文件改名 `.bak` 后用默认值启动。
  - 栏匠已接入（组 3）：`settings.rs` 只剩 `defaults()`、旧数组 `migrate()` 与
    `load`/`save`；`to_values`/`from_values` 与那张「项 → 下标」的落盘逻辑全部删除。
    旧数组的 61 个槽位常量仍保留，只为迁移与测试夹具服务。
  - 至此两个产品共用：一份 `Settings` 结构、一份 serde、一份 `to_runtime_cfg()`、
    一份 `load`/`save`、一份「节 → 默认值」的 reset 语义；产品差异只剩默认值与显示清单。
  - 旧文件（schema 1 的位置数组）只读迁移，迁移后落盘只写 schema 2；回退旧版会读成
    「未知版本 → `.bak` 备份 + 默认值启动」（用户已接受：丢设置但不崩溃）。
  - `wb-shell::config_store` 同步瘦身：只留旧格式只读解析（`parse`）与数据目录路径，
    删掉 `encode` / `save_atomic` / `load` / `LoadOutcome` 与 `SCHEMA_VERSION`——
    落盘只剩 `wb_settings::store` 一份。
  - 提交：`2451b72` 共享模型、`6b8b1c0` 随影接入、`12c40a8` 栏匠接入、`9df1575` 文档与 wb-shell 瘦身。
- 上一版 1.15.0：托盘单击/双击独立设置、记住上次界面、窗口层恢复 Tauri 2 + WebView2、注入载荷改 Rust cdylib；细节见 `CHANGELOG.md`。
- 门禁：`build.ps1 -Product shadebar|barwright` 各五项全绿（**2026-12-16 两产品 1.16.0 实跑**）；
  `payload/build.sh` 编译通过。
- 下一步（1.16.0 之后）：
  - 无阻塞项。候选：Win10 兼容性验证（目前只在 Win11 26H2 实测）、多显示器支持（当前只跟主屏）。
  - `wb-recolor` 与 `shadebar-inject` 有历史 clippy 告警，全仓 `-D warnings` 仍会红；只对改动 crate 单独跑。
- 环境：Windows 11 26H2 Build 26300.9974；PowerShell 7；NSIS（`makensis`）；Node 24.22.1 / npm 12.2.3。
- 发布资产命名（**1.13.5 起**）：本地 `dist\` 用中文名
  `栏匠BarWright-v<ver>-x64-setup.exe` / `-x64-portable.zip`（随影同理）；
  GitHub Release 用英文名 `BarWright-v<ver>-x64-setup.exe` / `-x64-portable.zip`。
  便携 zip 固定含 `栏匠BarWright.exe`（或 `随影ShadeBar.exe`）+ `LICENSE.txt` + `使用说明.txt`。
  更新器（`wb-shell/src/update.rs` 的 `setup_asset_name`）按
  `<英文名>-v<版本>-x64-setup.exe` **精确匹配**。
- **GitHub 会改写非 ASCII 资产名**：官方 REST 文档明确「non-alphanumeric characters」会被重命名，
  所以中文名只留在本地 `dist\`，上传前必须复制成英文名；1.13.5 发布页额外挂一份
  `BarWright-v1.13.5-setup.exe`（无 `-x64`）给 ≤1.13.4 的旧客户端，**仅此一次**。
- 历史兼容：1.13.2 及更早的 Release 保持原样；1.13.3 曾手工补一份下划线桥接包；
  1.13.4 起不再产下划线文件；1.13.5 起不再产无架构文件。
- 预览：`1. 栏匠BarWright一键启动预览.ps1` / `2. 随影ShadeBar一键启动预览.ps1`，
  自动停旧实例、按载荷哈希决定是否重启 Explorer、只跟随本次实例的日志、关闭窗口即退出。

## 2. 已完成的事项

v1.13.4 的四项改动单独记在 §8，下面只列更早的版本。

### 2.1 v1.13.3：发布命名收敛为短横线单一写法

**问题**：资产名有两套——1.13.1 起发布端产 `栏匠BarWright-v<ver>-setup.exe`，而更新器
匹配的是 `<英文名>_v<版本>_setup.exe`（下划线），于是每版都得额外传一份旧名副本续命。
两套名字长期并存，「该传哪个」永远说不清，还容易漏传导致断更。

**改法**：更新器只认短横线一种命名，删除旧名兜底分支与配套测试夹具；`build.ps1` 不再生成
兼容副本。**下划线保留两处，都只此一次**：1.13.2 及更早的 Release 原样不动（那几份资产对应
当时客户端的匹配规则）；1.13.3 手工补了一份 `_v1.13.3_setup.exe` 桥接，让旧客户端能一步
跳到本版、之后走短横线。1.13.4 起不再产出下划线文件。

**旧客户端怎么跟上**：它们的匹配规则固化在各自二进制里，改发布端救不了；靠 1.13.3 上
那份下划线桥接文件一步跳到本版，之后就走短横线。所以本次不需要手工重装。

### 2.2 v1.13.2：字体族修正

**问题**：v1.13.1 把字体族写成裸名 `"Segoe UI Variable"` + `font-optical-sizing: auto`，
两者都不起作用。全站当时是靠回退链里第二个名字 `"Segoe UI Variable Text"` 侥幸生效的，
20px 页标题拿不到 Display、12px 小字拿不到 Small。

**证据（四重，都可复现）**：

1. 注册表 `HKLM\...\Fonts` 只有 1 条 `Segoe UI Variable (TrueType) → SegUIVar.ttf`
   （老版 Segoe UI 有 14 条）——可变字体一个文件顶掉 14 个，**单条目是正常设计**。
2. `SegUIVar.ttf` 的 name 表只自称一个族名；`Small/Text/Display` 是 15 个命名实例的样式名。
3. GDI `EnumFontFamiliesExW` 枚举出 84 个 face，归成 `… Small` / `… Text` / `… Display`
   三个族名，**枚举不到裸名**。
4. 浏览器宽度实测（无头 Edge，14px 同一段文字）：裸名 244.984 = 绝对不存在的字体名 244.984；
   给裸名加 `serif` / `Arial` 回退时完全跟着回退 → 从未命中。三个后缀名各有独立宽度：
   `Display` 228.641 < `Text` 231.938 < `Small` 239.047，符合「字越大越紧凑」的光学尺寸规律。

外部印证：微软自家设计系统 `microsoft/atlas-design` PR #607 原文「不能在 CSS 里直接用
Segoe UI Variable，必须用 Segoe UI Variable Text」；Edge 字体团队同口径，并说明系统这版
**没有可用的 opsz 轴**——实测 `font-optical-sizing` auto/none 与
`font-variation-settings:'opsz' 5/36` 宽度逐位相同。

**改法**：`:root` 新增 `--font-text`（14/18px）、`--font-small`（12px）、
`--font-display`（20px），body 用 text、15 个 12px 规则挂 small、`.page-title` 挂 display，
删掉 `font-optical-sizing`。测试锁死三档、裸名禁令、12px 必须 Small（30 → 31 项）。

**影响**：只有数字与拉丁字符的字形，中文仍回退 `Microsoft YaHei UI`，观感变化很小；
880 / 720 两档横向溢出仍为 0。

**坑**：`document.fonts.check()` 对任何族名都返回 `true`（连乱写的名字也 true），
不能用它判断系统字体是否存在；判命中要**比宽度**（目标族名 vs 一个绝对不存在的名字）。

### 2.3 v1.13.1：界面数值对齐 + 前端契约测试

界面评审（`docs/05-design-review.md`，对照 Microsoft Learn 官方 Type ramp / Geometry / Title bar）
发现数值成体系偏离，按五组整改，结论如下：

- **字体**：字号归位 12/14/18/20（原 13.5 / 12.5 / 11.5 / 14.5 等半档）；字重只留 400/600
  （原 650/500/700）；每条声明补官方配对行高。族名当时改成裸名 `"Segoe UI Variable"` +
  `font-optical-sizing: auto`，**这一步是错的，1.13.2 已按字号改用三档族名**（见上条）。
- **排版**：无头浏览器实测量盒子，880 / 720 两档横向溢出 **0 处**，标签与控件间距恒为 16px。
- **几何**：卡片圆角 **12**、控件 **6**、内嵌件 4（先按官方 8/4 落地，验收后按比例复核改为 12/6，
  依据见 `PROJECT-DESIGN.md` §3.1）；主题色块 22×22 方块 → **44×26**；组间距 22 → 12；按钮 30 → 32。
- **颜色**：6 处写死成暖棕 `rgba(32, 29, 25, …)` 的阴影收进 `--shadow-rgb`（中性黑），
  自定义粉/绿/蓝/紫主题下不再露棕边。
- **测试**：新增 vitest 四份契约测试共 30 项；`vitest.config.ts` 必须串行（并行会在 Windows 上
  争同一临时缓存文件，偶发 EPERM 并**静默少跑一个文件**）。
- **文档**：新建 `PROJECT-DESIGN.md`（设计系统基准 + 例外清单 + 圆角比例表）；同步修正用户级 skill
  `win11-desktop-ui-standards`（原来把官方 8/4 当唯一答案，且色块圆角在两处写法矛盾）。

### 2.4 更早里程碑（摘要）

- **1.13.0**：分段控件替代下拉（4 处）、图标区宽度默认 33%（带迁移标记）、
  「启动时最小化」只对 `--autostart` 生效、分段取值回归修复。
- **1.12.0**：悬停优先于选中、图标边框透明度两个滑轨、自建层盒模型抄系统块。
- **1.11.0**：主题改磁贴、日志超 2 MiB 启动时归档、崩溃留证、通知闪烁「闪两下就停」。
- **1.10.x**：四态图标背景改自建层 + 事件驱动（系统共享画刷零写入）；更新校验改读 Release `digest`。
- **1.9.0**：标题栏新版本提示、关于页展示 Release 更新内容。**1.8.x**：单实例激活、外观页重做。
- **1.7.0**：两产品统一版本号与发布流程。**1.6.0**：主题色与明暗自适应、窗口壳统一。
- **1.0–1.5**：随影单产品阶段（glom 注入、图标提取、四态背景、XAML 诊断接口）。
  **0.4.0 → 1.0**：从旧版单文件程序迁到两产品 workspace。

## 3. 关键决策（不要再推翻）

1. **改色用合法 XAML 接口**：`IXamlDiagnostics` + `IVisualTreeService`，所有属性读写回 UI 线程
   （`PostToUi`），不碰私有结构 / 机器码。
2. **任务栏图标四态用自建层，不改系统画刷**。系统 Storyboard 会持续覆盖普通写入；
   自建层几何复制系统块，系统块在背景开关打开时 `Visibility=Collapsed`。
3. **事件驱动优先，轮询兜底**：悬停 / 选中 / 尺寸变化在事件回调里立即重绘，保证跟手。
4. **系统共享画刷零写入**：托盘、`^`、任务按钮可能共享画刷，写一次就串色。
5. **通知分类按「当前颜色」而不是对象地址**：暖红 / 橙才算通知，加 300 ms 余温防误判。
6. **应用按钮只看 `TaskbarFrameRepeater` 子树**，托盘 / `^` 不在其中。
7. **透明度默认值**：悬停 50%（已选中图标上运行时 +20 = 70%）、选中 50%、通知 70%、默认态 0%。
   改默认值必须配一次性迁移标记，且**按标记项下标判断**，不能用 `len < SETTING_COUNT`
   （每加一项项数就变，会反复覆盖用户设置）。
8. **预览启动器放在作业对象里**：关闭终端窗口必须连带退出软件。日志只跟随**本产品、本次启动后
   被写过**的那一份——不能跨产品、也不能只按历史修改时间挑「最新」。
9. **SemVer 2.0.0**：不兼容 → MAJOR；向下兼容新功能 → MINOR；修 bug / 纯视觉与文档 → PATCH；
   两产品一起按最高影响级别升版。
10. **载荷常驻 explorer**：新载荷必须在重启 explorer 后加载；旧载荷在时新注入可能被跳过。
11. **更新校验只认 GitHub Release 资产的 `digest`（sha256）**；发布不带 `.sha256`。
12. **发布资产名一律英文**：GitHub 会**重命名**含非字母数字字符的资产名（官方 REST 文档
    「Upload a release asset」明确列出 non-alphanumeric characters，2026-12-15 复核；
    手工上传中文名会被过滤/改写）。所以本地 `dist\` 可以用中文名，上传前必须复制成英文名；
    更新器按英文名精确匹配，改名即断更。旧结论「GitHub 不会自动滤掉中文」已作废。
13. **日志只在启动时轮转**：运行中换文件会让一键预览的实时跟随失去目标。
14. **崩溃恢复只做「留证据 + 清理」，不加看门狗进程**：任务栏 / 标签还原由载荷心跳负责。
15. **下拉 / 磁贴 / 分段共用 `SetChoice`**：`Control` 变体只决定画法，不为外观新增命令。
16. **自建背景层盒模型整套抄系统块**，不许「抄一半 + 强制 Stretch」；非 Stretch 时用实测尺寸兜底，
    且必须在折叠系统块之前读。
17. **通知闪烁时长按观感对齐，不再量化系统**：闪两下、单程 750 ms、低点 0.3；
    要改先跟用户确认观感。
18. **颜色一次写死，渐变只动 `Opacity`**：逐帧 `put_Color` 必然掉帧；通知脉动与过渡共用
    `Opacity`，靠 `Storyboard.Stop()` 交接。
19. **四态优先级：通知 > 悬停 > 选中 > 默认**，边框跟背景同一条优先级；事件路径与全量扫描
    必须共用 `ComputePlateTargets`。
20. **红线**：截图先问、装软件先问、PowerShell 只用 7；规则在全局 `AGENTS.md`，本文件不复制全文。
21. **图标边框透明度与背景同口径**：两个滑轨默认各 50%；悬停已选中图标时边框 alpha 与背景
    一起 +20，封顶 100%；颜色与透明度打包成 ARGB 下发。
22. **自建层布局盒随边框开关切换**：只背景 38×38；边框 + 背景时外 40×40 / 内 38×38。
    由 `ApplyPlateGeometry` 统一切换，不能固定缩进。
23. **测试进程不写真实日志**：单测没有初始化产品身份，数据目录会落到默认身份；
    所有产品日志出口在 `cfg!(test)` 下直接返回。
24. **分段控件外观**：容器是**灰槽**（7% 文字色），选中项是**白底小块 + 1px 描边 + 轻阴影 + 600**，
    不做整块染色。深色档槽用 7% 白、选中块 `#333`。
25. **前端取「选项当前值」必须按控件种类穷举**：`choiceWhen` 依赖它，漏一种等于把依赖它的整组
    设置永久灰掉。用 `switch` + `never` 兜底，让新增种类在编译期报错。
26. **「启动时最小化」只对开机自启生效**：靠注册表命令里的 `--autostart` 标志区分；
    手动启动永远开主界面。
27. **图标区宽度默认 33%，迁移只认「恰好等于旧默认 50」**：真机上存在用户手调的 30%，
    无条件迁移会覆盖用户选择。
28. **界面数值以「比例」而非「绝对值」为准**：圆角按 `圆角 ÷ 元素短边` 选档（容器 12、控件 6），
    字号只用官方梯度 12/14/18/20，字重只用 400/600。任何偏离写进 `PROJECT-DESIGN.md` 例外段。
29. **前端契约测试已经是基线**：改样式数值前先改 `PROJECT-DESIGN.md` 记录、再改测试断言，
    顺序不能反；`npm test` 与 `cargo test` 一样属于提交前必跑。
30. **文档只留能接手的内容**：过程细节归 `git log` 与 `CHANGELOG.md`，本文件只放状态、决策、待办。
31. **字体族按字号选三档，裸名禁用**：`Segoe UI Variable Small`（12px）/ `Text`（14、18px）/
    `Display`（20px）。裸名 `"Segoe UI Variable"` 浏览器解析不到，`font-optical-sizing` 与
    `font-variation-settings:'opsz'` 对本机这版零变化。三条均由实测 + 微软设计系统 PR #607 证实，
    **不要再改回「单一族名 + 自动光学尺寸」**。
32. **光标跟 Web 惯例，不跟 Win32 原生**：页内可点控件一律 `cursor: pointer`，禁用态回
    `default`，文本框 `text`；右上角最小化 / 最大化 / 关闭属于窗口外壳，保持 `default`
    （与 Barline、Windows 原生一致）。`body` 的 `cursor: default` 会被控件继承，所以每个
    可点控件必须显式写 pointer——`tests/cursor.test.ts` 逐个钉住。
33. **主题磁贴与色块的观感以 Barline 为准，但只借样式不借结构**：磁贴底色走 `--ctl`
    （浅 #ffffff / 深 #323232），悬停用 4.5% 叠加色 `--hover`；色块描边改 1px 内阴影，
    悬停 `scale(1.06)`、禁用 35%；「颜色自适应」的暗底 / 亮底取色按钮沿用同一套
    `scale(1.06)` 反馈。本项目「标签在上、磁贴在下」的行结构、说明文字与
    「浅色模式 / 深色模式」文案不跟着改——用户 2026-12-14 明确只要颜色与悬停一致。
34. **等宽字体只给机器字符串**：路径 / URL / 版本串用 `.mono`（Cascadia Mono →
    Consolas → `Microsoft YaHei UI`）；滑轨右侧数值读数是普通 UI 文字，走 Small 档
    12/16 + `tabular-nums`，不换等宽字体（WinUI 的 NumberBox 也不换）。2026-12-14
    用户验收时指出读数用了等宽字体，已改；数字靠 tabular-nums 保持等宽、不随取值跳。
35. **1.13.5 起资产名带架构、便携版用 zip**：本地 `中文名+英文名-v<版本>-x64-setup.exe` /
    `-x64-portable.zip`；Release 用纯英文名。zip 只放 exe + `LICENSE.txt` + `使用说明.txt`，
    解压即用，不再发裸 exe 便携版。更新器只认 `-x64-` 新名；旧客户端靠 1.13.5 发布页
    额外挂的一份无架构 setup 过渡，**只此一次**，之后不再产旧名。命名由
    `tools/check_release_naming.py` 静态锁住（含 zip 内容与更新器拼名）。
36. **托盘左键单击与双击是两项独立设置**：选项各为「无操作 / 打开软件界面」，默认单击无操作、
    双击打开软件界面（2026-12-15 用户拍板「都默认双击打开」）；两项**不加小字提示**。旧配置迁移：
    旧 `托盘左键动作` = 单击打开时 → 单击打开 / 双击无操作；= 双击打开时 → 单击无操作 / 双击打开。
    当单击=打开且双击=无操作时，单击要等一个系统双击间隔（`GetDoubleClickTime`）再打开，双击不动作；
    其余组合按各自动作直接生效（见 `wb_shell::tray::tray_click_plan`）。旧槽位只保留布局/迁移，不再展示。
37. **关闭窗口即销毁 WebView2，重开恢复「页面 + 所在节 + 窗口几何」**：点关闭不再隐藏，而是 `destroy()` 窗口，
    WebView2 进程随之退出；Tauri 事件循环常驻（`RunEvent::ExitRequested` 里 `prevent_exit`），
    下次打开在原线程按需重建。页面与所在节由 `wb_ui::ViewMemory` 记在内存（前端 `ui_note_view`
    上报、`ui_take_initial_view` 取回）；窗口大小 / 位置 / 最大化由 `GeometryMemory` 记在内存，
    **在 `destroy_webview` 里读关闭瞬间的 `is_maximized` / `outer_position` / `inner_size`**
    （`ui_request_close` 不经过 `CloseRequested`，事件累积值也可能停在还原动画中间帧），
    只记普通状态（最大化时的满屏尺寸不覆盖原大小，最小化的 -32000 位置忽略），
    还原位置不在任何屏幕内时居中；要最大化就先 `maximize()` 再 `show()`
    （隐藏态调 `maximize()` 不可靠）。窗口以隐藏态建出，前端第一次读到模型（`ui_model`）
    再显示，5 秒仍未就绪则兜底显示，避免 WebView2 加载期白屏；销毁后延迟 1 秒
    `SetProcessWorkingSetSize(-1, -1)` 回收工作集，否则任务管理器「内存」会一直停在开窗时的高位。
    `open_remembered` 只 `show()`，`open_view` 才指定页面。**重启软件默认主界面**，不持久化页面与几何。
    代价是每次打开多一次 WebView2 初始化（0.3–1 秒）。
38. **项目署名统一为「毅One」**：范围限定在 Cargo authors、LICENSE 版权行、两个产品 exe 的
    CompanyName、两个 NSIS 安装器 Publisher、`tools/compare-exe-builds.py` 作者头、以及新增变更记录；
    **不改**应用 ID（`Yi-One1.ShadeBar` / `Yi-One1.BarWright`）、GitHub 账号/链接、需求文档已有作者列
    与历史文档。`tools/check_author_name.py` 静态锁住并禁止旧署名回潮。
39. **日志轮转按现行实现定稿**（继续决策 13）：每产品单个日志，启动时若 > 2 MiB 归档为 `.1`
    并保留 `.1`~`.3` 共 3 份历史，运行中不轮转；不再按天切分 / 保留 7 天。`docs/01` 的
    FR-13 / FR-44 / NFR-10 / T04.5 已按此口径更新。
40. **崩溃恢复收口为「只留证据 + 清理」**（延续决策 14）：不做自动重启 / 守护进程；panic 钩子能捕获的
    崩溃写证据，任务管理器强杀不保证留证；下次启动清理残留。`docs/01` 的 FR-14 / NFR-06 / A-27 / T04.3
    已对齐，A-27 关闭，不再作为待验收项。

## 4. 未完成的待办 / 已知限制

### 4.1 已知限制（长期）

- **旧载荷热替换**：未实现；换载荷必须重启 explorer（预览脚本已自动化）。
- **隐藏标签 + 图标背景**：栏匠「隐藏标签」与任务按钮背景仍冲突，未改。
- **同一 explorer 只允许一个 XAML 实时消费者**：栏匠「隐藏标签」与随影 / CTM 工具同时开启会互抢，
  后连接者生效、先连接者静默失效；不做共存仲裁。
- **托盘溢出面板**：`^` 弹出面板不接管，保持系统原样（有意为之）。
- **Windows 10**：未验证；栏匠「隐藏标签」要求 Win11 Build ≥ 22631。
- **图标边框**：只改颜色，复用系统 1px 槽位，不改厚度。
- **通知「静态红底」**：底色默认 70%；换主题 / 强调色可能需要重采样。
- **自动更新**：链路已于 2026-12-12 由用户真机验收通过（含 1.13.3 的短横线资产名匹配），
  不再是悬案；细节见 §4.2。

### 4.2 待验证

- ~~自动更新全程~~ **已验收（2026-12-12，用户真机手动验证）**：下载 → 校验 digest →
  静默安装 → 拉起新版，走的是 1.13.3 的短横线资产名匹配，结果正常。以后动更新器
  （`wb-shell/src/update.rs`）要重跑这一趟。
- A-04 / A-05（开机自启改 HKCU `Run` 项）：代码已实现（`ShadeBar` / `BarWright` 两个值名，
  命令带 `--autostart`）。2026-12-15 本机核对：`BarWright` 值存在且带 `--autostart`；`ShadeBar`
  当前未写入（其自启开关需在验收时单独开启验证）。**重启电脑登录后的 30 s 内出现托盘图标与
  UAC=0 仍待用户真机复验**（不要在自动化流程里替用户重启）。
- A-27 崩溃恢复：**已对齐并关闭（2026-12-15，CR-09）**：`docs/01` 的 FR-14 / NFR-06 / A-27 / T04.3
  统一改为决策 14「只留 panic 证据 + 下次启动清理，不自动重启、不设看门狗」；不再列为待办。
- **1.13.5 新资产名的自动更新链路**：≤1.13.4 旧客户端认无架构旧名升到 1.13.5 的路径已从本机安装
  日志观察到（2026-12-15 09:49 检测到 v1.13.5 → 更新助手退出后重启为 1.13.5）；1.13.5 客户端认
  `-x64-setup.exe` 升到下一版仍待下次发布后复验。

### 4.3 本机环境问题（与代码无关）

- ~~2026-12-12 发现本机启动栏匠窗口全白、30 秒不就绪~~ **2026-12-15 复检已恢复正常**：
  打开安装版 1.13.5 窗口后日志出现「窗口已打开（功能页）」「前端已就绪（读到了模型）」，
  截图确认整个界面正常渲染，未复现白屏。此前判断为 WebView2 环境问题；目前不再阻塞视觉验收。
  若再次出现，仍按环境问题排查（换用户数据目录 / 修复 WebView2 运行时），不要先怀疑界面代码。

## 5. 踩坑记录

- `Taskbar.TaskListButton` 没有 `IsPointerOver` / `IsActive` 等四态属性；
  `GetPropertyValuesChain` 也读不到悬停画刷。
- `BackgroundElement` 与 `Icon`、`RunningIndicator` 是兄弟节点；容器是
  `TaskListLabeledButtonPanel` 的模板根 Panel，不是 `IconPanel`。
- 系统画刷对象会被多态复用：同一指针先灰后红 / 蓝，按对象地址缓存分类必然误判。
- 隐藏系统层用 `Visibility=Collapsed`，不要和系统动画抢 `Opacity`。
- 运行时日志在 **exe 同级 `data`**（便携 / 预览）或 `%LOCALAPPDATA%`（安装版）；
  跟随日志必须选本产品本次实例的那一份，否则窗口看起来「卡死」或串台。
- 关闭 cmd 想连带退出软件，需要作业对象（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`）。
- **预览日志名必须跟各产品 `storage.rs` 的 `log_file` 一致**：栏匠是 `barwright-runtime.log`，
  随影是 `shadebar.log`。旧随影 bat 写成 `shadebar-runtime.log`，窗口一直跟错文件
  （2026-12-13 改 ps1 时修正）。
- PowerShell 5.1 读 UTF-8 日志要加 `-Encoding UTF8`；非 ASCII 的 `.ps1` 无 BOM 会乱码
  （`build.ps1` 因此保持纯 ASCII，中文名由码点拼出来）。
- 批处理里 `for /f` 包 PowerShell 管道容易被 `^|` 转义坑到；能用简单回退就不用管道。
- **`gh release upload` 传什么名就是什么名**：发布前先把 `dist/` 的中文名复制成英文名再上传。
- **`dist/` 根目录只放当前版本**：历史发布件统一在 `dist/历史版本/`。改名规则每次发版都要
  手工挪一次（`build.ps1` 只往根目录写，不做归档），否则根目录会重新堆成一坨。
- release 构建是 `panic=abort`：崩溃前只有 panic 钩子能写日志；强杀 / 断电只能靠运行标记识别。
- 载荷的 `payload.log` 在 C++ 侧按 256 KB 原地截断；宿主日志由 `rotate_on_start` 归档。
- **布局矩形相同 ≠ 肉眼相同**：系统 `Border` 的 `BorderThickness=1` 会让 `Background` 只涂在
  边框内侧，可见面积比布局盒小 2px。这类问题先读 `[Geom]` / 量像素，别靠目测。
- **边框开 / 关会改变外层尺寸**：不能固定折算 1px；正确做法是 `ApplyPlateGeometry` 随开关切换。
- **系统原生悬停有两个值**：未选中图标 50%、已选中图标 70%。配置只存基础值 50 + 运行时 +20。
- **优先级里悬停必须排在选中前面**，否则光标压在当前窗口图标上时悬停底色完全不生效。
- **事件路径与全量扫描必须共用同一套优先级**，否则要等 ≥250 ms 才变悬停色，肉眼就是「慢半拍」。
- **通知图标被悬停时先显示悬停色，是系统画刷切换导致的，不是优先级写反**；用户明确要这个效果。
- **白底套白底 = 看不见**：分段控件最初容器底色与卡片同色，只剩一圈灰边。正解是灰槽 + 白块（决策 24）。
- **新增控件种类会漏**：`Control` 加变体后前端「收集当前选项值」漏了一种，依赖它的联动全灰（决策 25）。
- **迁移会覆盖用户手调值**：默认 50 → 33 时无条件迁移会改掉真机上手调的 30%（决策 27）。
- **WebView2 宿主问题无法用浏览器渲染复现**：无头 Edge 能验布局，验不了窗口白屏 / 注入时机 / DPI。
- **本机沙箱限制**：PowerShell 禁 `Add-Type` 与 COM 实例化 → 没法把文件送回收站；
  `reg.exe` 在黑名单里，读注册表用 `Get-ItemProperty`。
- **公开仓库的截图先遮账户信息**：`docs/spikes/ref-settings.png` 曾带 Windows 账户名、
  头像与 QQ 邮箱，2026-12-14 已删除、结论改成文字；以后桌面 / 设置 / 资源管理器截图
  入仓前先裁掉或遮住账户区。

## 6. 常用命令

```powershell
# 载荷（Rust cdylib，静态 CRT）
& "C:\Program Files\Git\bin\bash.exe" payload/build.sh

# 全量测试
cargo test --release --workspace
cd crates\wb-ui\ui; npm test        # 前端契约测试（45 项）

# 前端（改完必须重建，dist 进仓库）
cd crates\wb-ui\ui; npm run build

# 打包（五项门禁 + dist + NSIS 安装器）
pwsh -NoProfile -File build.ps1 -Product shadebar
pwsh -NoProfile -File build.ps1 -Product barwright

# 预览（推荐，自动处理旧实例 / Explorer / 日志）
pwsh -NoProfile -File ".\1. 栏匠BarWright一键启动预览.ps1"
pwsh -NoProfile -File ".\2. 随影ShadeBar一键启动预览.ps1"
```

## 7. 文档索引

| 文档 | 用途 |
|---|---|
| `README.md` | 面向用户：功能、下载、安装、开发构建 |
| `CHANGELOG.md` | 版本变更历史（当前 1.15.0） |
| `PROJECT-DESIGN.md` | **设计记录**：设计系统基准、官方入口与核对日期、例外清单、圆角比例表 |
| `docs/00-repo-layout.md` | 目录结构、构建命令、版本号来源 |
| `docs/01-requirements.md` | 需求基线（含已实现/未实现、历次裁定） |
| `docs/02-architecture.md` | 架构与模块职责（历史文档，不改写） |
| `docs/03-recolor-mechanism.md` | 改色机制与真机实测数据（技术向取证） |
| `docs/04-recolor-guide.md` | **改色说明书（大白话）**：每个区域改什么、怎么判深浅、出问题怎么查 |
| `docs/05-design-review.md` | 界面设计评审（对照 Windows 官方基准，2026-12-12） |
| `docs/release-notes-v1.15.0.md` | 本次 GitHub Release 文案 |
| `docs/release-notes-v1.13.5.md` 及更早 | 历史 Release 文案（只读，不改写；1.14.x 原生试验版文案仅保留在对应 tag / GitHub Release） |
| `progress.md` | 本文件：接手用进度、决策、待办 |

自检脚本（`tools/`，纯源码文本检查，不跑程序）：

| 脚本 | 锁住的不变式 |
|---|---|
| `check_plate_box.py` | 自建层整套抄系统盒模型、禁止硬编码 Stretch、只背景 38×38 / 边框+背景外 40×40 内 38×38 |
| `check_hover_response.py` | 悬停用 XAML 独立动画、禁止逐帧补间回归 |
| `check_inject_retry.py` | `ERROR_NOT_FOUND` 立即返回、三档退避都在 |
| `check_hover_priority.py` | 优先级 通知>悬停>选中>默认（唯一实现 `ComputePlateTargets`）、`BoostAlpha` 封顶 |
| `check_log_isolation.py` | 测试不写真实日志、预览只查本产品目录并优先跟随本次启动后的日志 |
| `check_reconnect_logic.py` | 重连 12 条不变式（含 R7 四态缓存全清） |
| `check_shutdown_logic.py` | 退出时逐层还原、先还原再停注入 |
| `check_release_naming.py` | `-x64-` 资产命名、便携 zip 三项内容、NSIS OutFile、更新器拼名四处一致，禁止旧名回潮 |
| `check_author_name.py` | 项目署名统一为「毅One」（Cargo / LICENSE / 两产品 exe CompanyName / 安装器 Publisher / 工具头），禁止旧署名回潮；应用 ID 与 GitHub 链接豁免 |

取证脚本（需真机日志，没日志时只会老实报「日志不存在」）：`check_payload_sync` /
`check_indicator_restore` / `check_indicator_coldboot` / `check_chevron_diag` / `check_hittest_probe`，
默认日志路径按候选挑最新。

## 8. 上一批次：v1.13.4（已发布）

### 8.1 光标规范（第 1 组，已完成）

**问题**：`body` 为去掉网页那种文本选择手感写了 `cursor: default`，而 cursor 是继承属性，
于是除了主题磁贴 / 色块 / 分段按钮，其它可点控件（导航、设置入口、按钮、开关、滑块、
下拉、取色器、提示条关闭）全都显示箭头——用户得先点一下才知道能不能点。Barline 反过来：
可点控件一律显式 `pointer`，窗口按钮保持箭头。

**改法**：上列控件的 `cursor: default` 改成 `pointer`，并给各自的 `:disabled` 补回
`default`；设置页搜索框补 `cursor: text`；`.win-btn` 与 `body` 保持 `default`。

**测试**：新增 `tests/cursor.test.ts`（5 项），钉住 12 个可点控件、8 个禁用态、
窗口按钮与文本框。前端 31 → 36 项。
### 8.2 外观-主题配色与悬停（第 2 组，已完成）

**对照**：Barline（MIT，用户自有项目，只读）的 `.theme-grid` / `.theme-tile` /
`.accent-swatch`。按用户裁定只对齐颜色与悬停，布局、说明行、文案保持本项目原样。

**改法**：
- 新增 `--ctl` 控件底色：浅色 `#ffffff`、深色 `#323232`；磁贴底色从 `--card`
  改为 `--ctl`，深色下磁贴比卡片亮一档，不再陷进卡片里。
- 磁贴悬停底色从实心 `--btn-hover`（#f7f7f7）改为 4.5% 叠加色 `--hover`，描边仍用
  `--line-strong`；与 Barline 的 `--nav-hover` / `--border-strong` 同观感。
- 主题色块去掉 `border: 1px solid rgba(0,0,0,.14)`，改 `box-shadow: inset 0 0 0 1px
  color-mix(in srgb, var(--ink) 12%, transparent)`；加 `transition: transform .12s`，
  悬停 `scale(1.06)`，禁用 `opacity .35`（原 .45）。选中态仍是 2px outline，不随状态改尺寸。

**测试**：新增 `tests/theme.test.ts`（5 项），钉住 `--ctl` 两档值、磁贴悬停组合、
色块内阴影 / 缩放 / 禁用透明度。解析器抽到 `tests/css.ts` 共用。前端 36 → 41 项。
### 8.3 颜色自适应取色块悬停（第 3 组，已完成）

**需求**：把 8.2 的悬停反馈同样加到「颜色自适应」里暗底 / 亮底的取色按钮上。

**改法**：`.color-ctl` 加 `transition: transform .12s ease`，`hover:not(:disabled)`
放大 `scale(1.06)`；禁用态不触发（hover 选择器已排除 `:disabled`，cursor 仍为 default）。
尺寸仍是 44×26，与主题色块一致，放大只走 transform，不参与布局。

**测试**：`tests/theme.test.ts` 增加 2 项（共 7 项），钉住过渡、放大倍率与禁用光标。
前端 41 → 43 项。
### 8.4 滑轨读数的字体（验收后补，已完成）

**问题**：`NumberControl` 给读数挂了 `.mono`，于是所有滑轨右侧的数字走 Cascadia Mono /
Consolas，落在项目「三档 Segoe + 等宽只给机器字符串」的规范之外；Cascadia 在本机也可能
不存在，实际回退到 Consolas，看起来像代码。

**改法**：`.number-val` 去掉 `.mono`，显式写 `--font-small` 12/16 + `tabular-nums`
（数字仍等宽，不随取值跳）；`.mono` 补 `"Microsoft YaHei UI"` 中文回退，含中文的路径不再
掉进系统等宽宋体。字号、行高与控件高度都不变，布局零变化。

**测试**：`type-scale.test.ts` 增加 2 项（共 9 项），钉住读数的族名 / 字号 / 行高 /
tabular-nums，以及 `.mono` 的中文回退。前端 43 → 45 项。

## 8A. 本批次：v1.13.5（已验收，已发布）

### 8A.1 资产命名与便携 zip

**需求**：本地打包名加中英文与架构段，便携版改为 zip；GitHub Release 用英文名，
因为 GitHub 会过滤非 ASCII 资产名（本次已用官方文档复核，见决策 12）。

**改法**：
- `build.ps1` 新增 `-x64-` 段，产出 `<中文><英文>-v<版本>-x64-setup.exe` /
  `-x64-portable.zip`；zip 用 staging 目录组装，固定放 exe + `LICENSE.txt` +
  `使用说明.txt`（`resources/portable-readme.txt`，UTF-8 BOM），写完立即枚举校验。
- `installer/*.nsi` 的 `OutFile` 同步加 `-x64-`；构建摘要新增 `portable` / `setup` / `archived`。
- 新增 `tools/check_release_naming.py`：锁住 `$arch='x64'`、两产品命名、zip 三项内容、
  NSIS OutFile、更新器拼名，禁止旧命名回潮。
- 同名产物已存在时保留原件、新构建写 `.new.exe` / `.new.zip`；本次 1.13.5 未发布，
  已用最新一次构建替换成对的 zip/setup，保证 zip 内 exe 与门禁 exe 哈希一致。

**实测（2026-12-15）**：
- 栏匠 `dist\栏匠BarWright-v1.13.5-x64-portable.zip`（1,848,407 B）+ `-x64-setup.exe`（1,520,114 B）；
  zip 内 `栏匠BarWright.exe` 3,767,296 B、`使用说明.txt` 564 B、`LICENSE.txt` 1,064 B。
- 随影 `dist\随影ShadeBar-v1.13.5-x64-portable.zip`（1,841,866 B）+ `-x64-setup.exe`（1,513,387 B）；
  zip 内 `随影ShadeBar.exe` 3,754,496 B、`使用说明.txt` 564 B、`LICENSE.txt` 1,064 B。
- 两产品 formal / verify 各五项门禁全绿，FileVersion 1.13.5.0。

### 8A.2 更新器只认新名

`setup_asset_name` 改为 `<英文名>-v<版本>-x64-setup.exe`；所有单测夹具换新名，
并新增断言：同时存在无架构旧名与下划线旧名时不再匹配、只回发布页。
`cargo test --release -p wb-shell update::` = 18 passed。

### 8A.3 收尾发布（2026-12-15）

- 已发布：<https://github.com/Yi-One1/BarWright/releases/tag/v1.13.5>，
  GitHub `latest` 已指向 v1.13.5。
- Release 资产 6 个：两产品各 `-x64-setup.exe`、`-x64-portable.zip`，
  外加一次性旧名 `BarWright-v1.13.5-setup.exe` / `ShadeBar-v1.13.5-setup.exe`。
  资产名、大小与 `sha256:` digest 均已和本地文件核对一致。
- 已把本地中文名复制成英文名上传；旧名 setup 由安装包副本改名，`build.ps1` 不生成。
- README 下载表已切到 1.13.5；`docs/release-notes-v1.13.5.md` 为本页文案。
- 1.13.4 的四个旧产物已移入 `dist\历史版本\`（现 76 个文件），`dist\` 根目录只剩
  1.13.5 的四个文件。
- 发布后仍需真机复验两条更新路径（§4.2），并确认 GitHub 资产 digest 与本地一致。
- **清理（2026-12-15 已确认执行）**：删除 `dist\release-upload`（9.31 MB）、
  `dist\verify`（3.68 MB）、`.screenshots`（0.14 MB）、`scratch\ui-audit`（0.04 MB）与
  `%TEMP%\bw-build-shadebar.log`；共约 13.2 MB。保留 `target\`、`payload\build\`、
  `node_modules\`、`dist\` 当前 4 个包与 `dist\历史版本\` 76 个包。
- **文档检查**：README / progress / CHANGELOG / `docs/00-repo-layout.md` / 本页 Release notes
  已更新；`PROJECT-DESIGN.md`、`docs/01`–`05`、历史 Release notes 已检查，43 个 Markdown
  文件的相对链接 0 处缺失；按「历史文档不改写」跳过旧版正文。截图已查：
  `barwright-main.png` 摄于 1.13.1，README 已注明「功能与布局未变」；未发现账号、邮箱、
  Token 或本机用户路径。

## 8B. 本批次改动（已并入 v1.15.0）

### 8B.1 托盘左键单击 / 双击改为两项独立设置（第 1 组，已完成）

- 共享设置模型 `crates/wb-ui/src/app_settings.rs`：删除旧 `TrayClick` 三选一，改为 `TrayAction`
  （`None` = 无操作 / `Open` = 打开软件界面），新增 `TRAY_SINGLE_KEY` / `TRAY_DOUBLE_KEY`；
  通用分组 6 行，新增两项为分段控件且**无 hint**（不加小字提示）。
- 栏匠配置尾部追加 `ITEM_TRAY_SINGLE` / `ITEM_TRAY_DOUBLE`；随影追加 `S87` / `S88`；旧槽位
  （栏匠 `ITEM_TRAY_CLICK`、随影 `S40`/`S51`/`S63`）保留布局并按旧选择迁移：
  单击模式 → 单击打开/双击无操作；双击模式 → 单击无操作/双击打开。
- 默认值：单击无操作、双击打开软件界面。单测覆盖往返、迁移、损坏/越界回退、旧选项键拒绝。

### 8B.2 左右键独立判定并记住上次界面（第 2 组，已完成）

- `wb-shell::tray::tray_click_plan` 四组合判定；单击=打开且双击=无操作时用 `SetTimer` +
  `GetDoubleClickTime` 延迟一个系统双击间隔，双击=无操作；其余组合立即响应，不出现重复打开。
- `wb-shell::host` 新增 `HostMessage::Timer` 与定时器辅助；两产品 `main.rs` 接入 `on_timer` /
  取消待触发单击；右键菜单与打开动作会取消未触发计时。
- `open_remembered`：窗口已存在时只 `show()` 不发送 `navigate`，保留 React 的页面 + 所在节；
  新进程/新窗口（含重启软件）仍从 `WindowView::Main` 开始。

### 8B.3 项目署名统一为「毅One」（第 3 组，已完成）

- 改动：`Cargo.toml` authors、`LICENSE` 版权行、两产品 `build.rs` 的 CompanyName、
  两个 `.nsi` 的 Publisher、`tools/compare-exe-builds.py` 作者头；新增
  `tools/check_author_name.py` 静态自检并禁止旧署名回潮。
- 不改：应用 ID（`Yi-One1.ShadeBar` / `Yi-One1.BarWright` / manifest）、GitHub 账号与链接、
  需求文档已有作者列与历史文档。已核对两产品 release exe 的 CompanyName 均为「毅One」。

### 8B.4 文档口径、README 截图与进度（第 4 组，已完成）

- `docs/01-requirements.md` 升 1.9（CR-09）：FR-05 改为 HKCU Run 现行口径；FR-07/§6.5 写入
  S-87/S-88 与迁移；FR-13/FR-44/NFR-10/T04.5 写入启动时 >2 MiB 归档、保留 3 份；
  FR-14/NFR-06/A-27/T04.3 按决策 14 收口；A-04/A-05 记录已实现与待真机复验；§12 新增记录。
- `README.md` 截图已用本轮新构建（1.13.5 界面）重新拍摄并裁成 `880×621` 存入
  `docs/images/barwright-main.png`，图注改为「截图摄于 1.13.5」。
- 验证：两产品 release 全量测试 432 passed / 1 ignored；前端 45 passed；
  `check_author_name.py` 通过；新构建视觉核对「设置 > 通用」两项分段控件与无小字提示。
- 尚未做（等用户验收后另行安排）：版本号提升、CHANGELOG 定稿、打包、发布、清理。

## 8C. 本批次改造：注入载荷改写为 Rust cdylib（已并入 v1.15.0）

- 新增 `crates/shadebar-inject`（cdylib，`[profile.release-inject]`，panic=unwind + 继承 release 的 opt-level=z / fat LTO / strip）：
  - `abi.rs`：手写 XAML 诊断 / WinRT 接口 trait 与结构体，vtable 顺序 / IID / 结构体布局按 SDK `xamlOM.h` 与 cppwinrt 头文件逐项核对。
  - `com.rs`：`TapObject`（`IObjectWithSite` + `IVisualTreeServiceCallback2`）视觉树增量筛选、chevron 识别、标签句柄记录、全量快照重建；`IClassFactory`；`DllMain` / `DllGetClassObject` / `DllCanUnloadNow` 导出。
  - `worker.rs`：IPC 主循环（代际退位 / 陈旧 shutdown 判定 / 隐藏标签意愿 / probe 触发 / 250~1000ms 轮询 / pulse settle / apply 条件 / disable 还原 / 心跳超时还原 / 重连哨兵与自动夺回 / 退避重试）。
  - `xaml.rs` / `plates.rs` / `ops.rs`：属性链读写、共享画刷与选中态画刷、自建背景层盒模型、悬停/选中/通知四态优先级、Storyboard Opacity 过渡与通知两下闪烁、指针/尺寸/属性变更监听、标签隐藏、逐层还原与 HitTest 只读探针。
  - `ipc.rs`：与宿主 `wb-recolor` 逐字节一致的 80B / 64B 共享内存布局（单测锁定 size/offset/align）。
  - `logs.rs` / `util.rs` / `state.rs`：DLL 同级 `payload.log`（兜底 `%LOCALAPPDATA%\ShadeBar`，256KB 轮转）、宽字符/进程/模块工具、状态容器。
- 构建与产物：`payload/build.sh` 改为 `cargo build --profile release-inject -p shadebar-inject --target x86_64-pc-windows-msvc` 并复制为 `payload/build/ShadeBarTap.dll`；`build.ps1` 同步改为 Rust 载荷构建 + 复制；release-inject 产物约 409 KB（408,576 B），导出仅 `DllCanUnloadNow` / `DllGetClassObject` / `DllMain`，依赖仅系统 DLL（无 VCRUNTIME/MSVCP）。
- 清理：删除 `payload/ShadeBarTap.cpp`、`payload/ShadeBarIpc.h`、`payload/ShadeBarTap.def`、`payload/GlomTap.cpp`、`payload/GlomTap.def`；更新 `payload/README-build.txt`、`.gitignore`、active 源码注释与 README / docs/00 / docs/03 / docs/04。
- 静态检查：`tools/check_*.py` 中 8 个源码不变量脚本改指向 Rust 源（`plates.rs` / `ops.rs` / `worker.rs` / `com.rs` / `ipc.rs` / `wb-recolor/src/lib.rs`）。
- 回退说明：原生 Rust 窗口层（提交 880dd82）已放弃，窗口层保持 Tauri 2 + WebView2；界面相关文档、原生 UI 单测与 1.14.x 改动不在本分支。
- 说明：原 C++ 实现保留在历史 git 提交中；`docs/02-architecture.md`、`docs/spike-*`、`docs/qa-report.md`、旧 release notes 等历史文档未改写。

## 8D. 1.15.0 收尾：回退原生窗口与发布（2026-12-15）

- 回退决策：1.14.0 / 1.14.1 的原生 Rust 窗口观感不达预期，用户决定退回 Tauri 2 + WebView2 基线
  `65f25e3`，保留 Rust 注入载荷 `65b02c2`；同时带上 `bc879b0` 的待命日志修复。
- 过程：分支 `restore-tauri-rust-inject` 从 `65f25e3` 出发 cherry-pick `65b02c2`，
  解决 `Cargo.lock` / `README.md` / `docs/00-repo-layout.md` / `progress.md` 四处冲突，
  补 `worker.rs` 修复并修正文档格式；验证通过后 `main` 指向 `a51dba3` 并强推 GitHub。
- 版本：按 `收尾.md` 升 **1.15.0**（MINOR；必须高于已发布的 1.14.1，且相对 1.13.5 带托盘新设置）。
- `build.ps1` 的便携 zip 生成改用 .NET `ZipFile`（本机便携 PowerShell 7.7.0 的
  `Compress-Archive` 模块签名校验会失败；zip 内容与三项校验逻辑不变）。
- 发布：tag `v1.15.0` 已推送，Release 已发布并成为 GitHub `latest`：
  <https://github.com/Yi-One1/BarWright/releases/tag/v1.15.0>，
  文案见 `docs/release-notes-v1.15.0.md`；1.14.0 / 1.14.1 的 tag 与 Release 保留未删。
- 资产校验（Release digest 与本地 sha256 一致，仅挂 4 个英文名资产）：

| 资产 | 大小 | SHA-256 |
|---|---:|---|
| `BarWright-v1.15.0-x64-portable.zip` | 1,908,233 B | `0e7e7575…f0b3bb` |
| `BarWright-v1.15.0-x64-setup.exe` | 1,532,610 B | `1ceeffb8…2ad3f7` |
| `ShadeBar-v1.15.0-x64-portable.zip` | 1,901,779 B | `0a10a3af…91da88` |
| `ShadeBar-v1.15.0-x64-setup.exe` | 1,526,156 B | `746391d8…359b1f` |

- 测试与门禁：`cargo test --release --workspace` 442 passed / 0 failed / 1 ignored；
  `cargo test --profile release-inject -p shadebar-inject` 10 passed；`npm test` 45 passed / 6 文件；
  两产品 `build.ps1` formal / verify 五项门禁全绿，程序 FileVersion 1.15.0.0；
  两个便携 zip 解压后 `--version` 均为 v1.15.0。
- 文档检查：README / CHANGELOG / progress / `docs/00-repo-layout.md` / `docs/release-notes-v1.15.0.md`
  已更新；`PROJECT-DESIGN.md`、`CONTEXT.md`、`docs/01-05`、历史 Release notes 等已检查、无需修改；
  活跃 Markdown 相对链接 0 处缺失。隐私检查：跟踪文件未发现真实用户名、个人路径、邮箱、Token；
  `evidence/` 历史日志使用 `<user>` 占位，`update.rs` 测试用例使用 `C:\Users\Me\...` 假路径。
  截图仍为 1.13.5 的 Tauri 界面，与本版一致，未新拍截图。
- 历史与临时文件：1.14.1 四个安装包已移入 `dist\历史版本\`（现 88 个文件），
  `dist\` 根目录只剩 1.15.0 四个包；清理清单见 §9，等用户确认后再删。
- 说明：skill `win11-desktop-ui-standards` 中与原生自绘相关的改动（§0 适用范围、§11 构建条件、
  §11.0 原生验证段、frontmatter/关键词）已撤回；自动更新资产口径条目保留。

## 8E. 本批次改动（1.16.0 之后，进行中，未发布）

> 用户指定 5 项需求，按组推进：每组补测试 → 测试全绿 → 更新文档 → 本地 commit；
> 全部组完成后交给用户验收，验收通过再等用户单独安排收尾（版本号 / CHANGELOG / tag / Release 本轮不动）。

### 8E.1 组 1：右键菜单改名 + 关于页对齐（已完成）

- 栏匠与随影托盘右键菜单第一项「主窗口」→「主界面」（两产品各加一条文案常量 + 单测）。
- 关于页「仓库与许可」三行：`.about-list` 由 `align-items: baseline` 改为 `center`，
  去掉 `.about-link` 的 `align-self: center` 特例；键名、中间值/链接与右侧按钮按行垂直居中。
  前端契约测试 `geometry.test.ts` 新增 1 项（48 → 49 项）。
- 文档：`README.md` 托盘菜单文案同步改为「主界面」。

### 8E.2 组 2：三项目统一滑块标准（仅改栏匠 + 更新 skill，已完成）

- 新标准（2026-12-16 定，栏匠 / Barline / PowerHub 共用；Barline、PowerHub 本轮不改）：
  原生 `<input type="range">` + `accent-color`，高 **20px**、滑轨固定宽 **120px**；
  滑轨与右侧数值间距 **6px**（4 网格唯一登记例外）；数值列定宽 **44px** 右对齐、
  `tabular-nums`、**Text 14/20**；控件块 **170px**，`.row-ctl` 最小宽同步改 170px。
  颜色行程透明度滑块取消 `.swatch-pair .number-ctl` / `.number-val` 压窄特例，同用 170px；
  720px 窗口下颜色行标签仍剩 140px（≥ 120px 预算）。
- 测试：`layout-budget.test.ts` 新增 2 项（滑轨/间距/数值列/控件块尺寸关系、颜色行无压窄特例）；
  `type-scale.test.ts` 数值读数断言改为 Text 14/20；`geometry.test.ts` 间距例外加入 6px。
  前端 49 → 51 项。
- 文档：`PROJECT-DESIGN.md` §二/§三/§四 已登记滑块统一标准与 6px 例外；
  skill `win11-desktop-ui-standards` §0.1 / §4 控件表 / §6 间距 / 验收清单第 4 条已同步。

### 8E.3 组 3：判定区域「图标区起点」新增「跟随系统」（已完成）

- 设置模型（`wb-recolor/src/settings.rs`）：图标区起点三态 `follow`（跟随系统，默认，排第一）
  / `left`（左侧）/ `center`（居中）；存储槽值 0=左、1=中、2=跟随，槽位位置不变。
  schema 2 新增隐藏迁移标记 `region-anchor-follow-migrated`：旧配置（无标记）里
  `region-anchor: "left"` 一次性迁到 `follow`，`"center"` 保留；之后用户主动选回「左侧」
  会带标记落盘、不再被覆盖。schema 1 迁移（栏匠 / 随影）同样把旧「左侧」迁到「跟随系统」。
- 运行时（`wb-recolor/src/lib.rs`）：`IconsAnchor::Follow` 由 `RegionCfg::icons_span()`
  每拍读 `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\TaskbarAl`
  （DWORD：0=左对齐 → Left，1 / 缺失 / 读失败 → Center），不挂监听线程，系统设置一改
  下一拍（采样间隔内）即跟随；`wb-recolor` 增加 `Win32_System_Registry` 特性。
- 界面（两产品 `ui.rs`）：分段控件三项「跟随系统 / 左侧 / 居中」，默认选中「跟随系统」，
  行说明补「跟随系统」解释。
- 测试：wb-recolor 新增 3 项（TaskbarAl 映射 + 真实注册表读数只回 Left/Center；Follow 跟随系统；
  settings 默认跟随系统 / 旧 left 一次性迁移 / 显式 center 保留 / 迁回 left 带标记落盘）；
  栏匠新增 1 项、随影新增 1 项（schema 1 迁移与起点三态读写）。Rust 测试 438 → 443 项全绿。
- 文档：`README.md` 颜色自适应默认值补充「图标区起点默认跟随系统」。

### 8E.4 组 4：系统通知图标（已完成）

- 结论：仓库没有黑底图标（只有 `resources/barwright.ico` / `barwright-icon.png` 这套白底图标）。
  截图里通知左上角的深底三彩卡图标是 Windows 11 对未显式声明 AUMID 的托盘气泡自动生成的
  `NotifyIconGeneratedAumid_*` 身份图标：shell 会把托盘图标快照到 `%TEMP%`，快照缺失或
  首次生成失败时退回反色兜底——截图里正是白底图标的精确 RGB 反色。
- `wb-shell` 新增 `notify_identity` 模块（`Cargo.toml` 增加 `Win32_System_Registry`）：
  启动时在 `storage::prepare()` 之后、建窗口之前，两产品分别调用
  `register(id.app_id, &id.full_name())`：
  1. `SetCurrentProcessExplicitAppUserModelID` 绑定 `Yi-One1.BarWright` / `Yi-One1.ShadeBar`；
  2. 把内嵌的 `resources/barwright-icon.png` 写到数据目录的 `notification-icon.png`
     （稳定路径，不随 `%TEMP%` 清理）；
  3. 写 `HKCU\Software\Classes\AppUserModelId\<app_id>` 的 `DisplayName` + `IconUri`
     （通知归属名称显示为「栏匠 BarWright」/「随影 ShadeBar」）。
- `wb-shell::tray::TrayIcon::balloon`：标题图标由系统蓝色信息圈改为本 exe 的 `1 ICON`
  大尺寸帧（`NIIF_USER | NIIF_LARGE_ICON` + `hBalloonIcon`），资源取不到时退回 `NIIF_INFO`。
- 安装脚本（`installer/barwright.nsi` / `shadebar.nsi`）：卸载时删除 `notification-icon.png`、
  `HKCU\Software\Classes\AppUserModelId\<app_id>` 与 `Notifications\Settings\<app_id>`。
- 测试：`wb-shell` 新增 3 项（AUMID 注册表子键、内嵌图标为合法 PNG；气泡填参有图标时
  `NIIF_USER | NIIF_LARGE_ICON`、无图标退回 `NIIF_INFO`）。Rust 测试 443 → 446 项全绿；
  前端不变（51 项 / 7 文件）。
- 文档：`README.md` 补充系统通知图标说明，并把过期的测试数字更新为当前实测
  （Rust 446 passed / 1 ignored；前端 51 passed / 7 文件）。
- 待真机复验：构建并重装后，双击已运行的栏匠（第二实例）触发「已在运行」通知，
  确认通知左上角归属图标与正文图标都变成白底产品图标。

## 9. 交接：下一步与阻塞项

**已完成（本版）**：v1.15.0 版本号、全量测试、文档更新、两产品打包门禁与 GitHub Release 已按
`收尾.md` 推进；1.14.0/1.14.1 原生窗口试验已回退，界面保持 Tauri 2 + WebView2，注入载荷为 Rust cdylib。

**未完成待办**：A-04 / A-05 开机自启的**重启电脑登录复验**（代码与本机注册表项已核对；
A-27 已按决策 14 对齐关闭，不再是待办）；发布后真机复验 1.13.5 / 1.14.x 安装版自动更新到 1.15.0 的路径。

**下一步**

1. **清理（待用户确认）**：建议删除以下项目内可再生成的临时文件（共约 19.7 MB）：
   - `dist\verify\`：`随影ShadeBar-v1.14.1-verify.exe`（1,324,032 B）、
     `随影ShadeBar-v1.15.0-verify.exe`（3,965,440 B），共 5,289,472 B；
   - `dist\release-upload\`：8 个英文名上传副本（1.14.1 四个 + 1.15.0 四个），共 9,412,765 B，已上传完成；
   - `%TEMP%\barwright-update-1.14.0\`（空目录）、`%TEMP%\barwright-update-1.14.1\`（空目录）、
     `%TEMP%\barwright-update-22604-1797331474.exe`（1,221,632 B）、
     `%TEMP%\barwright-update-37152-1797330845.exe`（3,767,296 B）。
   确认后只删以上条目；保留 `target\`、`payload\build\`、`crates\wb-ui\ui\node_modules\`（68,016,001 B，
   本机前端测试依赖缓存）、`dist\` 当前 1.15.0 四个包与 `dist\历史版本\` 全部 88 个包。
2. 发布后真机复验 1.13.5 / 1.14.x 安装版认 `-x64-setup.exe` 自动更新到 1.15.0 的路径。
3. 以后每次发版都要手工把上一版挪进 `dist\历史版本\`，`build.ps1` 只往根目录写。

**阻塞项**

- 当前无。此前本机 WebView2 白屏（§4.3）已于 2026-12-15 复检恢复正常。
