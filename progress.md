# 栏匠 / 随影 研发进度

> 最后更新：2026-12-15（v1.14.1 已验收，收尾中：开关滑块统一为 15px / 内缩 4px；版本号与文档已更新）。
> 本文件只写「新开对话立刻要知道」的内容；逐版本历史看 `CHANGELOG.md` 与 `git log`。
> 需求基线 `docs/01-requirements.md`，架构 `docs/02-architecture.md`，改色机制 `docs/03-recolor-mechanism.md`，
> 改色说明书（大白话）`docs/04-recolor-guide.md`，界面设计记录与例外清单 `PROJECT-DESIGN.md`。

## 1. 当前状态

- 仓库：`Yi-One1/BarWright`（**公开**，MIT 协议不可变）；栏匠与随影自 1.7.0 起共用版本号、
  同一 tag、同一个 Release。
- 版本：**1.14.1**（PATCH，开关滑块由 17px / 内缩 3px 统一为 **15px / 内缩 4px**；
  轨道 40×23 与位移 17px 不变；功能、配置结构不变）。
  **2026-12-15 已通过用户验收，按 `收尾.md` 执行收尾**：tag `v1.14.1`，
  Release 文案见 `docs/release-notes-v1.14.1.md`；上一个已发布版本是 1.14.0
  （<https://github.com/Yi-One1/BarWright/releases/tag/v1.14.0>）。
- 测试基线（2026-12-15 实测，原生窗口改造后）：
  - `cargo test --release --workspace` = **456 passed / 0 failed / 1 ignored**（单元 452 + doctest 4；其中 `wb-ui` 原生界面/模型/图标/开关几何 57 项、`shadebar-inject` 载荷 10 项；`cargo test -p shadebar-inject --profile release-inject` 另有 10 项）
  - 前端 `npm test` 已随前端目录删除；界面契约改由 `wb-ui` Rust 单测覆盖（见 `PROJECT-DESIGN.md` §四）
  - `python tools/check_author_name.py` = 通过（署名统一检查）
- 1.14.0 的「运行时全 Rust + 后台性能优化」与 5 项验收修复已发布（§8C、§8D）；
  1.14.1 是收尾后视觉微调：开关滑块统一为 15px / 内缩 4px（§8E、§8F）。
- 门禁：`build.ps1 -Product shadebar|barwright` 各五项全绿（2026-12-15 两产品 1.14.1 实跑）；
  `payload/build.sh` 编译通过；`cargo test --profile release-inject -p shadebar-inject` 10 passed。
