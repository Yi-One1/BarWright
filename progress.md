# 栏匠 / 随影 研发进度

> 最后更新：2026-12-16（v1.17.0 已通过用户验收，按 `收尾.md` 执行发布；本文件已按收尾口径整理）。
> 本文件只写「新开对话立刻要知道」的内容；逐版本历史看 `CHANGELOG.md` 与 `git log`。
> 需求基线 `docs/01-requirements.md`，架构 `docs/02-architecture.md`，改色机制 `docs/03-recolor-mechanism.md`，
> 改色说明书（大白话）`docs/04-recolor-guide.md`，界面设计记录与例外清单 `PROJECT-DESIGN.md`。

## 1. 当前状态

- 仓库：`Yi-One1/BarWright`（**公开**，MIT 协议不可变）；栏匠与随影自 1.7.0 起共用版本号、
  同一 tag、同一个 Release。
- 版本：**1.17.0**（MINOR：图标区起点新增「跟随系统」并设为默认、三项目统一滑块标准、
  系统通知绑定产品 AUMID 与白底图标、托盘菜单改名与关于页三行对齐）。
  **2026-12-16 已通过用户验收，按 `收尾.md` 执行发布**：tag `v1.17.0`，Release 文案写在
  GitHub Release 与 `CHANGELOG.md`（不生成 `docs/release-notes-v1.17.0.md`，不生成 SHA256 文件）。
  上一个已发布版本是 1.16.0；1.14.x 原生窗口试验版已撤回。
- 测试基线（2026-12-16 实测）：
  - `cargo test --release --workspace` = **446 passed / 0 failed / 1 ignored**
  - `cargo test --profile release-inject -p shadebar-inject` = **10 passed**
  - `npm test`（`crates/wb-ui/ui`）= **51 passed / 7 个文件**（字号、排版预算、几何、颜色、光标、主题观感、初始视图七份契约）
  - `python tools/check_author_name.py`、`python tools/check_release_naming.py` = 通过
- 本版内容（1.17.0，四组提交均已过验收）：
  - **组 1 界面小修**（`ceff3b4`）：两产品托盘右键菜单第一项「主窗口」→「主界面」；关于页
    「仓库与许可」三行（标签 / 链接或值 / 右侧按钮）垂直居中对齐。
  - **组 2 滑块统一标准**（`5d9910f`，仅改栏匠并更新用户级 skill；Barline / PowerHub 待用户另开对话改）：
    滑轨 120×20 px、滑轨与数值间距 6 px、数值列 44 px 右对齐 `tabular-nums` Text 14/20、
    控件块 170 px；颜色行透明度滑块不再压窄。**测试 49 → 51**。
  - **组 3 图标区起点「跟随系统」**（`69257ab`）：选项三态 `follow`（默认、第一项）/ `left` / `center`；
    schema 2 隐藏迁移标记把旧 `left` 一次性迁到 `follow`、`center` 保留；每拍读 `TaskbarAl`
    实时跟随任务栏对齐。**Rust 测试 438 → 443**。
  - **组 4 系统通知图标**（`376ae87`）：`wb-shell::notify_identity` 显式 AUMID + 数据目录稳定
    `notification-icon.png` + `HKCU\Software\Classes\AppUserModelId\<app_id>` 的 `DisplayName`/`IconUri`；
    气泡图标改用 exe 自身 `1 ICON`（`NIIF_USER | NIIF_LARGE_ICON`）；卸载脚本清理。**Rust 443 → 446**。
  - 发布提交：版本号升 1.17.0（根 `Cargo.toml` / 两个产品 `Cargo.toml` / `Cargo.lock`）与文档收尾。
- 上一版 1.16.0：配置层升级为结构化 schema 2（两产品共用 `wb-settings`）、关闭窗口即销毁 WebView2
  并重开还原页面与窗口几何；细节见 `CHANGELOG.md`。
- 门禁：`build.ps1 -Product shadebar|barwright` 各五项全绿（**2026-12-16 两产品 1.17.0 实跑**；随影
  正式 + verify 均通过，栏匠正式通过；随影正式 3792.5 KB、栏匠正式 3803 KB）；
  `payload/build.sh` 编译通过。
- 下一步（1.17.0 之后）：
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