- 环境：Windows 11 26H2 Build 26300.9974；PowerShell 7；NSIS（`makensis`）；Rust stable 1.99.1。
- 发布资产命名（**1.13.5 起**）：本地 `dist\` 用中文名
  `栏匠BarWright-v<ver>-x64-setup.exe` / `-x64-portable.zip`（随影同理）；
  GitHub Release 用英文名 `BarWright-v<ver>-x64-setup.exe` / `-x64-portable.zip`。
  便携 zip 固定含 `栏匠BarWright.exe`（或 `随影ShadeBar.exe`）+ `LICENSE.txt` + `使用说明.txt`。
  更新器（`wb-shell/src/update.rs` 的 `setup_asset_name`）按
  `<英文名>-v<版本>-x64-setup.exe` **精确匹配**。
- **GitHub 会改写非 ASCII 资产名**：官方 REST 文档明确「non-alphanumeric characters」会被重命名，
  所以中文名只留在本地 `dist\`，上传前必须复制成英文名；1.13.5 发布页曾额外挂无架构旧名
  `BarWright-v1.13.5-setup.exe` 给 ≤1.13.4 的旧客户端（仅此一次）；1.14.0 起只传 4 个 `-x64-` 资产。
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
29. **界面契约测试是基线**（1.14.0 起改由 Rust 承担）：改样式数值前先改 `PROJECT-DESIGN.md` 记录、
    再改测试断言，顺序不能反；原前端 vitest / `npm test` 随前端目录在 1.14.0 删除，
    现由 `crates/wb-ui` 原生布局 / 主题 / 图标单测随 `cargo test --release --workspace` 一起跑。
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
37. **打开软件界面记住上次隐藏到托盘前的「页面 + 所在节」**：窗口隐藏但未销毁，状态保留
    （旧 React 状态；1.14.0 起为 `WindowState`）；`open_remembered` 只显示不切页。**重启软件（新进程/新窗口）
    默认主界面**，不持久化上次页面。`open_view`（设置 / 主界面等显式入口）仍正常切页。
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
41. **窗口层改为原生 Rust（Win32 + Direct2D / DirectWrite），移除 Tauri / WebView2 / React / Node 运行时**：
    用户要求后台内存大幅优化（以实测为准）+ 运行时尽量只留 Rust，并保持现有视觉与交互。窗口直接建在
    主线程复用既有消息循环，不再单开窗口线程；布局 / 主题 / 绘制命令为平台无关纯逻辑可单测，渲染层只执行
    命令；隐藏 / 最小化释放 D2D 目标。设计数值不改；前端 vitest 契约测试由 `wb-ui` Rust 单测接替。
    详见 `docs/adr/0002-native-rust-ui.md`。
42. **注入载荷改写为 Rust cdylib（1.14.0 起）**：`crates/shadebar-inject` 取代 C++ 载荷，两产品共用，
    导出仍仅 `DllMain` / `DllGetClassObject` / `DllCanUnloadNow`；IPC 布局与宿主逐字节一致，
    panic=unwind + 静态 CRT（无 VCRUNTIME/MSVCP）；`payload/build.sh` 与 `build.ps1` 均走
    `cargo --profile release-inject`，载荷文件指纹机制不变。已加载的旧 DLL 需重启 Explorer 后才换新。
43. **原生绘制与旧 CSS 对齐的三条硬规则**（2026-12-15 验收修复沉淀）：
    ① DirectWrite 文本基线按字体真实 `ascent/descent` 算 `(行高-(ascent+descent))/2+ascent`，禁用 `字号×0.8`；
    ② 图标按旧 SVG 原始路径离线展开后圆头描边，不凭目测重画；
    ③ 组透明度按背景预混为不透明色（`fade_over/overlay`），不逐元素叠 alpha。
    窗口图标从高清 logo 按 DPI 生成直通 BGRA 的 HICON 并设 `WM_SETICON` 大/小 + 窗口类图标；
    去灰边用 `DWMWA_BORDER_COLOR = DWMWA_COLOR_NONE`。
44. **1.14.0 按 MINOR 升版**：属于向下兼容的重要运行时改造（配置/数据/界面契约不变，无 MAJOR 破坏），
    且与 1.13.x 的 PATCH 发布边界区分清楚；两产品同版本同 tag 一起出包。
45. **开关滑块统一为 15px / 内缩 4px（2026-12-15 用户拍板）**：BarWright 原为滑块 17px / 内缩 3px；
    Barline 与 PowerHub 为 15px / 4px，skill 与 `PROJECT-DESIGN.md` 现统一登记 40×23、滑块 15px、
    内缩 4px、位移 17px。三项目轨道尺寸与位移不变，只有滑块直径与内边距统一；skill 第 6 点不需再改。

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
  `-x64-setup.exe` 升到 1.14.0 的路径待用户真机复验。

### 4.3 本机环境问题（与代码无关）

- ~~2026-12-12 发现本机启动栏匠窗口全白、30 秒不就绪~~ **2026-12-15 复检已恢复正常**：
  打开安装版 1.13.5 窗口后日志出现「窗口已打开（功能页）」「前端已就绪（读到了模型）」，
  截图确认整个界面正常渲染，未复现白屏。此前判断为 WebView2 环境问题；目前不再阻塞视觉验收。
  若再次出现，仍按环境问题排查（换用户数据目录 / 修复 WebView2 运行时），不要先怀疑界面代码。
  （2026-12-15 同日窗口层已改原生 Rust，不再依赖 WebView2，此问题不再适用。）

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
- **原生窗口去系统标题栏要用 `WS_POPUP | WS_THICKFRAME ...`**：仅靠 `WM_NCCALCSIZE` 返回 0
  仍会看到系统标题栏叠在自绘标题栏上方（双层标题栏）。
- **Direct2D 颜色带 alpha 时 `with_alpha` 要按原 alpha 相乘**，不能把已有透明度直接覆盖为 255
  （分段控件灰槽曾因此被画成深色实心块）。
- **模态遮罩期间必须隐藏搜索 EDIT 子窗口**：子窗口永远盖在父窗口 D2D 内容之上，否则遮罩上会露出白框。
- **模态弹窗（选色 / 下拉菜单 / 选目录）不能在持有 `&mut WindowState` 时进模态循环**：
  走 `WM_UI_DEFERRED` 延迟队列，由自由函数分短借用处理。
- **跨进程 PostMessage 测试脚本需显式 `CharSet.Unicode`**：PowerShell 默认绑定 ANSI 版，
  `WM_CHAR` 的中文 `wParam` 会被截成低字节（曾把「关闭」打成「s镇」）。

## 6. 常用命令

```powershell
# 载荷（Rust cdylib，静态 CRT）
& "C:\Program Files\Git\bin\bash.exe" payload/build.sh

# 全量测试（含 wb-ui 原生界面 / 布局 / 主题 / 模型单测；不再有 npm 测试）
cargo test --release --workspace
cargo build --release --workspace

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
| `CHANGELOG.md` | 版本变更历史（当前 1.14.1） |
| `PROJECT-DESIGN.md` | **设计记录**：设计系统基准、官方入口与核对日期、例外清单、圆角比例表 |
| `docs/00-repo-layout.md` | 目录结构、构建命令、版本号来源 |
| `docs/01-requirements.md` | 需求基线（含已实现/未实现、历次裁定） |
| `docs/02-architecture.md` | 架构与模块职责（历史文档，不改写） |
| `docs/03-recolor-mechanism.md` | 改色机制与真机实测数据（技术向取证） |
| `docs/04-recolor-guide.md` | **改色说明书（大白话）**：每个区域改什么、怎么判深浅、出问题怎么查 |
| `docs/05-design-review.md` | 界面设计评审（对照 Windows 官方基准，2026-12-12） |
| `docs/release-notes-v1.14.1.md` | 本次 GitHub Release 文案 |
| `docs/release-notes-v1.14.0.md` 及更早 | 历史 Release 文案（只读，不改写） |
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

## 8B. 本批次待验收改动（基线 1.13.5，未升版）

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

## 8C. 本批次改造：运行时全 Rust 与后台性能优化（已验收，随 1.14.0 发布）

用户要求：大幅优化后台占用（重点后台内存，以实测大幅改善为准）；运行时尽量只保留 Rust 一种语言；
界面保持现有视觉与交互。按「1. 原生 Rust 窗口层 → 2. Rust 注入载荷 → 3. 性能实测与收口」三组推进。

### 8C.1 窗口层改原生 Rust（第 1 组，已完成）

- 移除：`wb-ui` 的 Tauri 2 / serde / serde_json / tauri-build 依赖，`build.rs`、`tauri.conf.json`、
  `capabilities/`，以及整个前端目录 `crates/wb-ui/ui`（React / TypeScript / Vite / CSS / HTML / npm 配置与 45 项 vitest）。
- 新增界面实现（纯 Rust）：
  - `src/native/theme.rs`：浅色 / 深色 / 五套自定义强调色 token（与原 CSS 逐项一致）、系统深浅色读注册表。
  - `src/native/draw.rs`：Rect / 字体档位（Segoe UI Variable Display / Small / Text、Cascadia Mono）/ 绘制命令 / PNG logo 解码预乘 BGRA。
  - `src/native/layout.rs`：平台无关布局与命中区（标题栏、左栏、卡片行、开关 / 滑条 / 分段 / 色块 / 磁贴 / 下拉 / 路径 / 关于 / 确认弹窗 / 滚动裁剪 / 搜索过滤）。
  - `src/native/render.rs`：Direct2D 软件渲染 + DirectWrite 文本，按 DPI `SetDpi` 全 DIP 坐标；目标重建处理 `D2DERR_RECREATE_TARGET`。
  - `src/window.rs`：无边框 Win32 窗口（`WS_POPUP | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU | WS_CLIPCHILDREN` + `WS_EX_APPWINDOW`、DWM 圆角、WM_NCHITTEST 拖动 / 缩放 / 按钮）；主线程复用既有消息循环；隐藏 / 最小化释放渲染目标，显示重建；记住页面与所在节；
    搜索用原生 EDIT 子窗口（中文输入法 / 右键 / 占位符），子类处理 Esc / Ctrl+F 并同步主窗口焦点快捷键；模态确认期间隐藏 EDIT；
    取色（ChooseColor）/ 下拉菜单 / 选目录走 `WM_UI_DEFERRED` 延迟队列；更新检查与安装在后台线程 + 2s 轮询定时器。
  - `model.rs` / `field.rs` 去掉 serde 派生与 JSON 契约测试，补 Rust 层值测试。