### 2.1 v1.17.0：图标区起点跟随系统 + 滑块统一标准 + 通知图标 + 界面小修（已验收，收尾中）

- **组 1 界面小修**：两产品托盘菜单第一项「主窗口」→「主界面」（文案常量 + 单测）；
  关于页「仓库与许可」`.about-list` 改 `align-items: center`，去掉 `.about-link` 的
  `align-self: center` 特例，三行左中右垂直居中；`geometry.test.ts` 新增 1 项。
- **组 2 三项目统一滑块标准**（仅改栏匠；Barline / PowerHub 不改，由用户另开对话处理）：
  原生 range + accent-color、高 20 px、滑轨 120 px、滑轨与数值间距 6 px（4 网格唯一登记例外）、
  数值列 44 px 右对齐 tabular-nums Text 14/20、控件块 170 px；颜色行透明度滑块同规格不压窄；
  720 px 窗口下颜色行标签仍剩 ≥ 120 px 预算。`PROJECT-DESIGN.md` 与用户级 skill
  `win11-desktop-ui-standards`（§0.1 / §4 / §6 / 验收清单第 4 条）同步更新。
- **组 3 图标区起点「跟随系统」**：设置模型新增 `follow`（默认、第一项）；槽值 0=left / 1=center / 2=follow
  不变；schema 2 隐藏标记 `region-anchor-follow-migrated` 保证旧 `left` 只迁一次、`center` 保留、
  用户手动选回 `left` 后不被覆盖；schema 1 迁移同样把旧 `left` 迁到 `follow`；
  `IconsAnchor::Follow` 每拍读 `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\TaskbarAl`
  （0 → Left；其余/缺失/失败 → Center），不挂监听线程，下一拍即跟随。
- **组 4 系统通知图标**：确认仓库只有白底图标（`resources/barwright.ico` / `barwright-icon.png`）；
  通知左上角深底三彩卡是 Windows 对未显式 AUMID 的托盘气泡生成的 `NotifyIconGeneratedAumid_*`
  临时身份图标在快照缺失时对白底图标取反色兜底。修复见决策 43。

### 2.2 v1.16.0：配置层 schema 2 + 关窗销毁 WebView2（已发布）

- 新增 `crates/wb-settings`：`Settings { color, endpoints, appearance, app, taskbar }`，两产品共用
  一份结构、serde、默认值、`to_runtime_cfg()` 与 `load`/`save`；旧数组只读迁移后只写 schema 2，
  损坏文件改名 `.bak` 用默认值启动；`wb-shell::config_store` 只留旧格式只读解析与数据目录路径。
- 关闭窗口即销毁 WebView2 进程释放内存，Tauri 事件循环常驻、下次打开在原线程重建；
  恢复上次页面 + 所在节 + 窗口大小/位置/最大化，重启默认主界面；窗口隐藏态建出、前端首次
  读到模型再显示（5 秒兜底）；销毁后延迟 1 秒 `SetProcessWorkingSetSize(-1, -1)` 回收工作集。
- 验收修复：最大化记忆在 `destroy_webview` 统一快照、隐藏态先 `maximize()` 再 `show()`；
  随影「恢复默认设置」补齐颜色槽位 54 项。

### 2.3 更早里程碑（摘要，细节见 `CHANGELOG.md`）

- **1.13.x**：资产命名收敛为短横线 + 带架构；字体族三档修正；前端契约测试建立；
  发布资产英文名规则；自动更新改读 Release `digest`；图标区宽度默认 33% 带迁移标记。
- **1.9–1.12**：托盘左键单击/双击独立设置、记住上次界面、窗口层恢复 Tauri 2 + WebView2、
  注入载荷改 Rust cdylib；悬停优先于选中、主题磁贴、日志启动时轮转、崩溃留证。