- 测试：`wb-ui` 52 项；全 workspace `cargo test --release --workspace` = **441 passed / 0 failed / 1 ignored**（第 2 组完成后为 451 passed / 1 ignored）。
- 实测核对（授权截图，仅本软件窗口）：主界面 / 设置（通用、外观、关于）/ 颜色页 / 确认弹窗 / 搜索过滤 / 最大化 / 滚动 / 滑条拖动 / 开关 / Esc 关弹窗与旧界面一致；release exe 约 1.1 MB（原约 3.7 MB）。
- 文档与脚本：README、`PROJECT-DESIGN.md`、`docs/00-repo-layout.md`、`docs/adr/0002-native-rust-ui.md`（取代 ADR-0001）、
  `build.ps1` 去掉前端产物门禁、`.gitignore` 去掉前端项；README 主界面截图换为原生重绘后的 1.13.5 界面。
- 后续组：第 2 组把 C++ 注入载荷改写为 Rust；第 3 组做后台内存 / CPU / 打开耗时对照实测与文档收口。

### 8C.2 注入载荷改写为 Rust（第 2 组，已完成）

- 新增 `crates/shadebar-inject`（cdylib，`[profile.release-inject]`，panic=unwind + 继承 release 的 opt-level=z / fat LTO / strip）：
  - `abi.rs`：手写 XAML 诊断 / WinRT 接口 trait 与结构体（`IXamlDiagnostics`、`IVisualTreeService`/2/3、`IFrameworkElement`、`IUIElement`、`IBorder`、`ISolidColorBrush`、`IStoryboard`、`IDoubleAnimation`、`ITimeline`、`IEasingFunctionBase`、`ICoreDispatcher`、`IPanel`、`IGridStatics`、委托接口等），vtable 顺序 / IID / 结构体布局按 SDK `xamlOM.h` 与 cppwinrt 头文件逐项核对。
  - `com.rs`：`TapObject`（`IObjectWithSite` + `IVisualTreeServiceCallback2`）视觉树增量筛选、chevron 识别、标签句柄记录、全量快照重建；`IClassFactory`；`DllMain` / `DllGetClassObject` / `DllCanUnloadNow` 导出。
  - `worker.rs`：IPC 主循环（代际退位 / 陈旧 shutdown 判定 / 隐藏标签意愿 / probe 触发 / 250~1000ms 轮询 / pulse settle / apply 条件 / disable 还原 / 心跳超时还原 / 重连哨兵与自动夺回 / 退避重试）。
  - `xaml.rs` / `plates.rs` / `ops.rs`：属性链读写、共享画刷与选中态画刷、自建背景层盒模型、悬停/选中/通知四态优先级、Storyboard Opacity 过渡与通知两下闪烁、指针/尺寸/属性变更监听、标签隐藏、逐层还原与 HitTest 只读探针。
  - `ipc.rs`：与宿主 `wb-recolor` 逐字节一致的 80B / 64B 共享内存布局（单测锁定 size/offset/align）。
  - `logs.rs` / `util.rs` / `state.rs`：DLL 同级 `payload.log`（兜底 `%LOCALAPPDATA%\ShadeBar`，256KB 轮转）、宽字符/进程/模块工具、状态容器。
- 构建与产物：`payload/build.sh` 改为 `cargo build --profile release-inject -p shadebar-inject --target x86_64-pc-windows-msvc` 并复制为 `payload/build/ShadeBarTap.dll`；`build.ps1` 同步改为 Rust 载荷构建 + 复制；release-inject 产物约 409 KB（408,576 B），导出仅 `DllCanUnloadNow` / `DllGetClassObject` / `DllMain`，依赖仅系统 DLL（无 VCRUNTIME/MSVCP）。
- 清理：删除 `payload/ShadeBarTap.cpp`、`payload/ShadeBarIpc.h`、`payload/ShadeBarTap.def`、`payload/GlomTap.cpp`、`payload/GlomTap.def`；更新 `payload/README-build.txt`、`.gitignore`、active 源码注释与 README / docs/00 / docs/03 / docs/04。
- 静态检查与测试：`tools/check_*.py` 中 8 个源码不变量脚本改指向 Rust 源（`plates.rs` / `ops.rs` / `worker.rs` / `com.rs` / `ipc.rs` / `wb-recolor/src/lib.rs`），`check_hittest_probe.py` / `check_reconnect_logic.py` 的 `--self-test` 全绿；`check_payload_sync.py` 修正 APPLY 日志正则后对真机日志 C1–C9 全 PASS；`check_payload_sync` / `check_chevron_diag` / `check_indicator_coldboot` / `check_indicator_restore` / `check_author_name` / `check_log_isolation` 自测通过。
- 真机验证（Rust 载荷注入 explorer）：成功 `SetSite #1` 与全量快照、`[Tree] n=35 time=1 date=1 tray=6 ind=11 other=16`、15 个自建背景层、正常态共享画刷 assigned=10、选中态三层染色；悬停已选中/常态等状态日志切换正常；隐藏标签 `[Glom] labels want=1 ok=15` 与恢复 `want=0 ok=15`；自动重连 `SetSite #2` 后快照重建并重新着色；宿主被杀后心跳超时 `[Restore]` 还原并转入待命；手动触发 `[Probe]` 生成完整只读探针日志（已修正指针日志格式与旧版一致）；与旧 C++ 载荷共存时旧副本代际退位正常；无 panic / 崩溃。
- 说明：原 C++ 实现保留在历史 git 提交中；`docs/02-architecture.md`、`docs/spike-*`、`docs/qa-report.md`、旧 release notes 等历史文档未改写。
- 收口修正：`worker.rs` 进入宿主退出待命后只首轮执行还原并记一次日志，随后静默等待宿主重新启用，避免每 200ms 重复还原与刷写 `payload.log`（日志里已运行的旧 DLL 副本需 Explorer 重启后卸载）。