- **1.0–1.8**：随影单产品 → 双产品 workspace；统一版本号（1.7.0 起）；单实例激活、外观页重做。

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
    Consolas → `Microsoft YaHei UI`）；滑轨右侧数值读数是普通 UI 文字，走 Text 档
    14/20 + `tabular-nums`（2026-12-16 滑块统一标准由 Small 12/16 调为 Text 14/20），
    不换等宽字体。数字靠 tabular-nums 保持等宽、不随取值跳。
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
41. **三项目统一滑块标准**（2026-12-16 用户裁定，栏匠 / Barline / PowerHub 共用）：原生
    `<input type="range">` + `accent-color`，高 20 px、滑轨固定宽 120 px、滑轨与右侧数值间距 **6 px**
    （4 网格唯一登记例外，同 `PROJECT-DESIGN.md` 例外清单）、数值列定宽 44 px 右对齐
    `tabular-nums` Text 14/20、控件块 170 px（`.row-ctl` 最小宽同步 170 px）；颜色行透明度滑块
    同规格不压窄。改动必须同步 `PROJECT-DESIGN.md` 与用户级 skill `win11-desktop-ui-standards`
    （正文与 `references/acceptance-checklist.md`）。
42. **图标区起点默认「跟随系统」并实时跟随任务栏对齐**：选项三态 `follow`（默认、排第一）/ `left` / `center`，
    存储槽值保持 0=左、1=中、2=跟随；schema 2 用隐藏迁移标记 `region-anchor-follow-migrated`
    将旧配置里的 `left` 一次性迁到 `follow`、`center` 保留，用户之后手动选回 `left` 带标记落盘
    不再被覆盖；schema 1 迁移同样把旧 `left` 迁到 `follow`。`IconsAnchor::Follow` 每次
    `icons_span` 读 `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\TaskbarAl`
    （DWORD：0 → Left；其余 / 缺失 / 读取失败 → Center），不挂监听线程，下一拍即跟上。
43. **系统通知归属身份用显式 AUMID + 稳定图标路径**：`wb-shell::notify_identity::register(app_id, full_name)`
    在 `storage::prepare()` 后调用——`SetCurrentProcessExplicitAppUserModelID`；把内嵌
    `resources/barwright-icon.png` 写到数据目录 `notification-icon.png`；写
    `HKCU\Software\Classes\AppUserModelId\<app_id>` 的 `DisplayName` + `IconUri`。托盘气泡用
    `NIIF_USER | NIIF_LARGE_ICON` + exe 的 `1 ICON`（取不到退回 `NIIF_INFO`），不再显示系统蓝色信息圈；
    卸载脚本删除 `notification-icon.png`、`AppUserModelId\<app_id>` 与对应通知设置项。
    仓库没有黑底图标，深底图标是系统对未声明 AUMID 的托盘气泡自动生成身份图标时的反色兜底。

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
- **自动更新**：链路已于 2026-12-12 由用户真机验收通过，不再是悬案；细节见 §4.2。

### 4.2 待验证

- ~~自动更新全程~~ **已验收（2026-12-12，用户真机手动验证）**：下载 → 校验 digest →
  静默安装 → 拉起新版，走的是 1.13.3 的短横线资产名匹配，结果正常。以后动更新器
  （`wb-shell/src/update.rs`）要重跑这一趟。
- **1.17.0 发布后复验**：1.16.0 安装版认 `-x64-setup.exe` 自动更新到 1.17.0 的路径（本轮发版后待真机复验）；
  已安装 1.17.0 后双击第二实例触发通知，确认通知左上角归属图标 / 名称与正文图标都显示白底产品图标。
- A-04 / A-05（开机自启改 HKCU `Run` 项）：代码已实现（`ShadeBar` / `BarWright` 两个值名，
  命令带 `--autostart`）。2026-12-15 本机核对：`BarWright` 值存在且带 `--autostart`；`ShadeBar`
  当前未写入（其自启开关需在验收时单独开启验证）。**重启电脑登录后的 30 s 内出现托盘图标与
  UAC=0 仍待用户真机复验**（不要在自动化流程里替用户重启）。
- A-27 崩溃恢复：已对齐并关闭（2026-12-15，CR-09）。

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
- **迁移会覆盖用户手调值**：默认 50 → 33 时无条件迁移会改掉真机上手调的 30%（决策 27）；
  图标区起点旧 `left` → `follow` 同样必须带一次性标记。