### 8C.3 性能对照实测与文档收口（第 3 组，已完成）

- 对照对象：改造前 = `dist\栏匠BarWright-v1.13.5-x64-portable.zip` 内的 1.13.5 发布 exe（Tauri + WebView2，3,767,296 B）；改造后 = 原生 Rust 窗口 + Rust 载荷的 release exe（`target\x86_64-pc-windows-msvc\release\barwright-app.exe`，1,221,632 B）。
- 方法：两者分别解压/复制到隔离临时目录，写入同一份空白 `config.json`（所有功能开关关闭，仅常驻托盘；避免着色/隐藏标签/合并等级干扰），启动后记录主窗口首次可见耗时；静置 3 秒采可见态；向主窗口发 `WM_CLOSE` 隐藏到托盘，静置 10 秒采后台态；按进程树统计 `GetProcessMemoryInfo` 工作集 / 私有提交，`GetProcessTimes` 采 10 秒 CPU 增量（仅统计主程序与 `msedgewebview2.exe` 子进程，排除无关孤儿进程）。测试后已恢复临时改动的注册表项（Run 项与 `TaskbarGlomLevel=2`）。
- 对照结果（典型值；括注多次运行范围）：

| 指标 | 改造前（Tauri + WebView2） | 改造后（原生 Rust） | 变化 |
|---|---|---|---|
| 后台进程数 | 7（主进程 1 + WebView2 6） | 1 | 少 6 个 |
| 后台工作集（隐藏到托盘） | 约 455.8 MB（455~511 MB） | 约 73.8 MB（30~74 MB） | 约降 84%（6.2 倍） |
| 后台私有提交 | 约 219.4 MB | 约 38.1 MB | 约降 83%（5.8 倍） |
| 可见窗口工作集 | 约 432.6 MB（432~488 MB） | 约 82.4 MB（38~83 MB） | 约降 81%（5.3 倍） |
| 启动到窗口可见 | 约 125~175 ms | 约 113~121 ms | 相当 / 略快 |
| 关闭到托盘 | 约 23.8 ms | 约 23.1 ms | 相当 |
| 空闲 CPU（隐藏静置 10 s 后 10 s 采样） | 0.0%（关闭/WebView2 活跃瞬间短时 0.5~1.9%） | 0.0% | 持平（新版无子进程常驻） |
| exe 体积 | 3,767,296 B | 1,221,632 B | 约降 67.6% |

- 最大占用来源：改造前 6 个 `msedgewebview2.exe` 进程合计约 378 MB（占后台工作集约 83%）——随 Tauri/WebView2 整体移除后降为 0；Rust 注入载荷 DLL 304 KB → 409 KB（仍在预算内，运行在 explorer，不增加宿主进程内存）。
- 文档收口：README「系统要求」更新体积/内存/CPU 并新增后台占用实测对照；`progress.md` 记录 §8C.1–§8C.3 与方法；后续验收问题按用户反馈修正。

### 8C.4 验收反馈 5 项界面还原修复（2026-12-15，用户复验通过）

1. **文字/内容/按钮偏上**：根因是 DirectWrite 统一行距的基线写成 `字号 × 0.8`，比浏览器 CSS 固定 line-height 的半行距基线高 3~6px。改为读取 DirectWrite 字体真实 `ascent/descent`，按 `(行高 - (ascent + descent)) / 2 + ascent` 设置基线（`native/render.rs`）；与旧截图逐行比对：页标题、组标题、行标题可见文字行位置恢复一致。
2. **设置齿轮与外观图标**：按旧 `icons.tsx` 原始 SVG 路径（含圆弧/三次贝塞尔）离线展开成坐标点，`icon_gear` 恢复 24 网格 1.8 描边齿轮，`Appearance` 恢复调色板轮廓 + 两色点（同时将 `Color` 水滴图标改为原始路径）；`native/layout.rs`。
3. **软件图标不一致（含任务栏）**：旧 Tauri 用 1024px 渐变 PNG 通过 `WM_SETICON` 设置任务栏图标，而原生窗口此前只用 exe 资源 ICO 的 32px 帧（小尺寸帧缺白色圆角底板）。新增 `native/icon.rs` 从共享 `logo.png` 按 DPI 面积缩放并生成直通 BGRA 的 32/16（DPI 缩放）HICON，同时 `WM_SETICON`（大/小）与 `SetClassLongPtrW(GCLP_HICON/HICONSM)` 设置窗口类图标；DPI 变化时重建。标题栏/左栏 logo、托盘图标（资源 ICO 16px）、exe 图标位置均已核对。
4. **窗口灰边**：`WS_THICKFRAME` + `WM_NCCALCSIZE` 后 DWM 仍会画 1px 边框（`DWMWA_VISIBLE_FRAME_BORDER_THICKNESS=1`）。创建窗口时追加 `DWMWA_BORDER_COLOR = DWMWA_COLOR_NONE`，实测窗口边缘像素恢复为界面底色，无灰线。
5. **禁用变灰效果**：旧 CSS 是对整块元素做 `opacity`（组透明度），逐元素叠 alpha 会在重叠处二次混合导致发脏或过淡。新增 `fade_over/overlay` 预混助手，按原 CSS 还原：开关、滑块、分段项（容器不变淡、仅子项 0.45）、磁贴（整块 0.45）、主题色块（0.35，含选中描边一起淡）、路径按钮（卡底/line/ink-3 + 0.5）、恢复默认按钮（0.5 整体叠页面底）、关于页更新按钮（`:disabled` 覆盖 `.btn-accent`）与标题栏更新按钮忙碌态（0.6）。
- 验证：`wb-ui` 56 项（新增图标缩放、组透明度/叠色、SVG 路径边界测试）；全 workspace 455 passed / 1 ignored；授权截图核对主页面/设置/外观/颜色页及临时禁用态；`docs/images/barwright-main.png` 更新为修复后主界面。

## 8D. v1.14.0 收尾（2026-12-15）

### 8D.1 版本号与全量测试

- 按 SemVer 2.0.0 升 **MINOR：1.13.5 → 1.14.0**（决策 44）；同步根 `Cargo.toml`、
  `crates/barwright-app/Cargo.toml`、`crates/shadebar-app/Cargo.toml`、`Cargo.lock`、
  README / docs/00 / Release notes 与单测夹具。
- `bash payload/build.sh`：产出 `payload/build/ShadeBarTap.dll`（408,576 B），依赖检查通过。
- `cargo test --release --workspace`：**455 passed / 0 failed / 1 ignored**
  （451 单元测试 + 4 doctest passed，另有 1 项 doctest ignored；`wb-ui` 56 项、`shadebar-inject` 10 项）。
- `cargo test --profile release-inject -p shadebar-inject`：**10 passed**。

### 8D.2 文档与仓库体检

- 已更新：`CHANGELOG.md`（1.14.0）、`README.md`（版本/下载名/测试数/升级口径/截图说明）、
  `docs/release-notes-v1.14.0.md`（本次 Release 文案）、`docs/00-repo-layout.md`（当前版本与运行时边界）、
  `docs/01-requirements.md`（CR-10）、`docs/adr/0002-native-rust-ui.md`（影响版本 1.14.0）、
  `PROJECT-DESIGN.md`（原生绘制对齐规则与测试表）、`docs/05-design-review.md`（补历史快照说明）、本文件。
- 已检查、无需修改：`docs/02-architecture.md`、`docs/03-recolor-mechanism.md`、`docs/04-recolor-guide.md`、
  `docs/spike-*.md`、`docs/qa-report.md`、`docs/adr/0001-*.md`、历史 `docs/release-notes-v1.13.5.md`
  及更早 Release notes（按「历史文档不改写」保留原文；其中旧版本/旧实现路径属历史记录）。