- **WebView2 宿主问题无法用浏览器渲染复现**：无头 Edge 能验布局，验不了窗口白屏 / 注入时机 / DPI。
- **托盘气泡没有显式 AUMID 时**：Windows 11 会生成 `NotifyIconGeneratedAumid_*` 临时身份，
  快照在 `%TEMP%` 不稳定、失败时退回白底图标的 RGB 反色（截图里的深底三彩卡）；必须
  `SetCurrentProcessExplicitAppUserModelID` + 注册 `HKCU\Software\Classes\AppUserModelId\<app_id>`
  并把图标放数据目录稳定路径（决策 43）。仓库没有黑底图标。
- **任务栏对齐注册表**：`HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\TaskbarAl`
  DWORD，`0` = 左对齐，`1` = 居中；缺值 / 读失败按居中兜底；每次采样直读，不缓存。
- **滑块 6 px 是 4 网格唯一例外**：改滑块尺寸要同时改 `PROJECT-DESIGN.md`、前端三份契约测试
  与用户级 skill `win11-desktop-ui-standards`（正文 + 验收清单），三处缺一不可。
- **公开仓库的截图先遮账户信息**：`docs/spikes/ref-settings.png` 曾带 Windows 账户名、
  头像与 QQ 邮箱，2026-12-14 已删除、结论改成文字；以后桌面 / 设置 / 资源管理器截图
  入仓前先裁掉或遮住账户区。

## 6. 常用命令

```powershell
# 载荷（Rust cdylib，静态 CRT）
& "C:\Program Files\Git\bin\bash.exe" payload/build.sh

# 全量测试（cargo 不在 PATH 时先把本机 cargo\bin 加进 PATH）
cargo test --release --workspace
cargo test --profile release-inject -p shadebar-inject
cd crates\wb-ui\ui; npm test        # 前端契约测试（51 项 / 7 文件）

# 前端（改完必须重建，dist 进仓库）
cd crates\wb-ui\ui; npm run build

# 静态自检
python tools/check_author_name.py
python tools/check_release_naming.py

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
| `CHANGELOG.md` | 版本变更历史（当前 1.17.0） |
| `PROJECT-DESIGN.md` | **设计记录**：设计系统基准、官方入口与核对日期、例外清单、圆角比例表 |
| `docs/00-repo-layout.md` | 目录结构、构建命令、版本号来源 |
| `docs/01-requirements.md` | 需求基线（含已实现/未实现、历次裁定） |
| `docs/02-architecture.md` | 架构与模块职责（历史文档，不改写） |
| `docs/03-recolor-mechanism.md` | 改色机制与真机实测数据（技术向取证） |
| `docs/04-recolor-guide.md` | **改色说明书（大白话）**：每个区域改什么、怎么判深浅、出问题怎么查 |
| `docs/05-design-review.md` | 界面设计评审（对照 Windows 官方基准，2026-12-12） |
| `docs/release-notes-v1.15.0.md` 及更早 | 历史 Release 文案（只读，不改写；1.16.0 起 Release 文案写在 GitHub Release 与 `CHANGELOG.md`，不再落 docs 文件） |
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

## 8. 交接：下一步与阻塞项

**已完成（本版）**：v1.17.0 四组功能（菜单改名 + 关于页对齐、三项目统一滑块标准、图标区起点
跟随系统、系统通知归属图标）已通过用户验收；版本号升 1.17.0、全量测试、文档整理与隐私检查、
两产品打包门禁与 GitHub Release 按 `收尾.md` 推进（清理清单只列不删，等用户确认）。

**未完成待办**：
- A-04 / A-05 开机自启的**重启电脑登录复验**（代码与本机注册表项已核对）。
- 发布后真机复验 1.16.0 安装版自动更新到 1.17.0 的路径，以及 1.17.0 安装版通知图标
  （左上角白底图标 / 产品名、正文白底图标）。
- 收尾清理清单已交给用户确认（只列不删；保留 `target\`、`payload\build\`、
  `crates\wb-ui\ui\node_modules\`、`dist\` 当前 1.17.0 四个包与 `dist\历史版本\` 全部包）。

**下一步**

1. 以后每次发版都要手工把上一版四个包挪进 `dist\历史版本\`，`build.ps1` 只往根目录写。
2. 候选功能：Win10 兼容性验证、多显示器支持。
3. Barline / PowerHub 的滑块标准由用户另开对话单独修改（新标准已写入用户级 skill）。

**阻塞项**

- 当前无。此前本机 WebView2 白屏（§4.3）已于 2026-12-15 复检恢复正常。