- 相对链接检查：全仓 Markdown 0 处缺失。
- 隐私检查：跟踪文件全文 grep 未发现本机用户名、`C:\Users\<真实用户>`、`G:\50_Dev`、
  GitHub Token、个人邮箱；`crates/wb-shell/src/update.rs` 仅含测试夹具假路径 `C:\Users\Me`。
  文档/截图未含本地绝对路径、账号、Token；`docs/images/barwright-main.png` 为 880×620 纯界面图。
- 仓库体检：跟踪文件 285 个（`crates/` 91、`evidence/` 76、`docs/` 63、`tools/` 24、`resources/` 11、其余根文件）；
  无 `.env`、私钥、证书、个人配置；`scratch/`、`dist/`、`target/`、`AGENTS.md`、`payload/build/ShadeBarTap.dll`
  均被 `.gitignore` 忽略，未入库。`gh auth` 为仓库账号 `Yi-One1`；公开仓库无额外私有内容。

### 8D.3 打包与 GitHub Release（已发布）

- 先把 1.13.5 的四个产物移入 `dist\历史版本\`（历史包共 80 个，全部保留），`dist\` 根目录只放 1.14.0。
- 本机 `pwsh` 7.7.0 便携版的 `Microsoft.PowerShell.Archive` 模块报签名哈希不匹配，
  `build.ps1` 生成 zip 改用 .NET `System.IO.Compression.ZipFile.CreateFromDirectory(..., includeBaseDirectory=$false)`；
  三项内容、exe 字节一致校验与门禁逻辑不变。
- 两产品 `build.ps1` 五项门禁全绿，FileVersion 1.14.0.0；shadebar verify 产物门禁也全绿：
  - 栏匠 portable zip：675,472 B；setup exe：601,451 B（exe 1,221,632 B）。
  - 随影 portable zip：668,981 B；setup exe：596,361 B（exe 1,208,832 B）。
  - 两个 zip 均固定 3 项（exe、`LICENSE.txt`、`使用说明.txt`）；解压后 `--version` 分别输出
    `栏匠 BarWright v1.14.0` / `随影 ShadeBar v1.14.0`。
- 已发布：<https://github.com/Yi-One1/BarWright/releases/tag/v1.14.0>，Release title
  `栏匠 BarWright / 随影 ShadeBar v1.14.0`，GitHub `latest` 已指向 v1.14.0。
- Release 资产 4 个（英文名副本，与本地中文名文件字节相同）；资产名、大小与 `sha256:` digest
  均已和本地核对一致：
  - `BarWright-v1.14.0-x64-portable.zip`：675,472 B，sha256 `82b860a9...5af41`
  - `BarWright-v1.14.0-x64-setup.exe`：601,451 B，sha256 `ad8bacf4...0ef2c9`
  - `ShadeBar-v1.14.0-x64-portable.zip`：668,981 B，sha256 `6031669e...5ece`
  - `ShadeBar-v1.14.0-x64-setup.exe`：596,361 B，sha256 `ef2e1355...547d`
- 未生成 `.sha256` 文件；更新器直接读 Release 资产 `digest`。

## 8E. 开关滑块统一（已验收，随 1.14.1 发布）

- 用户决定：不改 skill 第 6 项，将 BarWright 滑块改为 **15px / 内缩 4px**，与 Barline、PowerHub 及 skill 口径一致。
- 先改记录：`PROJECT-DESIGN.md` 例外表与测试表登记 40×23、滑块 15px、内缩 4px、位移 17px。
- `crates/wb-ui/src/native/layout.rs`：抽出 `SWITCH_W/H/KNOB_D/KNOB_INSET` 常量；滑块半径 8.5 → 7.5，
  关闭 / 开启中心仍为 11.5 / 28.5（位移 17px 不变），卡片行高与命中区不变。
- 新增单测 `switch_geometry_is_40x23_with_15px_knob_and_4px_inset`，锁住轨道 40×23 / 圆角 11.5、
  滑块直径 15、内缩 4、位移 17。
- 验证：`cargo test --release -p wb-ui` 57 passed；`cargo test --release --workspace`
  **456 passed / 0 failed / 1 ignored**（452 单元 + 4 doctest，另有 1 ignored）。
- 用户验收通过后按收尾流程升 1.14.1 发布（见 §8F）；README 截图未重拍，已在图注注明
  截图摄于 v1.13.5、v1.14.1 起滑块由 17px 微调为 15px（新截图需另行取得用户授权）。

## 8F. v1.14.1 收尾（2026-12-15）

### 8F.1 版本号与全量测试

- 按 SemVer 2.0.0 升 **PATCH：1.14.0 → 1.14.1**；同步根 `Cargo.toml`、两产品 `Cargo.toml`、
  `Cargo.lock`、README / docs/00 / Release notes / 单测夹具，`PROJECT-DESIGN.md` 测试数更新为 57。
- `bash payload/build.sh`：产出 `payload/build/ShadeBarTap.dll`（408,576 B），依赖检查通过。
- `cargo test --release --workspace`：**456 passed / 0 failed / 1 ignored**
  （452 单元测试 + 4 doctest passed，另有 1 项 doctest ignored；`wb-ui` 57 项、`shadebar-inject` 10 项）。
- `cargo test --profile release-inject -p shadebar-inject`：**10 passed**。

### 8F.2 文档与仓库体检

- 已更新：`CHANGELOG.md`（1.14.1）、`README.md`（版本/下载名/图注/测试数）、
  `docs/release-notes-v1.14.1.md`、`docs/00-repo-layout.md`（当前版本）、
  `docs/01-requirements.md`（CR-11）、`PROJECT-DESIGN.md`（测试数 57）、本文件。
- 已检查、无需修改：`docs/02-architecture.md`、`docs/03-recolor-mechanism.md`、`docs/04-recolor-guide.md`、
  `docs/05-design-review.md`、`docs/spike-*.md`、`docs/qa-report.md`、两份 ADR、历史 Release notes
  （按「历史文档不改写」保留原文）。
- 相对链接检查：全仓 Markdown 0 处缺失；`tools/check_release_naming.py`、`tools/check_author_name.py` 均通过。
- 隐私检查：跟踪文件未发现本机用户名、真实用户目录、Token 或个人邮箱（仅 `update.rs` 测试夹具假路径 `C:\Users\Me`）。
  仓库体检：无 `.env` / 私钥 / 证书等敏感文件；`scratch/`、`dist/`、`target/`、`AGENTS.md` 等仍被忽略未入库。

### 8F.3 打包与 GitHub Release

- 已把 1.14.0 的四个产物移入 `dist\历史版本\`（历史包共 84 个，全部保留），`dist\` 根目录只放 1.14.1。
- 两产品 `build.ps1` 五项门禁全绿，FileVersion 1.14.1.0；shadebar verify 产物门禁全绿：
  - 栏匠 portable zip：675,460 B；setup exe：602,370 B（exe 1,221,632 B）。
  - 随影 portable zip：669,076 B；setup exe：597,081 B（exe 1,208,832 B）。
  - 两个 zip 均固定 3 项（exe、`LICENSE.txt`、`使用说明.txt`）；解压后 `--version` 分别输出
    `栏匠 BarWright v1.14.1` / `随影 ShadeBar v1.14.1`。
- 待推送 tag、上传 GitHub Release 后补记资产 digest 与链接。

## 9. 交接：下一步与阻塞项

**已完成（本版）**：v1.14.1 收尾——开关滑块 15px / 内缩 4px 已验收，版本升 1.14.1，
全量测试与 release-inject 测试通过，文档与 Release notes 已更新；两产品打包门禁全绿，待 tag 与 GitHub Release。

**待本次收尾完成**

1. 打包两产品 1.14.1（`dist\` 根目录只留当前版本，1.14.0 移入 `dist\历史版本\` 且全部保留）。
2. 新建 tag `v1.14.1` 并发布 GitHub Release（4 个英文名资产，核对 digest）。
3. 清理文件（本次收尾产生的 `dist/verify/`、`dist/release-upload/` 与临时文件）先列清单，等用户确认后再删。

**未完成待办**

1. **A-04 / A-05**：开机自启的重启电脑登录复验（需用户真机操作）。
2. **1.14.x 自动更新**：发布后真机复验安装版经 `-x64-setup.exe` 升级到 1.14.1 的路径。
3. 以后每次发版仍要手工把上一版挪进 `dist\历史版本\`，`build.ps1` 只往根目录写。

**下一步**

1. 完成本次 1.14.1 打包、tag、Release 与清理确认。
2. 用户真机验收自动更新与开机自启。
3. 下一轮改动前先读本文件 §3 关键决策与 `PROJECT-DESIGN.md` 例外清单。

**阻塞项**

- 当前无。
