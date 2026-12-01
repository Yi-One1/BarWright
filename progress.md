# 栏匠 BarWright · 项目进展快照

> **最后更新**：2026-12-01（收尾完成：升版、出包、发版）
> 提交链只保留主线：阶段一 → 窗口换代 A–E → G1–G5 → 收尾。逐条历史用
> `git log --oneline` 查看；本文件 §2 保留每组的关键结论。
> **本地与远程**：收尾提交推送后 `main` 与 `origin/main` 一致；发版 tag 见 §1。
> 工作区干净；`stash` 为空。
> **用途**：跨对话续接。新对话看不到聊天记录，本文件是唯一状态依据。
>
> **状态一句话**：仓库含两个产品——随影 ShadeBar 与栏匠 BarWright，**自 v1.7.0 起共用
> 同一个版本号、同一个 tag 与同一个 Release**（8 个资产：各产品便携版 + 安装版 + 两个
> `.sha256`）。
> 两个产品共用 `crates/wb-ui` 的同一套窗口与设置项，代码只有一份。
> **窗口换代八组（A / A2 / 四条修正 / B1a / S1 / B1b / B2 / C）与 D、G1–G5 全部已验收**；
> G5 的 403 回退与关于页按钮修正见 §2.32，收尾见 §2.33，版本统一见 §2.34。
> 栏匠现在功能页两节（任务栏图标 / 颜色自适应），设置页三节（通用 / 外观 / 关于）。
> 随影现在与栏匠共用 `crates/wb-ui`，只有一个两页窗口；旧窗口已物理删除，
> 共用代码只保留一份，所以"修改要同步到另一个产品"这个动作从结构上不存在。
>
> **最重要的一句话**：栏匠第一个功能（任务栏图标合并 + 隐藏标签）**已实现并实机验收**——
> 合并走系统原生设置（`TaskbarGlomLevel=0` 始终合并 / `2` 从不合并 + `TraySettings` 广播），
> 隐藏标签**已并入着色载荷 `ShadeBarTap.dll`**，走 IPC `reserved[3]` 写 XAML
> `LabelControl.Visibility=Collapsed`，**不需要二进制补丁或 hook**。
> 关键前提：同一 explorer 只能有一个 XAML 实时消费者，所以隐藏标签不能再起独立载荷
> （根因见 §2.17；§2.10 的 `GlomTap` 是当时的实现，保留作历史）。

---

## 0. 新对话先做这几件事

1. `git log -5 --oneline` —— 顶部应为收尾提交（文档 + 版本 + 发版）。历史全貌用
   `git log --oneline`；每组结论见 §2。`git tag --list` 应含 `v1.7.0`（两产品共用）。
2. `git status` 应干净；`git stash list` 应为空；本地与 `origin/main` 一致。
   `cargo test --release --workspace` 应全绿：**379 passed / 0 failed / 1 ignored**
   （shadebar-app 82 + wb-core 108 + wb-shell 54 + wb-recolor 25 + wb-glom 15 + wb-ui 36 +
   barwright-app 55 + doc 3 + 集成 1）。`cargo clippy --workspace --all-targets` 应 0 error。
   **先读 §2.34（版本统一）与 §4.3（剩余待办）。**
3. 读 `docs/00-repo-layout.md` —— 目录、依赖方向、判据的唯一定义。**改代码前先读它**。
4. 读 `evidence/stage1-qa.md` —— 阶段一的验收与两轮复验全过程，含被否掉的结论。
5. 读 `CONTEXT.md` —— 术语表：**节 / 组 / 子标题 / 行**的定义；卡片上方是子标题、
   **不再有小字说明**（§2.19 已把 `Group.note` 能力删除）。
6. 读 `docs/03-recolor-mechanism.md`、`evidence/INVESTIGATION-STATUS.md` —— 随影注入机制的
   既有踩坑，任何新功能都要绕开这些坑。
7. 读 `docs/spike-glom-feasibility.md` —— 栏匠首个功能的调研结论与实测证据（§4.1）。
   **不要重新调研、不要重新发明 hook 方案。**

> **验收闸门**：用户要求每组实机验收，说「没问题」后才更新文档并进入下一组。
> 汇报必须带任务清单与进度；发现问题先说清根因，再给方案。

---

## 1. 当前版本、产物与远程

| 项 | 值 |
|---|---|
| 家族品牌 | 栏匠 BarWright（`wright` = 匠，与中文「木匠·铁匠·栏匠」同一构词法；中英文各自用本地后缀） |
| 家族版本 | **1.7.0**：随影与栏匠同号（各自 `[package] version`），同一个 tag、同一个 Release |
| 升版规则 | 任一产品有变更，两产品一起按最高影响级别升版（SemVer 2.0.0）；栏匠 0.x 时期例外已结束 |
| 内部库版本 | workspace `[workspace.package] version = 1.7.0`，随家族版本同步；只管内部 crate |
| GitHub 仓库 | `Yi-One1/BarWright`（原名 `Yi-One1/ShadeBar`，2026-11-30 改名，旧地址自动跳转，历史 Release 与下载链接全部保留） |
| 远程 | `git@github.com:Yi-One1/BarWright.git`（SSH 可用；HTTPS 在本机报 `Empty reply from server`） |
| 最新发布 | `v1.7.0`（两产品共用）：随影 `3661312 B` + `_setup` `1462496 B`，栏匠 `3671040 B` + `_setup` `1464981 B`；共 8 个资产（含 4 个 `.sha256`）。GitHub 上资产名不含中文（`ShadeBar_v1.7.0_setup.exe` 等） |
| 历史发布 | 随影 v1.3.0 ~ v1.6.0、栏匠 `barwright-v0.4.0` 全部完好；栏匠 0.1.0 ~ 0.3.0 从未发布，只在 `dist/` 存档 |
| 本机任务栏 | **0 始终合并**（2026-12-01 实测：`TaskbarGlomLevel=0`；`config=[1,1]` 但进程未运行，系统停在上次退出还原后的状态）。副屏 `MMTaskbarGlomLevel=0` 未处理（见 §4.3） |
| 载荷文件名 | `ShadeBarTap_v<产品版本>_<内容指纹>.dll`（版本取产品 crate 的 `CARGO_PKG_VERSION`；旧说法"载荷独立发版、不随 exe 版本走"与代码不符，已订正） |
| 门禁 | **两个产品都是五项全绿**（体积 / 无 VC++ 运行时 / 版本资源 / 清单 PerMonitorV2+asInvoker / 图标）。随影 **3575.5 KB（3661312 B）**、栏匠 **3585 KB（3671040 B）**（换 WebView2 之前分别约 687 KB / 526 KB）。两者硬上限都是 4096 KB；随影的 400 KB 软目标自 C 组起只作提示——WebView2 结构下不可能满足 |
| 随影窗口 | C 组起与栏匠共用 `crates/wb-ui`（Tauri 2 + React），单窗口两页：功能页「颜色自适应」+ 设置页「通用 / 外观 / 关于」。旧 `ui/`、`render.rs`、`window.rs` 已物理删除；诊断页、实时预览、诊断包导出、配置导入导出全部移除。图标与栏匠统一为 `resources/barwright.ico` |

`dist/` 是**已发布件存档，不是构建输出**：同名文件即已发布件，`build.ps1` 遇到同名目标**不覆盖**，
新构建另存为 `<产物名>.new.exe`。`dist/verify/`、`dist/compare/` 是对照产物，每次覆盖。
版本规则：严格 SemVer 2.0.0，修 bug = PATCH，新功能 = MINOR。

---

## 2. 已完成事项

### 2.1 命名与产品边界（已拍板，勿再改名）

- **栏匠 BarWright** = 家族/套件品牌；**随影 ShadeBar** = 旗下独立产品兼功能模块名。
  关系同 `Office / Word`、`Sysinternals / Process Explorer`。
- 随影**仍可单独下载、单独发版、单独写 README**，用户不会被迫装栏匠。
- 旧名失效的结构性原因：README 首句把整个产品定义为「文字与图标自适应着色工具」，
  而新功能是**行为改造**（不合并 + 隐藏标签），两者没有共同语义落点——不是"不够准"，是名称不成立。

### 2.2 阶段一骨架（2026-11-30，已发布）

按"先落地地基、不碰功能逻辑"的原则完成：

| 提交 | 内容 |
|---|---|
| `16dc4fb` | `shadebar-core` → `wb-core`；新增 `identity`（产品身份）、`feature`（功能契约）；新增 `wb-glom` 空壳、`barwright-app` CLI；版本分离；`build.ps1 -Product` |
| `31dc0ae` | 修三红：dist 覆盖策略、版本号来源、文档过期；随影 1.5.5 → 1.5.6（PATCH） |
| `c483077` | clippy `approx_constant` 归零；`Feature` 契约补 `settings()` |
| `6da983d` | 设置页标题跟随产品身份；随影启动显式绑定自己的身份 |
| `d46d858` | 诊断包测试路径去掉产品名，让判据保持 0 命中 |
| `aead4d1` 等 | 布局文档、验收报告入库（共 10 次提交，已全部推送） |

具体落地：

- `crates/wb-core` —— 纯逻辑 + `identity` + `feature`。产品身份（互斥体、数据目录、激活管道、
  日志前缀、app_id、产品全名）由各自的 bin 注入；未 init 时默认随影，保证旧调用点行为不变。
- `crates/wb-glom` —— 栏匠第一个功能位。`id="glom"`、`display_name="不合并与隐藏标签"`、
  `availability` 按内部版本 ≥ 22631（Win11 23H2）判定、`settings()` 返回 `&[]`；
  `unmerge` 模块管注册表读写与原值还原，`labels` 模块管状态文件、载荷探测与注入。
- `crates/barwright-app` —— 0.2.0 托盘常驻骨架：`--version` / `--status` / `--help`，无设置页。
- `Feature` 契约：`id()` / `display_name()` / `availability()` / `settings()`，
  `SettingSpec { key, label_zh, label_en }`；**契约里不许出现 UI/窗口/Config 类型**。
- 两个产品运行时资源隔离：
  随影 `Local\ShadeBar.SingleInstance` / `%LOCALAPPDATA%\ShadeBar\` / `\\.\pipe\ShadeBar.activate`；
  栏匠 `Local\BarWright.SingleInstance` / `%LOCALAPPDATA%\BarWright\` / `\\.\pipe\BarWright.activate`。
  有单测 `status_of_two_products_share_no_runtime_resource` 机械守住。
- 随影用户可见行为**逐字节未变**：`payload/` 零改动；身份六串一字未改；`config.rs` 仍落
  `%LOCALAPPDATA%\ShadeBar\`；设置页标题改前改后同为 `随影 ShadeBar — 设置`（26 B，U+2014 EM DASH）。

### 2.3 验收（两轮，结论已收敛）

- 第一轮 **No-Go**：本地 dist 副本被覆盖、验收判据永远不可能成立、`--version` 取错来源。
- 整改后第二轮 **四项全通过**，报告在 `evidence/stage1-qa.md`（原 No-Go 记录一字未删）。
- 最终：测试 **258 passed / 0 failed / 1 ignored**；clippy **0 error**；
  标识符外溢判据产品名 **0** 行、功能名 **0** 行；工作树干净、本地与 `origin/main` 零差距。
- 反证过的关键点：把 `wb-core` 版本临时改成 `9.9.9` 重编，随影仍报 1.5.6、栏匠仍报 0.1.0
  → 产品版本与家族库版本**确已解耦**。
- √2 常量替换（`1.414_213_6` → `std::f32::consts::SQRT_2`）：旧字面量比最近值大 1 ULP，
  但两条阈值经 f32 舍入后**逐位相同**（14.585786819458008 / 17.414213180541992），
  256 像素穷举差异 0。新测试经变异（常量改 2.0 / 0.5）验证过会真实失败，不是恒真测试。

### 2.4 随影 v1.5.5 及更早（历史，保留结论）

- **v1.5.5**：冷开机事件流被 TranslucentTB 独占——新线程 + 新连接名重连夺回，
  真冷开机验收通过（22:29:27 首连 → 22:29:31 TTB 启动 → 22:29:34 自动重连 → 之后新程序指示条为白）。
- **v1.5.4**：托盘箭头写 `Foreground`（后经用户澄清箭头一直是白的；"改画刷 Color"尝试已回滚，属误报修复）。
- **v1.5.3**：宿主重复注入拿到失效连接——注入前读载荷活跃计数，存活则跳过。
- **v1.5.2**：第二次 `Advise` 必返 `E_UNEXPECTED`——删除重放，只订阅一次。
- **v1.5.1**：冷启动预热 + 重放方案，已被 v1.5.2 证伪并移除。
- 其它已闭环：shutdown=1 卡死、测试污染、HitTest 探针（否决）、证据归档。

### 2.5 文档与元数据订正（2026-12-01，本地提交 `20a319c`）

- **README 六处过期**：最新版本改为已发布的 v1.5.6、下载链接改 `BarWright` 仓库、
  体积改 703488 B、`--version` 与载荷文件名示例改 v1.5.6、版本来源改为产品 crate
  （workspace 版本只管内部库）。
- **根 `Cargo.toml`**：注释里的产品版本 1.5.5 → 1.5.6；`repository` 改
  `https://github.com/Yi-One1/BarWright`。
- **`crates/shadebar-app/build.rs`**：`SB_ORIGINAL_FILENAME` 去掉多余下划线；
  重建后实测 `OriginalFilename = 随影ShadeBar_v1.5.6.exe`，与 dist 产物名一致。
- 验证：`cargo test --release --workspace` 258 passed / 0 failed / 1 ignored。
- 版本判定：不升版本（仅文档与元数据，未发版；下次发版按 PATCH 处理）。
- **未推送**：按用户规则，本地提交，全部任务完成后再统一推送。

### 2.6 阶段二 G1：配置 schema 版本字段（2026-12-01，本地提交 `9da6ab4`）

- `config.json` 落盘形态由 `{"version":N,"values":[...]}` 改为
  **`{"schema":1,"version":N,"values":[...]}`**。`schema` 是落盘格式版本，
  `version` 仍是热重载计数，两者不可混用。
- 读取：无 `schema` 字段一律按 1 读（v1.5.5/1.5.6 的存量文件）；
  `schema` 为 0、高于当前版本或非整数按损坏处理，走既有 `.bak` 兜底，不猜测未来格式。
- 降级安全：`"values"` 标记与 49 项顺序一字节未动，v1.5.6 老解析器仍能读新文件
  （有专门测试模拟老解析器）。
- 新增 4 条测试：显式声明 / 旧文件读回 / 老解析器可读 / 未知 schema 拒绝。
- 验证：262 passed / 0 failed / 1 ignored；clippy 0 error。
- 版本判定：不升版本（内部格式演进、未发版、无用户可见行为变化；下次发版按 PATCH 处理）。

### 2.7 阶段二 G3：托盘与单实例机制迁入壳（2026-12-01，本地提交 `a653684`）

- 新增 `wb_shell::tray`：托盘挂载/更新、16×16 BGRA 像素生成 HICON、右键菜单弹出、
  `Shell_NotifyIcon` 短路策略、单击/双击判别。**提示文案、图标像素、菜单项全部由调用方
  传入**，壳里没有产品名与功能名。
- 新增 `wb_shell::single_instance`：互斥体守卫、`FindWindowW + PostMessageW` 激活、
  `post_to_main`。互斥体名与窗口类名由调用方传入，两产品共用实现而互不串扰。
- `shadebar-app` 改为薄委托：`ipc_server.rs` 只留窗口类名与 3 个 WM_APP 消息号；
  `tray.rs` 只留 A·对分像素几何、菜单 ID/双语/版本后缀与左键动作；
  `window.rs` / `app.rs` / `main.rs` 的调用点**一行未改**。
- 可见行为不变。唯一非逐次等价：外观缓存键由 `(show_dot, degraded, lang)` 收敛为
  **tip 文案**，语言变化但文案不变（非降级态）时少发一次 `NIM_MODIFY`——图标像素本就恒定。
- 验证：275 passed / 0 failed / 1 ignored；clippy 0 error；标识符外溢产品名 0 行、功能名 0 行。
- 版本判定：不升版本（内部重构、无用户可见行为变化；下次发版按 PATCH 处理）。

### 2.8 阶段二 G4：着色抽成 `wb-recolor`（2026-12-01，本地提交 `dbfa488`）

- 新增 `crates/wb-recolor`：`recolor/` 本体整体搬入（IPC 布局、颜色计划、判定器、
  分区采样、载荷注入、服务线程）。依赖只有 `wb-core` + `windows`，**不依赖 `wb-shell`**。
- 产品耦合留在装配层 `shadebar-app/src/recolor.rs`：内嵌载荷字节与文件名
  （`ShadeBarTap_v<产品版本>_<内容指纹>.dll`）、`Config → RuntimeCfg` 换算
  （S-10~S-60、分区开关与元素掩码）。`app.rs` 的启停与热更新调用点改走这一层。
- 功能 crate 需要的日志、诊断快照、1 Hz 唤醒改由 `wb_recolor::Hooks` 回调注入；
  诊断写入仍落在 `DiagView`，对比度仍用 `contrast_ratio(rep, decision)` 计算，数值路径不变。
- `engine/screen.rs` 的 `GdiScreenSource` 随采样迁入 `wb-recolor`（判为着色专用）；
  `shadebar-app` 侧保留同名 re-export，`EngineSession` 与 `--verify` 取证档零改动。
- 新增 `wb_shell::logging`：统一 `[pid=.. HH:MM:SS.mmm] <tag>: line` 追加写；
  `config::note()` 改成一行委托，日志文件仍是 `shadebar.log`、正文标签仍是 `config`，
  输出逐字节不变。`local_stamp` 的单测随实现搬到壳（总数不变）。
- 新增 `wb_shell::payload::ensure_embedded`：内嵌字节落产品数据目录 + 覆盖写失败时
  “同名同内容复用”。载荷文件名、数据目录（身份 `ShadeBar`）与失败分支一字未改。
  远端注入原语（`OpenProcess`/`CreateRemoteThread`）留在 `wb-recolor`：它是着色自身协议，
  功能 crate 不能反向依赖壳，因此没有搬进壳。
- 依赖树：`cargo tree -p wb-recolor` 与 `-p wb-shell` 均只有 `wb-core` + `windows`。
- 验证：275 passed / 0 failed / 1 ignored（shadebar 124 + wb-core 106 + wb-shell 22 +
  wb-recolor 10 + wb-glom 5 + barwright 5 + doc 3）；clippy 0 error；标识符外溢 0 命中。
- 版本判定：不升版本（内部结构搬迁、未发版、无用户可见行为变化；下次发版按 PATCH 处理）。

### 2.9 阶段二 G5a：栏匠接壳常驻托盘（2026-12-01，本地提交 `5299150`）

- 新增 `wb_shell::host`：注册隐藏宿主窗口 + 消息循环，把 `WM_COMMAND`、托盘回调、
  激活、`TaskbarCreated` 翻译成 `HostMessage`；处理函数 panic 在 FFI 边界被捕获并转成退出。
  壳里仍无产品名与功能名，窗口类名由装配点传入。
- `barwright-app`：单实例互斥体 → 二次启动 `activate_existing` 后立即退出；托盘右键菜单为
  「不合并任务栏按钮」/「隐藏任务栏标签」/「退出」，功能不可用时前两项灰显
  （灰显项不产生 `WM_COMMAND`，避免"点了没反应"）。
- 配置走 `wb_shell::config_store`（`%LOCALAPPDATA%\BarWright\config.json`，位置数组两项：
  `unmerge` / `hide_labels`，**默认全关**；损坏回退默认并留 `.json.bak`）；
  日志走 `wb_shell::logging`（`barwright-runtime.log`）。
- 托盘图标 16×16 BGRA 现场生成（三根竖条），不引图像库；explorer 重启按 `TaskbarCreated`
  重挂；任何交互都会顺带自检一次托盘，启动时挂载失败可在下次交互恢复。
- **不做设置页**（用户决定：与随影统一重做）；`--version` / `--status` / `--help` 保留。
- 未在本机常驻启动（避免在用户机器上留下托盘图标与进程），运行时行为仅经单测与
  `--status`/`--version` 实跑覆盖。
- 依赖树：`cargo tree -p wb-shell` 仍只有 `wb-core` + `windows`；`-p barwright-app` 不含
  `shadebar-app`，`-p shadebar-app` 不含 `wb-glom`。
- 验证：287 passed / 0 failed / 1 ignored（shadebar 124 + wb-core 106 + wb-shell 26 +
  wb-recolor 10 + wb-glom 5 + barwright 13 + doc 3）；clippy 改动包 0 warning；
  标识符外溢产品名 0、功能名 0。
- 版本判定：`barwright-app 0.1.0 → 0.2.0`（MINOR：向下兼容的新功能——双击常驻托盘 +
  单实例激活；CLI 参数与身份资源名不变）。

### 2.10 阶段二 G5b：两个开关接实功能（2026-12-01，本地提交 `9b8f646`，实机修复 `be20cc8`）

- **不合并**：写 `HKCU\...\Explorer\Advanced\TaskbarGlomLevel=2`，随后向所有顶层窗口广播
  `WM_SETTINGCHANGE`（`"TraySettings"`，`SMTO_ABORTIFHUNG`，2 s）即时生效；只写不广播无效。
  首次启用把系统原值（含"值不存在"）记到 `%LOCALAPPDATA%\BarWright\glom-unmerge.state`，
  关闭时精确写回并删除记录。**退出托盘也还原**（2026-12-01 裁定，见 §2.12）；
  此前"退出托盘不还原"的写法已作废。
- **隐藏标签**：独立载荷 `payload/GlomTap.cpp` → `GlomTap.dll`（静态 CRT，约 190 KB，导出
  `DllGetClassObject` / `DllCanUnloadNow`），构建期用 FNV-1a 指纹命名并由 `barwright-app`
  内嵌释放；注入 explorer 后连 XAML 诊断，把 `TextBlock "LabelControl"` 的 `Visibility`
  写成 `Collapsed`，关闭时写回 `Visible`。
- **控制通道**：`%LOCALAPPDATA%\BarWright\labels.state`（`hide` / `show`，原子替换写）；
  载荷每 500 ms 轮询；隐藏期间每 2 s 重写一次 `Visibility`（防任务栏视觉状态刷回）。
- **防重复注入**：载荷 `DllMain` 创建命名互斥体 `Local\BarWright.GlomTap.Loaded.v1`，
  宿主注入前探测，已驻留不再注入。互斥体带协议版本；通道语义变了才升级版本。
- **可用性**：内部版本 ≥ 22631（Win11 23H2）才可用；读不到版本按不可用处理并给出可显示原因。
- **启动/重启收敛**：启动按配置应用两个开关；`TaskbarCreated` 时重挂托盘、重发不合并并重注入载荷；
  退出前写 `show` 恢复标签、写回 `TaskbarGlomLevel` 原值（不卸载载荷，也不重启 explorer）。
- **实机验收（2026-12-01，用户目视确认）**：
  - 干净 explorer：`hide labels ok=8 fail=0` → 按钮文字消失；`restore labels ok=8 fail=0` → 恢复；
  - 不合并：注册表 0 → 2，任务栏即时取消合并；关闭后回到 0；
  - 退出后：注册表 0、`glom-unmerge.state` 删除、`config=[0,0]`、进程退出。
    **口径注**：本行是当时手动关掉两个开关再退出的观测；「退出即还原」当时**代码并未实现**
    （退出只写 `show`，不动注册表），该缺口于 2026-12-01 补齐，见 §2.12。
- **实机踩坑（已修复，勿重蹈）**：explorer 里叠着旧的 XAML 诊断消费者（随影载荷 + 多份调试载荷）时，
  新载荷的连接写属性返回 S_OK 但**不驱动界面**；任务栏重建后旧句柄写同样属性报
  `0x80070490 元素不存在`。重启 explorer 清空后，同一份载荷立即生效。结论：
  **同一 explorer 只有一个实时消费者**，验证隐藏标签前必须先清掉旧载荷；
  与随影同时开启时的共存仲裁本组未做（见 §4.3）。
- 验证：297 passed / 0 failed / 1 ignored；wb-glom 与 barwright-app 的 clippy `-D warnings` 通过；
  标识符外溢 0/0；`cargo tree -p wb-glom` 仅 `wb-core` + `windows`；`build.ps1 -Product barwright` 出包 OK。
- 版本判定：不升版本（0.2.0 未发版）。按 SemVer：G5b 本身是新功能（下次发版记 MINOR）；
  实机修复 `be20cc8` 属向下兼容的缺陷修复（若单独发版记 PATCH）。

### 2.11 栏匠应用图标设计（2026-12-01，本次提交）

用户逐轮确认的最终设计：

- 白色圆角底板 + 三张圆角正方形卡片沿**左上→右下**堆叠（左侧在下、右侧在上）。
- 整幅图案先铺一条**紫→红**的顺滑彩虹，三张卡只是从**同一条渐变**里截取各自区域，
  卡片之外留白为白色——卡与卡之间颜色天然连续。
  **口径订正（`e4e5d94`）**：这一版实现是"竖向渐变旋转 45° 再裁中心"，旋转把首尾的
  紫与红裁到了画布外，**肉眼只能看到蓝→橙**；而且三张卡的圆角与白边又把最外两角吃掉。
  `e4e5d94` 改成精确对角投影并把渐变收紧到可见角，紫与红才真正出现在卡上（见 §2.13）。
- 描边为白色、1024 尺度下 **50px**；小尺寸保留至少 1 物理像素白边。

产物：

| 文件 | 内容 |
|---|---|
| `resources/barwright.ico` | 16/20/24/32/40/48/64/128/256 九尺寸，PNG 压缩，42.8 KB（0.50 卡片版为 46.3 KB，见 §2.13） |
| `resources/barwright-icon.png` | 1024×1024 主图 |
| `resources/gen_barwright_ico.py` | Pillow 生成脚本；彩虹色序 `RAINBOW_STOPS`、描边 `BORDER_RATIO` 各一处 |

- 小尺寸策略：32px 及以下加大卡片间距、卡内改纯色、保留 1px 白边；
  16px 放大逐像素检查过，蓝/绿/橙三卡可分辨。
- **未接入 → 已接入**：`38bdaa3` 当时用户决定「暂不接入」；`e4e5d94` 已编进 exe，
  exe 图标与托盘图标用的都是这份 `.ico`（见 §2.13）。
- 版本：当时不升（仅新增未接入的视觉资产）。`e4e5d94` 真正接入时升到 **0.3.0**。

### 2.12 退出即还原「不合并」+ 文档一致性清理（2026-12-01，本地提交 `9b26121`）

**起因**：README 早就写着"退出时关闭两个开关：注册表恢复原值并删除记录文件"，
而代码只在退出前写 `show` 恢复标签，**注册表一次都没写回**。同一件事在两份文档里
有三种说法（README=还原 / `main.rs` 文件头=不还原 / `progress.md` §2.10 前后矛盾）。
用户裁定：**按 README 口径统一，退出时还原。**

- **代码**（`crates/barwright-app/src/main.rs`）：退出路径改为统一的
  `restore_system_on_exit()` —— 先写 `show` 恢复标签，再在**用户确实打开过开关**时
  调 `unmerge::apply(false)` 写回原值并删除 `glom-unmerge.state`。
  **配置一个字不改**：下次启动仍按配置重新应用，所以"退出"= 暂时不生效，不是"忘掉设置"。
  新增纯函数 `should_restore_unmerge()` 承载这条判断，便于测试锁死。
- **不碰注册表的保证**：没打开过开关时一次也不调用还原（`apply(false)` 在没有记录文件时
  本身也是空操作，属双保险）。
- **测试**：新增 `exit_restores_unmerge_only_when_user_turned_it_on`（3 条断言，
  分别覆盖"开着""只开标签""全关"）。**经变异验证**：把实现改成"一律返回 true"后该测试
  立刻失败，不是恒真测试。总数 297 → **298 passed / 0 failed / 1 ignored**；
  `cargo clippy -p barwright-app --all-targets -- -D warnings` 通过。
- **实机验收（2026-12-01 02:56，用户目视确认「没问题」）**，同一个日志文件里
  恰好留下新旧两版对照（`%LOCALAPPDATA%\BarWright\barwright-runtime.log`）：

  | 版本 | 日志 | 结果 |
  |---|---|---|
  | 旧（02:28:33–02:28:37） | 写入「从不合并」（原值 0）→ `退出: 用户从托盘菜单退出` | **没有还原行**，`glom-unmerge.state` 留在盘上 |
  | 新（02:56:02–02:56:08） | 写入「从不合并」（原值 0）→ `不合并：已还原系统原值（0 始终合并）` → 退出 | 注册表回 **0**、`glom-unmerge.state` **已删除**、`labels.state=show`、`config` 仍 `[1,1]` |

- **文档对齐**：README「栏匠」段改为"退出即把系统还给原状（配置不改）"；
  共存限制由"建议"升级为**已知限制**并写清后果（后连接者接管、先连接者静默失效、
  本版不做仲裁）；`progress.md` §2.10 的"退出托盘不还原"与验收注已订正；
  补 `docs/release-notes-v1.5.6.md`（此前 1.5.3–1.5.5 都有、唯独最新一版缺）。
- **未做**：图标接入 exe/托盘（用户裁定"只做图标接入、不发版"，本组未动）；
  `build.ps1 -Product barwright` 未重跑（未改 build.ps1 / resources / identity）。
- **版本判定**：本轮不升版本（0.2.0 未发版）。下次发版记 **PATCH**——这是"代码与已发布
  文档不一致"的缺陷修正，不是新增能力。

### 2.13 图标接入 + 版本信息 + 五项门禁全开（2026-12-01，本地提交 `e4e5d94`）

上一轮（§2.12）只改了退出行为与文档；这轮把 `38bdaa3` 画好但没接的图标真正接上，
并补 VERSIONINFO 与 manifest，让栏匠的出包门禁从"只验两项"变成"五项全验"。

**为什么要补 manifest 与版本信息，不只是图标**：栏匠此前**没有任何 `.rc` 资源**，
`build.ps1` 对 barwright 长期跳过 Gate 3/4/5。后果是 exe 没有 VERSIONINFO
（文件名 / 属性页 / `--version` 三处无法机械对齐，正是 FR-16 当初要消除的漂移），
也没有 `PerMonitorV2` / `asInvoker` 声明。反正 `.rc` 要新建一次，一次补齐比以后再来一遍便宜。

- **新增** `resources/barwright.rc`：图标（ID 1）+ `RT_MANIFEST` + VERSIONINFO，宏引用
  `bw_version.h`；`resources/barwright.manifest`：`Yi-One1.BarWright`、PerMonitorV2、
  asInvoker、UTF-8 code page、comctl32 v6。与随影的 `app.rc` / `app.manifest` **各一份**——
  OriginalFilename / 描述 / 图标都不同，共用一份就得写 `#ifdef`，比两份更难读。
- **`crates/barwright-app/build.rs`**（30 → 340 行）：三件事——生成 `OUT_DIR/bw_version.h`
  （版本唯一来源仍是本 crate 的 `Cargo.toml`）→ 定位 `rc.exe`（`SB_RC_EXE` → PATH → SDK →
  MSVC，含本机 `D:/APP/VS2026` 的 `MSVC_ROOT` 分支）→ `cargo:rustc-link-arg` 交 `.res`。
  载荷指纹逻辑原样保留。**rc.exe 定位代码与随影是两份**：随影是已发布产品，它的资源字节
  必须保持不动，为一个新产品的构建便利去改它不划算；等随影下次大改构建时再合并成共享 crate。
- **托盘图标取自同一张图**：`wb-shell` 新增 `icon_pixels_from_resource(id)`——
  `LoadImageW` 让系统从九尺寸 ICO 里挑 16×16（PNG 压缩帧也支持），`GetDIBits` 取 BGRA，
  与 `IconPixels` 口径一致；三个 GDI 句柄成对释放；取不到或整幅透明返回 `None`。
  `barwright-app/icon.rs` 的 `tray_pixels()` 先读资源、失败回退程序化竖条，
  启动日志写一行「托盘图标来源」，回退时能立刻看出来。
- **图标几何（用户逐轮定稿）**：卡片边长 `0.44 → 0.50`、位移 `0.125 → 0.142`
  （保持同比例，卡到白底板边距 10.0% → 5.3%）。
- **渐变修了两处，这才是"看不见紫红"的真因**：① 原先"竖向渐变条旋转 45° 再裁中心"，
  旋转会把首尾两色裁到画布外；② 三张卡有圆角与 50px 白边，最外那个尖角本来画不出来。
  现在按 `x+y` 精确投影，并把 stops 首尾压在**圆角与白边之内**的可见角上，`inset` 之外平涂端色。
  实测：`card1 左上 = (175,82,222)`（`#AF52DE` 紫）、`card3 右下 = (255,59,48)`
  （`#FF3B30` 红），中间六段按比例铺开。
- **≤32px 仍是纯色，不加渐变**（用户问过）：16px 时一张卡只有约 7px，渐变在里面只是噪点；
  更要命的是三张卡在渐变里是相邻两段色，铺满后彼此几乎同色、卡与卡的边界消失。
  纯色取的是"该卡在渐变里最中间那一色"，既保住同一套配色，又把卡间色差拉到最大。
  **所以托盘的 16px 图标不随 0.50 变化**——小尺寸有自己的一组参数（`0.46/0.23`、`0.48/0.16`）。
- **`build.ps1`**：栏匠不再跳过 Gate 3/4/5（`Invoke-Gates` 去掉 `$ResourceGates` 与那段
  "跳过"分支）；`rc.exe` 缺失从"跳过"改为**硬失败**；400 KB 软目标只对随影检查
  （栏匠没有体积 NFR，打了也是噪声）。
- **验证**：299 passed / 0 failed / 1 ignored（barwright 15）；clippy 0 error；
  `build.ps1 -Product barwright` **五项全绿**——526.5 KB / 无 VCRUNTIME /
  `FileVersion=0.3.0.0` / `PerMonitorV2` + `requestedExecutionLevel` / 图标可提取 32×32；
  产物 `dist/栏匠BarWright_v0.3.0.exe`。
- **实机验收**：用户确认托盘图标显示正确（`LoadImageW` 从 PNG 压缩的 ICO 里取 16×16 成立）。
- **版本判定**：`0.2.0 → 0.3.0`（**MINOR**）。依据：新增应用图标、VERSIONINFO、manifest
  属向下兼容的新能力；同批的「退出即还原」是缺陷修正（PATCH 级），被这一档覆盖。
  `dist/栏匠BarWright_v0.2.0.exe` 按用户决定**保留不删**，新包自然落到 `v0.3.0.exe`。

### 2.14 G1：共享窗口层 `wb-ui` + 栏匠接上设置窗口（2026-12-01，本地提交 `f006d10`）

用户七条需求（做窗口 / 两产品同一套 / 图标统一 / 随影并入栏匠且随影仍独立 / 参考 PointHub /
要有自己的风格 / 按工作量决定是否开团队）逐条拍板后的第一组。术语定死见 `CONTEXT.md`，
技术选型的代价见 `docs/adr/0001-adopt-tauri-webview2.md`。

**七个决定（用户逐条确认）**

| # | 议题 | 结论 |
|---|---|---|
| 1 | 界面技术栈 | Tauri 2 + React 18 + TS + Vite（与 PointHub 同栈，不共用代码） |
| 2 | 随影功能并入 | 栏匠内嵌着色（套件），随影保留只着色的精简版；两者不可同时注入 |
| 3 | 窗口骨架 | 左栏按功能分节：任务栏 / 颜色 / 程序 / 关于 |
| 4 | 图标与品牌 | 两产品统一 `barwright.ico`，名字各自保留 |
| 5 | 视觉风格 | 方向 A：暖中性灰 + 紫 `#7C5CD6`；**无模拟条、无预览** |
| 6 | 诊断能力 | 全部删除；日志照写，关于页给「打开数据目录」 |
| 7 | 团队模式 | 不启用（强耦合重构，并行会互改同一批文件） |

**新增 `crates/wb-ui`：三层切开，前两层不依赖 Tauri**

| 层 | 文件 | 认不认识 Tauri |
|---|---|---|
| 数据契约（节/组/开关/命令 + `assemble`） | `model.rs` | 不认识，纯逻辑，可单测 |
| 命令校验与装配点接口（`UiHost` / `dispatch`） | `host.rs` | 不认识，纯逻辑，可单测 |
| Tauri 窗口与 IPC | `window.rs` | 认识，只做接线 |

- `assemble()` 一处实现三条规则：按 `SectionId::ALL` 固定排序、**能力集之外的节连内容一起丢掉**
  （装配点误传也漏不过界面）、同一个 `ToggleId` 只留第一次出现的那份。
- `dispatch()` 是窗口契约的一部分：只有模型里存在**且**可用的开关才能被改；语义是「设为」
  不是「取反」，同一条命令重复发送结果完全相同（有测试反向锁死）。
- 节标题与副标题只有一处（`SectionId::title/subtitle`），前端不写死文案。

**前端 `crates/wb-ui/ui`**：React 18 + TS + Vite，`dist` **入库**——`cargo build` 不依赖 Node，
新克隆能直接编；改完前端要 `npm run build` 再提交。视觉按方向 A：暖白 `#FBF9F6`、
左栏 `#F2EFE9`、紫 `#7C5CD6`、卡片描边；导航选中态是一根 2px 紫竖条而不是整块染紫。
窗口不判断任何系统状态，只渲染 Rust 给的 `Model`。

**栏匠接入**：新增 `barwright-app/src/ui.rs`——
- `Runtime`（配置 / 日志 / 系统操作）收进 `Arc<Mutex<>>`，托盘与窗口共用同一个
  `set_toggle`，两个入口不会各写一套；
- `App` 只留托盘与宿主窗口这类有线程亲和性的东西；
- 托盘菜单加「打开设置…」（命令号 4，**新增命令只追加编号**，退出仍是 3）；
- 新增 `--settings`：启动即打开设置窗口，给快捷方式用；
- 前端第一次取模型时记一行「前端已就绪（读到了模型）」——把"窗口开出来了"和
  "页面真的渲染了"分开记，否则白屏时日志会停在「设置窗口已打开」，无从判断。

**踩坑（能杀死整个进程的那一个）**：tao 拒绝在非主线程建事件循环，必须显式
`tauri::Builder::any_thread()`。漏了这一行，release 下 `panic=abort` 让整个进程当场消失，
日志停在最后一条、什么都不留——第一次冒烟测就是这么没的。详见 ADR-0001。

- **验证**：322 passed / 0 failed / 1 ignored（299 → 322；wb-ui 15 + barwright 7 + 1 doctest）；
  clippy 0 error；`build.ps1 -Product barwright` 五项全绿（3148.5 KB / 无 VCRUNTIME /
  `FileVersion=0.3.0.0` / PerMonitorV2+asInvoker / 图标可提取 32×32）。
- **实机冒烟**：`--settings` 起得来、窗口标题正确、WebView2 子进程出现、日志有
  「设置窗口已打开」+「前端已就绪」。
- **体积**：526 KB → **3148.5 KB**。WebView2 的代价，ADR 预估 3–5 MB，落在下沿。
  窗口没开时没有 WebView2 进程，托盘常驻内存不受影响。
- **版本判定**：**不升**（仍 0.3.0）。按用户规则「全部组完成后统一升版本」，G5 再定。

### 2.15 G2a：栏匠接上着色，「颜色」节出基础开关（2026-12-01，本地提交 `c861915`）

G2 原计划一次做完「着色并入 + 颜色节」，实际拆成两步：**G2a 让着色真的跑起来**
（全是布尔开关，不需要新控件），**G2b 再加滑块/取色/下拉与判定采样细项**。
拆的理由：一次提交要同时引入三种新控件与整条着色链路，出问题时无法判断是哪一半，
验收也只能整体接受或整体打回。

**一处结构性决定：设置键与换算放进功能 crate**

原来的分工是"功能本体不认识设置表"（`docs/00-repo-layout.md`），那是在**只有随影**
带着色时定的：设置表属于产品，合理。G2 起两个产品都要着色，而且**共用同一节窗口**
（`wb-ui` 只认"组/开关"，不认识功能）。此时键与文案再留一份在产品里，就得各写一遍
同样的东西——正是"共用代码只保留一份"要避免的。

边界改成：**功能拥有自己的键、文案与换算**（`wb-recolor/src/settings.rs`），
产品仍拥有"带不带这个功能"与"值存在哪"。`wb-recolor` 仍然不碰文件、不碰壳、不认识产品名。

- **换算只写一遍**：掩码是"元素开关 ∧ 分区开关"的与运算，这种两两组合最容易复制
  粘贴时漏项，而漏了的表现是"某个开关点了没反应"，极难从现象反推。7 条测试锁住
  （键唯一 / 键往返 / 默认值 / 越界取默认 / 掩码四种组合 / 总开关与跟随直传）。
- **总开关默认关、子项默认开**：装好不等于启用（与另外两个功能一致）；但用户一打开
  总开关就该看到一套完整配色，而不是一片没反应。

**第二处决定：窗口层的开关 ID 改成字符串**

`wb-ui` 服务两个产品，枚举等于**把功能清单写进窗口层**——每加一个功能都要改它，
而且随影独有的键会出现在栏匠的编译单元里。改成 `ItemId(String)` 之后，拼错的兜底
由装配点承担：`barwright-app/src/ui.rs` 的 `Key` 枚举是**唯一**的"字符串 → 动作"
转换点，未知 ID 一律拒绝（有测试：模型里每个开关都能反查回动作，且数量等于 `Key` 全集）。

**栏匠侧的接线**

- `settings.rs` 扩到 **11 项**（2 个任务栏开关 + 9 个着色开关，着色项**追加在尾部**）。
  旧的两项配置文件读进来仍是"两项按原值、着色按默认"，不判损坏（有测试）。
- `build.rs` 多算一份 `ShadeBarTap.dll` 的指纹（`BW_TAP_TAG`）：两份载荷各一个名字，
  内容变了就换文件名，升级不必重启 explorer。
- 着色载荷释放到栏匠**自己的**数据目录、文件名带栏匠版本（`ShadeBarTap_v0.3.0_<hash>.dll`），
  与随影那份互不覆盖。
- `Runtime` 持有 `RecolorService`，总开关三种情况一条路径：关着就停 / 已在跑就**热更新**
  （不重启线程，否则任务栏会闪一下原色）/ 没在跑才启动。
- `Drop for Runtime` 兜底停服务——进程怎么结束都要把颜色还原。

**验证**

- 单测 **332 passed / 0 failed / 1 ignored**（322 → 332：wb-recolor 10→17，barwright 22→25）；
  clippy 0 error。
- 五项门禁全绿：**3405 KB** / 无 VCRUNTIME / `FileVersion=0.3.0.0` /
  PerMonitorV2+asInvoker / 图标可提取 32×32。体积 3148.5 → 3405 KB（内嵌着色载荷），
  距 4096 KB 硬上限**只剩约 690 KB**——G2b/G3 要盯着这个数。
- 实机：用户本人打开总开关、来回拨"持续跟随壁纸"、拨两个任务栏开关，全部即时生效；
  退出时日志有 `着色服务已停止（退出），颜色已还原`。
- **强杀验证**（我做的，比正常退出更严）：直接 `Stop-Process` 杀掉宿主，载荷在
  **61 轮心跳超时**后自行还原——`[Restore] restored=15`，任务栏回到系统原色。
  这条证明"宿主怎么死都不会把颜色留在半截"，靠的不是 `Drop` 而是载荷自己的兜底。

**没做的（G2b）**：滑块 / 取色器 / 下拉三种控件（`wb-ui` 现在只有开关）；
阈值、采样间隔、EWMA、强制端色、指示条不透明度、8 个分项色、采样区三项。

### 2.16 G2b：三种控件 + 颜色节细项（2026-12-01，本地提交 `412df51`）

- `wb-ui` 从「只有开关」扩到三种控件：滑块（`Field::number`）、取色（`Field::color`）、
  下拉（`Field::choice`）。`Group` 同时由 `toggles + fields` 两个平行数组改成**有序行**
  `rows: Vec<Row>`——"先选粒度、每个区一组、区的参数跟在区后面"这种结构用平行数组排不出来。
- 取色器**必须防抖**：WebView2 的 `input` 事件在一次拖动里实测触发几百次，原样转发等于
  几百条命令、几百次落盘。改为本地即时显示、停手 350 ms 下发一次、失焦补发。
- 体积 3405 → **3430 KB**；单测 332 → 349 passed。

### 2.17 A 组：任务栏页语义与「隐藏标签」修复（2026-12-01，本地提交 `e3551e9` + `3c2b32e`）

用户 23 条验收意见里属于任务栏页与结构问题的部分，逐条落地：

| 意见 | 结论 |
|---|---|
| 节名 | 「任务栏」→ **「任务栏图标」** |
| 「行为」卡片 | 删除；两张开关直接落在一张卡上 |
| 「不合并任务栏按钮」 | 改「**合并任务栏图标**」，语义按用户口径翻转：打开 = 写 `TaskbarGlomLevel=0`（始终合并），关闭 = 写 `2`（从不合并）。**落盘键仍是 `unmerge`**，老配置升级后语义不变，不需要迁移 |
| 子标题位置 | 全部移到卡片**外面**，14.5px / 650 字重 |
| 元素开关 | 时间 / 日期 / 托盘图标 / 图标状态条四个开关从界面删除，统一由总开关控制 |
| 阈值 / 平滑系数 | 不显示（`SLIDER_FIELDS` 只留三个）；值仍落盘、仍参与换算 |

**「隐藏标签」的真正根因**（最贵的一条）：日志显示 `hide labels ok=0 fail=0 known=0`。
XAML 诊断接口在同一个 explorer 里**只允许一个实时消费者**，后连接者独占增量事件流，
先连的只剩连接瞬间的快照。`GlomTap` 与着色载荷各订阅一次，于是先连的那个永远看不到变化。

修法：**隐藏标签并入 `ShadeBarTap.cpp`**，意愿走 IPC 的 `reserved[3]`；`GlomTap.cpp`
停用（源码保留并标注）。同时修掉"只开隐藏标签时也不生效"——`lastLabelsRequest` 必须在
`g_advised` 之后才记录；宿主退出与心跳超时都写回 `Visible`。
exe 3430 → **3245 KB**（少了一个 DLL）。

### 2.18 A2 组：颜色自适应页重排（2026-12-01，本地提交 `1dc86eb`）

| 意见 | 结论 |
|---|---|
| 节名 | 「颜色」→ **「颜色自适应」**，总开关改「开启颜色自适应」 |
| 冗余项 | 删「持续跟随壁纸」（颜色自适应就是一直跟，`follow` 恒为 true；槽位保留但读到的值一律忽略）、删「采样带偏移」 |
| 「判定区域」 | 原名「采样区」；行序改为 粒度 → 强制方向 → 图标区 → 托盘区 → 时钟区，与任务栏从左到右一致 |
| 图标区起点 | 由百分比改成「左侧 / 居中」二选一（`IconsAnchor`），宽度 0–100% |
| 分项色 | 四组「暗底 / 亮底」两格并排，标签只剩「暗底」「亮底」；名字改为 正常态指示条 / 选中态指示条 / 托盘图标 / 时间日期 |
| 强调色 | 紫 `#7C5CD6` → **橙 `#E8730C`**（文字用 `#B45309`，白底上才够对比） |

### 2.19 验收修正四条（2026-12-01，提交 `33dbb44`，**已验收**）

用户验收 A / A2 时提的四条，属"看得见但没对齐"的问题：

| 意见 | 结论 |
|---|---|
| 子标题太靠左、不该有小字 | `.group-head` 左边距从 2px 改为 `calc(--s4 + 1px)`，与卡片内文字左边缘对齐；**小字说明这个能力从模型里删掉**（`Group.note` 与三处 `with_note` 一并移除），避免以后又被填回来 |
| 「指示条不透明度」改名与移位 | 改「**正常态指示条不透明度**」（它对应 `normal_alpha`，只管正常态那条，与 `docs/01-requirements.md` 的 S-60 口径一致），位置从"选中态之后"挪到「正常态指示条」那一行正下方 |
| 修改项名字不垂直居中 | `.row` 由 `align-items: flex-start` 改 `center`；颜色行控件高 46px（色块 26 + 角标），标签原先贴顶，读起来"偏上半个字"。开关那 1px 补偿边距一并删掉 |
| 任务栏页小字与子标题 | 删「改完立刻生效，不需要重启资源管理器。」；该卡片补子标题「**图标与标签**」；页副标题改为「图标合并与标签显示。」 |

顺带修掉橙色主题的遗留：`.btn-accent:hover` 仍是旧紫色 `#6d4dc9`，B 组做「更新」按钮时会露出来。

**验收结论**：用户原话「本轮验收没问题」。新增守卫测试 `every_group_has_a_title`
（每张卡片必须有子标题、且模型里不能再有 `note` 字段）；全量
**350 passed / 0 failed / 1 ignored**。同批提交了 README / progress / CONTEXT 的文档同步。

### 2.20 B 组拍板结论（2026-12-01，用户逐条确认；B1a 实现见 §2.22）

B 组比最初估计大：多了安装包与数据目录搬家。所有硬问题已拍板，**动手前不必再问**：

| 议题 | 结论 |
|---|---|
| 更新功能 | 检查 GitHub Release 时按 tag 前缀 `barwright-v<版本>` 找栏匠自己的版（避免 `releases/latest` 拿到随影 v1.5.6）；有新版本弹一行提示 + 「更新」按钮，点后**无感替换** |
| 安装包 | 用 Tauri bundler 出 **NSIS 安装包**；**安装版才自动更新，便携版只提示不自动换** |
| 资产命名 | `BarWright_v<版本>_setup.exe`（安装版）、`BarWright_v<版本>_portable.exe`（便携版） |
| 数据目录默认值 | 改为 **exe 所在目录**（便携版 = 解压目录，安装版 = 安装目录），这样"删掉文件夹 = 彻底干净"才成立 |
| 数据目录可改 | 改到别的盘时把 `config.json` / 日志 / 载荷 dll **全部搬过去**，然后**把旧目录整个删掉** |
| 新地址记哪 | 写注册表 `HKCU\Software\BarWright\DataDir`——旧目录要删干净，指针不能留在旧目录里 |
| 存量数据 | 首次启动**自动**把 `%LOCALAPPDATA%\BarWright\config.json` 搬到 exe 目录、删旧目录，**不弹窗**；只搬这一个文件（dll / 日志 / 状态文件都能重建） |
| 主题色 | 四预设：橙 `#E8730C`（现用）/ 蓝 `#2563EB` / 绿 `#15803D` / 紫 `#7C5CD6`，各配一个深一档的文字色 |
| 分组节奏 | 拆成 **B1a / B1b / B2**：B1a = 外观节 + 主题色 + 关于页；B1b = 数据目录搬家 + 可改；B2 = 安装包 + 自动更新。每组单独提交、单独验收 |

### 2.21 B1a 半成品（历史：`stash@{0}`，已于 2026-12-01 恢复并编译验证）

> 这一节保留当时的半成品记录。stash 已 `pop`，编译与测试问题已修，
> 结果并入 §2.22；`git stash list` 现在应为空。

stash 里的 8 个文件：`crates/wb-ui/src/model.rs`、`crates/wb-ui/ui/src/{types.ts,App.tsx,icons.tsx,styles.css,AboutView.tsx}`、
`crates/barwright-app/src/{settings.rs,ui.rs}`。内容：

- `wb-ui` 新增 `SectionId::Appearance`（「外观」节）与 `Model.accent: String`；
  `Capabilities` 增 `appearance` 位；前端 `SectionId` 联合类型同步加 `appearance`，并加了一个调色板图标。
- 前端四套配色用 `data-accent` + `--accent` / `--accent-ink` / `--accent-hover` / `--accent-wash`
  四个 CSS 变量驱动，**组件不认识当前颜色**；新增第五个颜色只需加一段 CSS + 产品侧选项表加一行。
- 栏匠 `Settings` 追加主题色项（**下标追加在尾部**，老配置向后兼容）。
- 重写 `AboutView.tsx`：修掉它引用 `.card-head / .card-title / .card-note` 三个**不存在**
  CSS 类的真 bug（此前关于页整页贴边、无内边距），补齐作者 / 仓库 / 反馈 / 许可 / 数据目录。

**验证状态（历史）**：前端 `tsc --noEmit` 通过；当时 Rust 侧未编译（工具环境重建会卡，用户喊停）。
**已于 2026-12-01 恢复**：`git stash pop` 后用工具链跑通 `cargo check` / `cargo test`，
修掉 3 处 `Capabilities` 初始化缺字段、1 处默认值断言未计入尾部主题色项、2 处未使用导入；
详见 §2.22。

### 2.22 B1a：外观节 + 主题色四预设 + 关于页重写（2026-12-01，本地提交 `f5fb5d8`，**已验收**）

从 `stash@{0}` 恢复后补齐编译与测试，**未新增功能范围**。

**窗口层（`wb-ui`）**

- `SectionId` 增 `Appearance`，排在 `Color` 与 `App` 之间；`Capabilities` 增 `appearance` 位；
  导航标题「外观」、副标题「窗口的配色。」。
- `Model.accent: String`（默认 `orange`），装配点用 `with_accent()` 带入用户选择；
  前端只把它写成根元素 `data-accent`，四套配色全在样式表，组件不读当前颜色。
- 新增 3 处 `Capabilities` 初始化的 `appearance` 字段（半成品缺字段导致 wb-ui 测试编译失败）。

**前端（`crates/wb-ui/ui`）**

- `data-accent` + `--accent` / `--accent-ink` / `--accent-hover` / `--accent-wash` 四个变量
  驱动橙 / 蓝 / 绿 / 紫四套配色；`.btn-accent:hover` 改用 `--accent-hover`。
- 导航补调色板图标；`SectionId` 联合类型同步加 `appearance`。
- 重写 `AboutView`：改用真实存在的 `group` / `card` 类，补作者 / 仓库 / 反馈 / 许可 /
  数据目录，版本显示加 `v` 前缀。

**栏匠（`barwright-app`）**

- 配置尾部追加主题色下标（`ITEM_ACCENT = ITEM_COLOR_BASE + ColorSettings::TOTAL_COUNT`），
  **老配置缺这一项时取橙、不判损坏**；越界值夹回选项表范围。
- `set_choice` 先拦 `appearance.accent`：未知键拒绝、值没变不落盘、变则记一行日志并保存；
  窗口层只把它当普通下拉渲染。
- 新增 3 条测试：默认橙与四选项往返、旧配置缺项取橙、未知主题色被拒绝且不改配置。

**修掉的问题**（恢复 stash 后首次编译/测试暴露）

| 问题 | 修法 |
|---|---|
| `wb-ui` 三处 `Capabilities` 初始化缺 `appearance` 字段 | 补 `appearance: false` |
| `defaults_are_both_off` 把尾部主题色项也当成着色数值比对 | 比到 `ITEM_ACCENT` 为止，并单独断言主题色默认橙 |
| `SLIDER_FIELDS` / `ColorSettings` 未使用导入 | 删掉多余导入 |

**验证**

- `cargo test --release --workspace`：**353 passed / 0 failed / 1 ignored**
  （barwright 29 → 32）；`cargo clippy --workspace --all-targets` 0 error。
- 前端 `tsc --noEmit && vite build` 通过，`dist` 同步入库。
- 未实机启动窗口（按用户规则验收时用 `1. 栏匠BarWright一键启动预览.bat`）。
- **版本判定：不升版本**（B 组内实现，按用户规则全部组完成后统一升版）。

---

### 2.23 S1：独立设置窗口（功能窗口瘦身 + 通用/外观/关于 + 开机自启/关窗行为）（2026-12-01，本地提交 `e4c6ce2`，**已验收**）

用户新需求：「软件的功能放在当前位置，软件本身的设置都要移入设置页」，参考 PointHub 的设置页。
首次实现误做成了**两个 OS 窗口**，用户验收指出两点：① 主页面与设置页应该是**同一个窗口**，
点主页面「设置」进入设置页；② 主页面**左下角没有设置按钮**。`3a32be2` 已按此改成
**单窗口两页**。

**窗口层（`wb-ui`）**

- 回到**单窗口**：`Window::open(host, spec)`，`UiState` 只有一份装配点；
  删除 `open_many` / `WindowDef` / `ui_back_to_app`。
- `UiHost` 增三个带默认实现的方法：`close_action()`（默认隐藏）、`request_quit()`
  （默认空操作）、`take_initial_page()`（默认 `None`）。窗口关闭事件按装配点的回答执行。
- 新增 `ui_take_initial_page`：托盘在窗口还没建好时先存下目标页面，前端加载后取走一次
  （取走即清空），避免"事件发在前端加载之前"而丢页。
- `Window::notify(event, payload)`：窗口已经开着时，托盘用 `navigate` 事件让它切页。
- `Capabilities` 增 `about` 位（默认 `true`），需要时产品可只把「关于」放进某一页；
  `SectionId::ALL` 调整为任务栏 / 颜色 / 通用 / 外观 / 关于。
- `SectionId::App` 标题改「通用」、副标题改「启动方式与关闭行为。」
- 新增 `UiCommand::ResetSection { section }`：只重置这一节；`dispatch` 先校验这一节在
  模型里存在，未知节一律拒绝。

**栏匠（`barwright-app`）**

- **一份模型**（任务栏 / 颜色 / 通用 / 外观 / 关于）交给同一个窗口；前端按页面分组显示：
  功能页 = 任务栏 + 颜色，设置页 = 通用 + 外观 + 关于。不再有两套 `WindowHost`。
- 托盘菜单追加「设置…」`CMD_SETTINGS=5`；原「打开设置…」改名「打开功能窗口…」，
  **命令号仍是 4**（只追加不重排）。两者都打开同一个窗口，分别落到功能页 / 设置页；
  `--settings` 启动即进入设置页。
- 配置尾部追加 `ITEM_AUTOSTART` / `ITEM_CLOSE_ACTION`；老配置缺项取默认
  （自启关、关窗=隐藏到托盘），越界值夹回默认。
- 开机自启：新增 `barwright-app/src/autostart.rs`，写
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 的 `BarWright` 值；先写注册表、
  成功后才记配置，写失败时开关留在原位。启动时 `reconcile` 以配置为准对齐一次。
- 关窗行为：默认「隐藏到托盘」；设为「退出程序」后，窗口的 × 会向主线程投递
  `CMD_QUIT`（沿用托盘退出的同一条路径：摘托盘 + 还原系统）。
- `Runtime` 增 `config_path: Option<PathBuf>`，单测置 `None`，**测试绝不写真实配置**。

**前端（`crates/wb-ui/ui`）**

- 页面状态 `"main" | "settings"`，不依赖窗口标签；`PAGE_SECTIONS` 决定每页显示哪些节。
- **左下角新增设置入口**：功能页显示「设置」+ 齿轮图标，设置页同一位置显示「返回」。
- 设置页左栏保留搜索框（按节名、副标题、卡片名、行标题过滤）；标题右侧「恢复默认设置」。
- 二次确认弹窗：把「关闭窗口时」改为「退出程序」，以及每节的恢复默认。
- 托盘切页：监听 `navigate` 事件；启动时用 `takeInitialPage()` 取一次初始页。
- `types.ts` 同步 `resetSection`；`api.ts` 用 `takeInitialPage` 取代 `backToApp`。

**测试与门禁**

- 新增/调整 16 条测试：配置往返 / 老配置缺项 / 关窗值越界、单窗口模型五节顺序、
  设置页三节顺序、通用组两行、关窗行为切换与拒绝未知值、首次页面只取一次、
  恢复默认只动本节、关于不可恢复、托盘命令号固定为 1/2/3/4/5、
  `ResetSection` 命令 JSON 与未知节拒绝、自启测试不写真实注册表。
- `cargo test --release --workspace`：**369 passed / 0 failed / 1 ignored**；
  `cargo clippy --workspace --all-targets` 0 error；前端 `tsc --noEmit && vite build` 通过，
  `dist` 同步入库。
- 未实机启动窗口（按用户规则验收时用 `1. 栏匠BarWright一键启动预览.bat`）。
- **版本判定：MINOR**（新增设置页与两项设置），版本号升到 0.4.0 留到 E 组统一发布。

### 2.24 B1b：数据目录搬家 + 可改（2026-12-01，本地提交 `40dd798`，**已验收**）

按 §2.20 已拍板结论落地：数据目录默认 = exe 所在目录，指针写
`HKCU\Software\BarWright\DataDir`，首启只搬 `config.json`，改目录时全搬再删旧目录。
**随影不受影响**：它不调用覆盖，数据目录仍是 `%LOCALAPPDATA%\ShadeBar\`。

**核心库（`wb-core`）**

- 新增 `data_dir`：`default_dir()`（按身份拼 `%LOCALAPPDATA%\<数据目录名>`）、
  `current()`、`set()`（`OnceLock<RwLock<Option<PathBuf>>>`）。
- 放在核心库的原因：配置/日志/载荷在壳、状态文件在 `wb-glom`，功能 crate 不能依赖壳，
  三者必须指向同一目录。
- `wb_shell::config_store::data_dir()` 与 `wb_glom` 的状态目录都改为委托它；
  `config_store` 另留 `default_data_dir()` 给策略层判断"旧目录"。

**壳（`wb-shell`）**

- 新增 `data_dir`：`copy_files(from, to, pred)`（**必须带谓词**，不能把 exe 目录整个抄走）、
  `remove_dir_best_effort`、`remove_files_where`、`is_writable`、`migrate_config_only`
  （只搬 `config.json`，目标已有配置不覆盖；新目录在旧目录内部时拒绝）。
- 新增 `dialog::pick_folder(title)`：`SHBrowseForFolderW` + `SHGetPathFromIDListW`，
  自管 `CoInitializeEx`/`CoUninitialize` 配对；用户取消返回 `Ok(None)`。

**栏匠（`barwright-app`）**

- 新增 `storage.rs`：注册表指针读写（`RegGetValueW` / `RegSetKeyValueW`，沿用 `autostart`
  的原生声明，**单测不碰真实注册表**）；纯策略 `choose(pointer, exe_dir, fallback, usable)`
  三级优先；`prepare()` 解析 → 设覆盖 → 清理旧目录；`change_to(target)` 复制 → 写指针 →
  切换 → 清理旧目录。
- **安全边界**：旧目录是 exe 所在目录时**绝不整目录删除**，只删本产品自己的文件
  （`config.json(.bak/.tmp)`、`config-export.json`、`*runtime.log`、`ShadeBarTap_*.dll`、
  `glom-unmerge.state`、可写探针文件）。
- `main.rs`：`run_app` 在单实例守卫之后、读配置之前 `storage::prepare()`；`--status` 同样
  先解析（数据目录行输出真实路径）；`--help` / `--version` 不碰磁盘。
- `ui.rs`：「通用」卡片改名「启动、关闭与数据」，追加「数据目录」行（只读路径 + 打开/更改）；
  新增 `Runtime::change_data_dir`（成功后更新 `config_path` 与热重载计数并记日志）；
  `WindowHost` 对 `PickPath` 在**取锁之前**弹框，避免模态期间卡住托盘线程。

**窗口层与前端**

- `wb-ui`：`Control::Path { value }` + `Field::path`；`UiCommand::PickPath { id }`；
  `dispatch` 校验字段存在/可用/必须是路径控件。
- `FieldRow.tsx` 新增 `PathControl`：等宽只读路径（省略号 + `title` 全文）、「打开」
  （复用 `ui_open_data_dir`）、「更改…」；`styles.css` 补 `.path-ctl` / `.path-val`。

**测试与门禁**

- 新增 17 条测试：数据目录默认值、`choose` 四种优先级、自有文件判据、只拷谓词命中文件、
  首启只搬 config、目标已有 config 不覆盖、嵌套目标拒绝、按谓词清理、可写探针、
  路径控件 JSON、`pickPath` 命令 JSON 与非法控件拒绝、通用节三行顺序。
- `cargo test --release --workspace`：**386 passed / 0 failed / 1 ignored**；
  `cargo clippy --workspace --all-targets` 0 error；前端 `tsc --noEmit && vite build` 通过，
  `dist` 同步入库；release exe 可构建。
- **未运行 exe 做实测**：`prepare()` 会真的把 `%LOCALAPPDATA%\BarWright\config.json` 搬到
  exe 目录并删旧目录，按用户规则把这次"第一次迁移"留给验收时由用户触发。
- **版本判定：不升版本**（B 组内实现；0.4.0 留到 E 组统一发布）。

---

### 2.25 B2：NSIS 安装包 + 自动更新（2026-12-01，本地提交 `e713664`，**已验收**）

> 验收结论：用户原话「没问题，之后发新版本再验收安装功能」。即安装包与自动更新代码通过；
> 真正的"安装 → 安装版识别 → 无感替换"整条链路留到下一版本（E 组 0.4.0）发布时实机验收。

§2.20 只定了大方向（`barwright-v<版本>` tag、安装版无感替换 / 便携版只提示）。开工前
用户又拍板了四个会改变实现的点，全部按推荐项落地：

| 问题 | 结论 |
|---|---|
| 安装范围 | **仅当前用户**，装 `%LOCALAPPDATA%\Programs\BarWright`，写 HKCU，**不弹 UAC** |
| 何时检查 | **启动时后台查一次 + 设置页手动查**；失败不弹窗，只在关于页显示原因 |
| 安装版判定 | NSIS 写 `HKCU\Software\BarWright\InstallDir`，与当前 exe 目录相同才算安装版 |
| 下载校验 | 发布时同时上传 `BarWright_v<ver>_setup.exe.sha256`，比对不上就拒绝安装 |

**壳（`wb-shell`）**

- 新增 `net`：只用系统 WinHTTP（`winhttp.dll`）做 `https://` GET 与流式下载，
  证书校验交给 Schannel。**没有引入 reqwest/ureq**——TLS 依赖会把几百 KB 塞进 exe，
  而硬上限只剩约 800 KB。地址只接受 `https://`，拒绝明文与带用户信息的 URL。
- 新增 `sha256`：FIPS 180-4 的 SHA-256 + 文件分块哈希。**没有引入 `sha2` crate**，
  同样是为了体积；公开测试向量（空串 / `abc` / 长串）逐字节锁死，文件路径与内存
  路径结果互相比对。
- 缺陷与失败的写法沿用壳的既有约定：返回 `Result<_, String>`，不 panic、不 unwrap。

**栏匠（`barwright-app/src/update.rs`）**

- 更新检查：`GET /repos/Yi-One1/BarWright/releases?per_page=30`，**按 `barwright-v`
  前缀过滤**（仓库里还有随影的 Release，`releases/latest` 会拿错），跳过 draft /
  prerelease，取版本号最高的一个；没有新版时状态 `up-to-date`。
- 资产约定：`BarWright_v<ver>_setup.exe` + 同名 `.sha256`。缺任一文件时仍然提示
  新版本，但 `can_install = false`，只能打开发布页。
- 安装版无感替换：下载安装包 → 下载校验文件 → 比对 SHA-256 → 把**当前 exe 复制到
  `%TEMP%`** 并以 `--apply-update <setup> <target> <pid>` 启动 → 主进程走正常退出
  路径（还原任务栏与标签）→ 复制体等原进程退出后静默运行 `/S` 安装 → 拉起新版本。
  不用 `.cmd`/PowerShell 脚本：中文路径在 OEM 代码页下会被截坏，复制体传参全程
  Unicode。
- `--apply-update` 分支放在身份初始化与单实例守卫**之前**，否则复制体会被当成第二个
  实例直接退出，安装包永远等不到 exe 解锁。
- 便携版：点「更新」只 `start` 发布页，不动任何文件。
- 新增 `--check-update`：不打开窗口查一次更新，输出状态 / 当前版本 / 最新版本 /
  是否安装版 / 是否可一键安装；验收与排障用（stdout 需管道或重定向读取）。

**窗口层与前端（`wb-ui`）**

- `model::UpdateInfo`（`state` / `current` / `latest` / `installed` / `note` /
  `canInstall`），窗口层**不认识 GitHub、tag、安装包**。
- `UiHost` 新增 `update_info` / `check_update` / `apply_update` 三个可选方法，
  默认返回 `None` / 不支持；随影不实现，关于页不会出现更新卡片。
- Tauri 命令增加 `ui_update_info` / `ui_check_update` / `ui_apply_update`。
- 关于页新增「更新」卡片：一行状态（新版本 / 已是最新 / 失败原因）+「检查更新」；
  有新版时出现「更新」（安装版）或「打开发布页」（便携版）。窗口每次获得焦点重读
  一次缓存状态，接住启动后台检查晚几秒回来的结果。

**出包（`build.ps1` + `installer/barwright.nsi`）**

- 栏匠产物改为 `BarWright_v<ver>_portable.exe` 与 `BarWright_v<ver>_setup.exe`，
  两者都写 `.sha256`（`<小写十六进制>  <文件名>`）；`dist` 的"同名不覆盖"规则不变，
  新构建另存 `.new.exe`。
- 安装器用本机 Tauri 缓存里的 `makensis`（`%LOCALAPPDATA%\tauri\NSIS`）直接编译
  `installer/barwright.nsi`。**没有走 Tauri bundler**：本产品是普通 Rust exe，不是
  由 `tauri build` 产出的应用包，bundler 没有可依附的上下文；直接 NSIS 也更可控。
- 安装器：当前用户、`RequestExecutionLevel user`、静默 `/S`、开始菜单快捷方式、
  「应用和功能」卸载项；卸载时删除安装目录里的自有文件与 `Software\BarWright`。
  安装目录写入 `InstallDir`，程序据它判断安装版。
- exe 的 `OriginalFilename` 同步改为 `BarWright_v0.3.0_portable.exe`，与资产名一致。

**测试与门禁**

- 新增 15 条测试：SHA-256 三个公开向量、文件哈希一致、URL 拆分与拒绝明文、
  版本解析与排序、只挑栏匠 tag、已是最新、只有随影发布、缺资产不可安装、
  安装版路径比较（大小写 / 尾反斜杠）、便携版不可一键装、注册表契约、
  `--check-update` 输出、`UpdateInfo` JSON 形状。
- `cargo test --release --workspace`：**401 passed / 0 failed / 1 ignored**；
  `cargo clippy --workspace --all-targets` 0 error；前端 `tsc --noEmit && vite build`
  通过，`dist` 入库。
- 出包：五项门禁全绿，栏匠体积 **3305.5 KB（3384832 B）**，硬上限 4096 KB；
  `BarWright_v0.3.0_setup.exe` 1 276 209 B，属性页 `FileVersion=0.3.0`。
- 真实链路实测：`barwright-app.exe --check-update` 连上 `api.github.com`，当前仓库
  只有随影 Release，正确返回 `up-to-date`（没有把随影的 tag 当自己的新版）。
- **未实际执行安装**：运行安装器会真的写入 `%LOCALAPPDATA%\Programs\BarWright` 与
  注册表，按用户规则把这次"首次安装"留给验收时由用户触发。
- **版本判定：不升版本**（B 组内实现；0.4.0 留到 E 组统一发布；此为用户可见新功能，
  届时按 MINOR）。

### 2.26 C 组：随影换新窗 + 删旧窗 + 统一图标（2026-12-01，本地提交 `8c07b30`，**已验收**）

用户 2026-12-01 拍板四个会改变实现的点：

| 问题 | 结论 |
|---|---|
| 页面结构 | 与栏匠同构：功能页只有「颜色自适应」；设置页「通用 / 外观 / 关于」。外观节也给随影主题色四预设 |
| 采样专业项 | **完全照栏匠**：亮度阈值 / 平滑系数不再显示（值仍落盘并参与判定）；图标区起点改成「左侧 / 居中」二选一；宽度用同一套 0~100 滑块；垂直内缩去掉 |
| 旧入口 | 只保留「启动时最小化」与「托盘左键单击 / 双击动作」到「通用」节；配置导入导出去掉 |
| 图标 | exe 图标与托盘图标都换 `barwright.ico`；产品名与 `OriginalFilename`（`随影ShadeBar_v1.5.6.exe`）不变 |

**删掉了什么**

- `crates/shadebar-app/src/{app.rs, render.rs, window.rs}` 与整个 `src/ui/`
  （`mod.rs` / `i18n.rs` / `layout.rs` / `theme.rs` / `widgets.rs` / `pages/`）。
  旧 Win32 自绘窗口、实时预览、诊断页、诊断包导出、配置导入导出、剪贴板与
  `DiagView` 采样线程一并删除；**没有保留第二套窗口实现**。
- `ipc_server.rs` 只剩窗口类名 `ShadeBar.MainWindow`（第二实例激活仍按它找窗口）。
- `Cargo.toml` 增加 `wb-ui` 依赖；随影现在与栏匠共用同一套 Tauri 窗口与前端的
  `main` / `settings` 两页。

**新增的装配层（`crates/shadebar-app/src/ui.rs`）**

- `Runtime` 持有 50 项配置 + 着色服务，托盘与窗口线程共用一把锁；开关命令只有
  `Key` 一条转换路径，未知 ID 一律拒绝。
- 颜色节与栏匠逐项一致：基本（总开关 / 采样间隔）、配色（四组暗底/亮底 + 正常态
  不透明度）、判定区域（粒度 / 强制方向 / 三个区，图标区宽度与起点按需显示）。
- 通用节：开机自启、启动时最小化、关闭窗口时、托盘左键单击 / 双击。
- 外观节：橙 / 蓝 / 绿 / 紫主题色；关于节由 `wb-ui` 统一渲染，数据目录可「打开」。
- 生产映射保留随影旧口径：S-10 的 `1 = 一律浅色 / 2 = 一律深色`（与栏匠相反，
  不能照抄栏匠的 `choice_value`）；S-20 写 `0`（左）/ `25`（居中）。

**配置（`config.rs`）**

- 项数 **49 → 50**，主题色 `S-61` 追加在末尾（默认 0 = 橙）；旧 49 项文件读回时
  尾部补默认值，数组下标不错位。
- `S-21` 图标区宽度范围改为 `0~100`（默认 84），与栏匠同口径。
- 删掉只服务旧窗口的 `Group` / `ControlKind::Button/ReadOnly` 文案 / 标签 / 选项表 /
  `to_engine_config` / 导入导出 / `Lang`；保留键、默认值、范围与规范化。
- `S-11`（持续跟随壁纸）不再影响运行：运行期固定 `follow = true`。
- `S-30~S-33`（元素开关）不再参与掩码：掩码只由 S-48~S-50 三个判定区决定。

**进程与托盘（`main.rs` / `tray.rs`）**

- 单实例 → 宿主窗口 → 托盘 → 消息循环的主干不变；窗口第一次打开时创建，之后
  关闭只是隐藏。`--ui` 直接打开设置页；第二实例激活走同一条打开路径。
- 托盘图标优先取 exe 的 `1 ICON "barwright.ico"` 资源（16×16），取不到才回退到
  旧的 A·对分程序生成图案。
- 左键单击 / 双击保持旧语义；双击动作不是「无操作」时，单击会等一个系统双击窗口
  再执行（令牌作废旧定时器），不会出现"双击同时触发单击与双击"。
- 托盘 tip 不再显示"降级"状态：诊断链路已删除，没有可靠的降级信号，不再假装有。
- `engine/` 保留（`--verify` 仍用它取证），但运行期不再起第二套采样线程。

**验证与门禁**

- `cargo test --release --workspace`：**354 passed / 0 failed / 1 ignored**
  （旧窗口删除带走约 60 条 UI/渲染测试，新装配层补回 17 条）。
- `cargo clippy --workspace --all-targets` 0 error、0 warning（旧窗口删除后
  clippy 警告一并清零）。
- `powershell -File build.ps1 -Product shadebar`：五项门禁全绿；体积
  **3264.5 KB（3342848 B）**，硬上限 4096 KB；`A-26` no-en 对照 delta 0 B。
- 未截图、未启动 GUI 验收：按用户规则，界面由用户双击
  `2. 随影ShadeBar一键启动预览.bat`（已改为带 `--ui`）自行查看。
- **版本判定：不升版本**（C 组内实现；0.4.0 留到 E 组，届时按 MINOR）。

### 2.27 D 组：深色模式 + 键盘可达 + 清理英文死代码（2026-12-01，本地提交 `1782c9f`，**已验收**）

用户 2026-12-01 对 D 组的修正与拍板：

| 议题 | 结论 |
|---|---|
| 双语 | **取消双语**，界面默认简体中文；原 D 组的双语范围作废 |
| 深色模式 | 跟随系统 + 手动覆盖：三选一「跟随系统 / 浅色 / 深色」，默认跟随系统，放在「外观」节并持久化 |
| 键盘可达 | 本组只做两项：`Ctrl+F` 聚焦设置页搜索、`Esc` 关弹窗或按「关闭窗口时」关窗口；Tab 顺序与方向键切节不做 |
| 删除英文 | 只清死代码与构建项：`resources/lang`、`no-en` 特性、`release-no-en` 对照构建与 `build.ps1` 的 A-26 门禁；品牌名、MIT、GitHub 地址保留 |

**配置（两个产品各追加一项，旧配置兼容）**

- 随影 `config.rs`：项数 **50 → 51**，新增 `S-62`（下拉 0/1/2，默认 0 = 跟随系统）。
- 栏匠 `settings.rs`：新增 `ITEM_THEME`（追加在 `ITEM_CLOSE_ACTION` 之后），默认 0。
- 两端都只做「缺项取默认」，不迁移、不改旧下标；旧文件（随影 50 项 / 栏匠更早）读回时
  `S-62` / `ITEM_THEME` 取跟随系统，其余值逐项不变。
- 外观节卡片由「主题色」改为「窗口配色」，两行：`强调色`（原四预设）+ `明暗模式`。

**共享窗口（`wb-ui`）**

- `Model` 增 `theme: String`（`follow` / `light` / `dark`，默认 `follow`），装配点用
  `with_theme()` 带入；`json_shape_is_stable` 锁住字段。
- 前端用 `matchMedia("(prefers-color-scheme: dark)")` 把 `follow` 解析成实际明暗，
  系统切换即时跟随；`data-theme` 只输出 `light` / `dark`。
- 原生标题栏用 `getCurrentWindow().setTheme()` 同步：跟随系统传 `null`，锁定档传具体值。
- 样式表把悬停 / 按钮 / 滚动条 / 关闭态开关 / 遮罩色抽成变量，新增 `[data-theme="dark"]`
  覆盖（暖深灰，不用纯黑冷黑）；四套强调色各补深色下的文字色与浅底强调块。

**键盘**

- 新增 Tauri 命令 `ui_request_close`：按 `UiHost::close_action()` 隐藏或请求退出，
  与点右上角 × 同一条策略。
- `Esc`：有二次确认弹窗时只关弹窗；否则按上面的关窗策略处理。
- 设置页 `Ctrl+F` / `Cmd+F`：阻止浏览器默认查找，聚焦并选中搜索框。
- 其它控件保持原生键盘行为，不重写 Tab 顺序。

**删除的英文死代码与构建项**

- `resources/lang/en-US.tsv`、`zh-CN.tsv`：C 组删除旧 i18n 后已无任何代码引用。
- `shadebar-app` 的 `no-en` 特性、根 `Cargo.toml` 的 `[profile.release-no-en]`。
- `build.ps1` 的 A-26 对照构建、体积差断言、`-SkipVerify` 文案里的 no-en 部分；
  保留 verify 产物与五项门禁，`BUILD OK` 文案改为「formal + verify」。
- README 的「内嵌双语文案（lang/*.tsv）」已删；配置项数改为 51，外观节补明暗模式与
  键盘快捷方式说明。

**验证与门禁**

- `cargo test --release --workspace`：**359 passed / 0 failed / 1 ignored**
  （C 组 354 + 新增 5：随影明暗 2、栏匠明暗 2、栏匠配置往返 1）。
- `cargo clippy --workspace --all-targets`：0 error；既有 `dead_code` 警告未清、本轮零新增。
- `npm --prefix crates/wb-ui/ui run build`：通过，`ui/dist` 已入库。
- `build.ps1 -Product shadebar`：五项门禁全绿，体积 **3269.5 KB**（比 C 组 +5 KB，来自
  明暗逻辑与深色样式）；输出已无 no-en 产物。
- `build.ps1 -Product barwright`：五项门禁全绿，体积 **3310 KB（3389440 B）**，NSIS 安装包
  与校验和照常生成。
- 未截图、未启动 GUI：按用户规则，深色与键盘由用户双击预览 bat 验收。

**版本判定：不升版本**（D 组内实现；此为用户可见新功能，0.4.0 发布时按 MINOR）。

### 2.28 G1 组：窗口框架与左栏（2026-12-01，本地提交 `3631be6` + 验收修正 `f889135`，**已验收**）

用户本轮 17 条改动中的 G1（条目 1 / 2 / 9 / 10 / 11）。

| 条目 | 做法 |
|---|---|
| 1 标题栏 | 关原生装饰（`window.rs` 的 `.decorations(false)`），前端自绘 40px 标题栏：左侧 logo + 产品名 + `vX.Y.Z`，右侧最小化 / 最大化（最大化后变还原）/ 关闭；整条可拖动、双击最大化、窗口四边仍可缩放 |
| 2 左下角小字 | 删除 `.rail-foot-name`，功能页左下角只剩「设置」入口 |
| 9 设置图标 | `GearIcon` 换成 PointHub `IconGear` 同款几何（24 网格、中心圆 r=3、1.8 描边），显示尺寸仍 16 |
| 10 设置页品牌 | 左栏品牌块整体移除；标题栏左侧只在功能页显示品牌，设置页留空（仍可拖动） |
| 11 返回位置 | 设置页左栏顶部依次「返回」→ 搜索 → 导航；功能页无「返回」 |

**共享窗口（`wb-ui`）**

- `window.rs`：`WebviewWindowBuilder` 增加 `.decorations(false)`；`title` 保留（任务栏 / Alt+Tab 读它）。
- `capabilities/default.json`：新增 `core:window:allow-start-dragging` /
  `allow-internal-toggle-maximize` / `allow-minimize` / `allow-toggle-maximize` /
  `allow-is-maximized`；仍是白名单最小权限，不开放文件系统 / 网络 / 对话框。
- 前端 `TitleBar`：拖动用 `data-tauri-drag-region`，双击最大化交给 Tauri 内置行为
  （自己再监听 double click 会切换两次、看着没反应）；关闭复用 `ui_request_close`，
  遵循「关闭窗口时」设置；加载态也渲染标题栏，避免加载中窗口既不能拖也不能关。
- 最大化状态用 `onResized` + `isMaximized()` 同步按钮图标。
- 样式：标题栏底色 `--rail`、底部 1px `--line`，与左栏连成一体；窗口按钮 46×40，
  hover 用 `--hover`，关闭 hover 按系统惯例 `#c42b1c` 红底白叉。
- 删除 `.brand*`、`.rail-foot-name` 规则，新增 `.rail-top`（返回 + 搜索容器）。

**验证与门禁**

- `npm --prefix crates/wb-ui/ui run build`：tsc 与 vite 均通过，`ui/dist` 已同步。
- `cargo test --release --workspace`：**359 passed / 0 failed / 1 ignored**（与 D 组基线一致，本组无逻辑改动）。
- `cargo clippy --workspace --all-targets`：0 error（按项目既有门禁）。
  注：额外加 `-- -D warnings` 会把既有测试代码与 build script 的风格 lint 升级为 error，
  与本组改动无关，门禁口径不变。
- `build.ps1 -Product shadebar`：五项门禁全绿，**3271 KB**（D 组 3269.5 KB）。
- `build.ps1 -Product barwright`：五项门禁全绿，**3312 KB**（D 组 3310 KB），
  便携版 / 安装包 / 校验和照常生成。
- 未截图、未启动 GUI：按用户规则，由用户双击预览 bat 自行验收。

**验收修正（同日，提交 `f889135`）**

| 问题 | 原因 | 修正 |
|---|---|---|
| 功能页菜单栏上方的图标 / 中英文名 / 版本号被删 | 把「设置页不显示品牌」误扩大到整块左栏品牌区 | 功能页左栏顶部恢复 `.brand`（26px 图标 + 产品名 + 版本号）；设置页仍不显示 |
| 标题栏品牌进设置页后消失 | `TitleBar` 传了 `showBrand={page === "main"}` | 去掉该开关，标题栏品牌在功能页与设置页都显示 |

现在的布局：功能页 = 标题栏品牌 + 左栏品牌区；设置页 = 标题栏品牌 +
左栏「返回 → 搜索 → 导航」。两项都是对条目 1 / 10 / 11 意图的修正，不改变已拍板结论。

**版本判定：不升版本**（G1 内实现；全部组完成后统一按 SemVer 判定）。

### 2.29 G2 组：托盘与图标（2026-12-01，本地提交 `3e26b8f`，**已验收**）

用户本轮 17 条中的 G2（条目 3 / 15 / 16），并顺带修了预览 bat。

| 条目 | 做法 |
|---|---|
| 3 任务栏图标 | `resources/gen_barwright_ico.py` 所有尺寸都从同一条彩虹裁卡片（原 ≤32px 纯色）；重新生成 `barwright.ico`，两个产品 build.rs 都嵌 `1 ICON`，exe / 任务栏 / 托盘一起更新 |
| 15 左键语义 | 右键始终弹菜单；左键打开主界面，单击 / 双击由设置选择。栏匠新增 `ITEM_TRAY_CLICK`（`app.tray-click`，默认单击），随影追加 `S-63`（旧 S-40 / S-51 保留槽位不参与） |
| 16 右键菜单 | 固定四项：主窗口 / 设置 / 版本号（灰显、不发命令）/ 退出；栏匠删掉原来的合并、隐藏标签菜单项及 `flip_toggle` / `menu_flags` |

**实现细节**

- 双击模式不需要延迟定时器：单击模式下 `LBUTTONUP` 直接打开；双击模式下忽略 `LBUTTONUP`、等 `DBLCLK`。
  随影因此删掉整条 `click_plan` + 令牌定时器代码（`CMD_TRAY_SINGLE_BASE`、`GetDoubleClickTime`、`pending_*`）。
- 随影托盘菜单去掉「开机自启动」项（设置页仍有），菜单 ID 顺延为 0x5100–0x5103。
- 图标验证：16px 帧不透明像素含 144 种颜色（此前小尺寸为纯色，只有个位数），确认渐变生效。
- 预览 bat：两个脚本都在构建前用 PowerShell 关掉 `barwright-app` / `shadebar-app` 与
  `*BarWright*` / `*ShadeBar*` 进程，再构建启动；避免旧进程锁住 exe，也避免两个产品的载荷互顶。

**验证与门禁（按用户新要求：本组未打包）**

- `cargo test --release --workspace`：**358 passed / 0 failed / 1 ignored**
  （移除 3 条旧菜单 / 旧单击语义测试，新增 2 条：栏匠托盘左键往返、随影 S-63 映射）。
- `cargo clippy --workspace --all-targets`：0 error。
- 未运行 `build.ps1`：用户 2026-12-01 要求每组不再打包，收尾统一出包。
- 未截图、未启动 GUI：托盘与图标由用户用预览 bat 验收。

**验收修正（同日，提交 `a0323eb`）**

| 问题 | 根因 | 修正 |
|---|---|---|
| 随影预览 bat 报 `'uild' 不是内部或外部命令`、中文乱码 | 脚本被写成 UTF-8 + LF。cmd 按 ANSI（GBK）读，含中文的注释行会错位；短换行 LF 又让整行命令被截断，`cargo build` 只剩残片 | 两个 bat 改为**纯 ASCII 注释 + CRLF**（实测非 ASCII 字节 = 0，CRLF 计数 = LF 计数） |
| 任务栏图标不是渐变 | exe 资源图标已确认渐变（32px 帧 401 种颜色）；但任务栏按钮读的是**窗口图标**（`WM_SETICON`），此前没显式设置，退回默认图标 | `window.rs` 建窗后 `set_icon(Image::from_bytes(resources/barwright-icon.png))`；`wb-ui` 开启 `image-png` 特性。窗口图标与左上角 logo 同源 |
| 附带提醒 | 验收时若还看到旧图标，先确认跑的是新构建（预览 bat 已修复），必要时重启资源管理器刷新图标缓存 | — |

**验收修正（第二轮，提交 `9b54690`）**

| 问题 | 根因 | 修正 |
|---|---|---|
| 启动后第一个页面是设置页 | 预览 bat 分别用了 `--settings`（栏匠）与 `--ui`（随影）——这两个参数本来就是"打开设置页"；窗口首屏由启动参数决定 | 两产品新增 `--main`（打开功能页），两个预览 bat 改用它；`--settings` / `--ui` 保留给快捷方式 |
| 两个 bat 步骤数不同（4 步 vs 3 步） | 栏匠多一步"检查载荷 DLL"，随影缺这一步，但随影的 build.rs 同样依赖该 DLL | 随影补齐检查；两个脚本统一为四步，连文案与失败提示都一致；仍为纯 ASCII + CRLF |

- 验证：两个 bat 均为 4 个 `echo [` 步骤、45 行、非 ASCII 字节 0；
  `cargo test --release --workspace` 358 passed / 1 ignored，`cargo clippy` 0 error。

**版本判定：不升版本**（G2 内实现；全部组完成后统一按 SemVer 判定）。

### 2.30 G3 组：颜色自适应（2026-12-01，本地提交 `b74e774` + `8471a4f`，**已验收**）

用户本轮 17 条中的条目 4–8。实现前确认了两处取舍：条目 5 **保留**「判定粒度」并修好
全局模式（不是删除）；条目 7 **交换**行序（不透明度在上），两者没有禁用关系。
另按用户补充：图标区关闭时，宽度与起点**不再折叠**，改为灰显禁用。

| 条目 | 根因 / 做法 |
|---|---|
| 4 指示条重开不立刻改色 | 关闭图标区时载荷把正常态 `Fill` 换回系统画刷，但共享画刷缓存 `g_sharedIndBrush / g_sharedIndColor` 没清；重开时 `EnsureSharedBrush` 命中失效句柄，`SetBrushProp` 静默失败。改为还原后先回色、再 `ResetSharedBrush()`；正常态写失败时重建画刷重试一次 |
| 5 判定粒度疑似没用 | 核查结论：全局分支存在，但 `run_loop` 每拍新建 `RegionJudge`，EWMA 与迟滞记忆全丢、迟滞带内一律判暗。改为跨拍复用 `j_global`，`cfg.mode` 变化时重置 |
| 6 强制配色方向无意义 | 删除下拉、`FORCE_OPTIONS`、`PolicyCfg.force` 与强制端色分支；`ColorSettings` 的槽位**保留并恒写 0 / 读取忽略**（`TOTAL_COUNT` 不变，旧配置不会错位；随影 S-10 同理） |
| 7 行序 | 「正常态指示条不透明度」移到「正常态指示条」上面；其余顺序不变 |
| 8 总开关联动禁用 | `wb-ui` 的 `Toggle` / `Field` 新增 `enabledWhen`（开关 ID 列表，`visibleWhen` 只管显隐）；前端 `SectionView` 机械计算禁用并加 `row-disabled`，控件用原生 `disabled`。两产品颜色节除总开关外全部接线 |
| 补充 | 图标区宽度 / 起点去掉 `shown_when`，改为 `enabled_when("color.enabled") + enabled_when("color.region-icons")`：始终显示，总开关或图标区关闭时禁用 |

**实现细节**

- 载荷：`ApplyColors` 新增 `indRestored` 标记，还原分支置位；循环后把旧共享画刷改回
  `g_restore.indNormal` 再丢弃缓存。正常态分支的 `shared` 改为可重赋值，失败时
  `ResetSharedBrush()` → `EnsureSharedBrush()` → 再写一次。
- 全局判定：`j_global` 与 `last_mode` 放在 500 ms 循环外；切模式清空平滑记忆。
- `enabledWhen` 用列表而不是单值：图标区参数需要「总开关 **且** 图标区都开」才可调。
- 前端构建产物 `crates/wb-ui/ui/dist/` 已同步更新并入库。

**验证（按用户要求：本组未打包）**

- `bash payload/build.sh`（Git Bash + MSVC）：`payload/build/ShadeBarTap.dll` 重建成功，
  **243712 B**；静态 CRT，无 `VCRUNTIME / MSVCP` 依赖。
- `npm --prefix crates/wb-ui/ui run build`：成功（tsc + vite）。
- `cargo test --release --workspace`：**360 passed / 0 failed / 1 ignored**
  （wb-recolor 23 → 25：新增「全局判定同侧」与「旧 force 槽位被忽略」；
   shadebar-app 79 → 78：删除 force 下拉测试、新增“该下拉已消失”测试）。
- `cargo clippy --workspace --all-targets`：0 error。
- 未运行 `build.ps1`：收尾阶段统一出包。未截图、未启动 GUI：由用户双击预览 bat 验收。

**验收步骤**

1. 开自适应 → 关「图标区」→ 再打开，正常态指示条应**立刻**变成自适应色。
2. 「判定粒度」切「全任务栏统一」，判定应平滑跟随三区平均亮度，不再拍一下就翻。
3. 「判定区域」不再有「强制配色方向」；旧配置选过一律深 / 浅的升级后自动判定。
4. 配色节顺序：不透明度 → 正常态指示条 → 选中态指示条 → 托盘图标 → 时间日期。
5. 关掉总开关，其下全部灰显且点不动；总开关仍可操作；重开恢复。
6. 关掉「图标区」，其宽度与起点仍显示但灰显不可调；重开恢复。

**版本判定：不升版本**（G3 内实现；全部组完成后统一按 SemVer 判定）。

**验收结果**：2026-12-01 用户回复「没问题」，条目 4–8 与补充项全部通过。

### 2.31 G4 组：设置内容调整 + 两产品设置统一（2026-12-01，**已验收**）

用户 G4 六条：① 关于页删除数据目录（与通用页重复），子标题「版本与路径」改名；
② 外观「窗口配色」改为「主题」（跟随系统 / 浅色模式 / 深色模式 / 自定义），原「强调色」
并入自定义且只在自定义时可编辑，自定义五色橙 / 粉 / 绿 / 蓝 / 紫；③「开机自启」改名
「开机自启动」并默认开启；④「源码」→「GitHub 仓库」，「反馈」→「问题反馈」；
⑤ 作者改为「毅One」；⑥ 两产品设置项统一，今后设置必须共用同一份代码。

实现前用户确认：栏匠也增加「启动时最小化」；数据目录两产品都展示、都可更改，默认 =
exe 所在目录；自定义主题固定浅色底，不随系统明暗；自启只改默认值，存量显式为「关」的保持关。

| 条目 | 做法 |
|---|---|
| 1 | `AboutView.tsx` 删数据目录行与「打开数据目录」按钮；子标题改「版本与作者」；`SectionId::About.subtitle` 改「版本、作者与许可。」 |
| 2 | `SectionId::Appearance.subtitle` 改「主题与强调色。」；通用卡片改名「主题」：第一行主题四选一，第二行强调色五选一；`Field` 新增 `choiceWhen`（按另一个下拉的当前值灰显），强调色行在 `theme != custom` 时灰显；前端 `custom` 固定 `data-theme=light`、非自定义 `data-accent=system` |
| 3 | 共享默认 `DEFAULT_AUTOSTART = true`；栏匠缺项取开、显式 0 保持关；随影 S-02 默认改 1 |
| 4/5 | 关于页文案「GitHub 仓库」「问题反馈」，作者 `毅One` |
| 6 | 新增 `crates/wb-ui/src/app_settings.rs`：键常量、`CloseAction / TrayClick / ThemeChoice / Accent`、选项构造函数、默认值与 `app_group / appearance_group` 卡片构建器；两产品的通用 / 外观卡片与选项表全部改为复用 |
| 附 | 栏匠新增「启动时最小化」（`ITEM_START_MINIMIZED` 追加在尾部）；数据目录策略迁到 `crates/wb-shell/src/storage.rs`，两个产品只传 `Policy { registry_subkey, log_file }`；随影首次启动会把 `%LOCALAPPDATA%\ShadeBar` 的配置迁到 exe 目录 |

**兼容与细节**

- 强调色**落盘下标保持旧映射**（0 橙 / 1 蓝 / 2 绿 / 3 紫），粉色只追加下标 4；
  下拉展示顺序（橙 / 粉 / 绿 / 蓝 / 紫）与落盘顺序分离，老配置不会变义。
- 栏匠位置数组 `ITEM_START_MINIMIZED` 追加在尾部；老配置缺项取新默认，不迁移。
- 随影数据目录默认从 `%LOCALAPPDATA%\ShadeBar` 变为 exe 目录：启动时统一走共享
  `storage::prepare()`，旧目录只迁 `config.json` 并尽力清理；注册表指针
  `HKCU\Software\ShadeBar\DataDir` 与栏匠 `...\BarWright\DataDir` 互不覆盖。
- 系统风格配色改为 Win11 中性色（浅色底 `#f3f3f3`、白卡、强调蓝 `#0067c0`；
  深色底 `#202020` / 卡 `#2b2b2b`），删除原暖橙底色与 `[dark][accent]` 组合。
- 前端构建产物 `crates/wb-ui/ui/dist/` 已同步更新并入库。

**验证（按用户要求：本组未打包）**

- `npm --prefix crates/wb-ui/ui run build`：成功（tsc + vite）。
- `cargo test --release --workspace`：**374 passed / 0 failed / 1 ignored**
  （wb-shell 43 → 51：共享存储 + 共享更新引擎；
   wb-ui 29 → 36：共享设置定义 + `choiceWhen`；barwright-app 65 → 55、
   shadebar-app 79 → 80：卡片与默认值断言改写，更新内部测试迁到 wb-shell）。
- `cargo clippy --workspace --all-targets`：0 error。
- 未运行 `build.ps1`、未截图、未启动 GUI：由用户双击预览 bat 验收。

**验收步骤**

1. 两个预览 bat 启动后第一页是主界面；设置 →「通用」有 5 行，开机自启动与启动时最小化
   默认都是开。
2. 设置 →「外观」：主题四选一；选跟随系统 / 浅色模式 / 深色模式时是系统中性风格
   （不再是橙底）；选「自定义」后强调色可选橙 / 粉 / 绿 / 蓝 / 紫，底色随之变化；
   主题不是自定义时强调色行灰显但仍在。
3. 设置 →「关于」：没有数据目录行；子标题「版本与作者」；作者「毅One」；
   「GitHub 仓库」「问题反馈」。
4. 「通用」→「数据目录」：两产品默认显示 exe 所在目录；点「更改…」可迁移，
   重启后沿用；随影旧配置（`%LOCALAPPDATA%\ShadeBar`）会自动搬过来。

**版本判定：不升版本**（G4 内实现；全部组完成后统一按 SemVer 判定）。

**验收反馈修正（2026-12-01，第 1 轮）**

用户验收发现 3 个问题，均已修复：

1. 深色 / 自定义主题下右侧内容区仍是浅色：`.app` 只承载了 `data-theme` 变量，
   自身没有铺底色，右侧内容区透明，露出的是 `body`（在 `.app` 之外、拿不到
   主题变量）的浅色底。修法：`.app` 增加 `background: var(--bg); color: var(--ink);`。
2. 随影「关于」没有更新卡片：把更新引擎从 `barwright-app` 迁到 `wb-shell::update`，
   用 `Policy` 参数化 tag / 资产 / 安装标记 / exe 名；两个产品各留一个薄封装。
   随影同时接受历史的 `v1.5.6` 与未来的 `shadebar-v<版本>`；便携版无安装包时
   只提示并打开发布页，不替换文件。启动时后台检查一次。
3. 「检查更新」按钮单独占一行且靠右：改为放在「状态」值右侧、紧跟文字，
   `about-status` 用 flex 左对齐，按钮用 `btn-compact` 压缩高度。

修正后验证：`cargo test --release --workspace` = **374 passed / 0 failed / 1 ignored**
（shadebar 80 + wb-core 108 + wb-shell 51 + wb-recolor 25 + wb-glom 15 + wb-ui 36 +
barwright 55 + doc 3 + 集成 1），clippy 0 error，前端构建通过。

**验收结果**：2026-12-01 用户回复「没问题」，G4 验收通过（含第 1 轮 3 条反馈修正）。

---

### 2.32 G5 组：两产品复核 + 更新 403 + 关于页按钮（2026-12-01，**已验收**）

用户要求复核「随影有、栏匠没有」与「栏匠改了、随影没跟上」的内容；功能差异可保留，
其余内容与代码必须同一份。同时修两个新问题：检查更新 HTTP 403、关于页「检查更新」
按钮被长文案挤到下一行。

**复核结论（先审计，后改动）**

| 面 | 结论 |
|---|---|
| 设置内容 | 颜色自适应（基本 / 配色 / 判定区域）两产品逐行一致；通用 / 外观卡片共用 `wb_ui::app_settings` 的构建器，文案与默认值只有一份 |
| 关于页 | 共用 `AboutView.tsx`；更新卡片、作者、仓库/反馈入口一致 |
| 数据目录 / 自启 / 托盘行为 | 共用 `wb_shell::storage`、`autostart`、`wb_shell::tray`，只有 `Policy` 参数不同 |
| 更新引擎 | 共用 `wb_shell::update`，差异只在 `Policy`（tag 前缀、资产名、exe 名、UA） |
| 允许保留的功能差异 | 栏匠多「任务栏图标」节与两个托盘开关；窗口类名、互斥体、激活管道、数据目录、品牌名、版本号 |
| 发现并修复的遗漏 | 随影命令行仍是 `--ui`、帮助是英文、缺 `--status` / `--check-update`；栏匠 `--settings` 的「同一份内容」没有覆盖到随影 |

**1. 检查更新 HTTP 403**

- 根因：`net::fetch` 只靠 `WinHttpOpen` 的 agent 当 User-Agent，没有显式
  `Accept: application/vnd.github+json`；部分出口 / 代理会直接回 403。旧实现还把
  `服务器返回 HTTP 403：<完整 URL>` 原样塞进界面，看起来像地址本身坏了。
- 修法：`wb_shell::net` 新增 `get_with_headers`，更新检查带 `Accept` 与
  `X-GitHub-Api-Version: 2022-11-28`；API 失败（403 / 超时 / 解析失败）时自动回退
  到 `https://github.com/Yi-One1/BarWright/releases.atom`（无频率限制），从
  `/releases/tag/<tag>` 里取 tag 与发布页，仍按各产品的 `Policy` 过滤。
- 回退路径拿不到安装包地址，因此只提示「请打开发布页下载安装包」，不提供一键安装；
  两个产品共用这段逻辑与文案。
- 两条链路都失败时只显示「无法访问 GitHub（可能是网络或频率限制），请稍后重试。」，
  不再把长 URL 打进界面。
- 实测：`barwright-app --check-update` 与 `shadebar-app --check-update` 均返回
  `up-to-date`，无 403。

**2. 关于页按钮布局**

`about-status` 从 `flex-wrap: wrap` 改为 `nowrap`，状态文字放进
`.about-status-text`（`flex: 1 1 auto; min-width: 0`，在自己的列内换行），
按钮组 `flex: 0 0 auto; margin-left: auto` 固定在右侧。长错误文本只会撑高行高，
不会再把按钮挤下去。

**3. 命令行与帮助对齐（顺带补齐的遗漏）**

- 随影 `--ui` 改名 `--settings`（与栏匠同名）；`tools/verify-t03-window.ps1`、
  README 同步改名。
- 随影新增 `--status`（身份 / 版本 / 数据目录 / 互斥体 / 管道 / 着色总开关）与
  `--check-update`；`--help` 改为中文，结构与栏匠相同。
- 新增单测：帮助必须列出全部参数；`--status` 必须答出身份、数据目录与着色状态。

**验证**

- `npm --prefix crates/wb-ui/ui run build`：通过。
- `cargo test --release --workspace`：**379 passed / 0 failed / 1 ignored**
  （shadebar 82 + wb-core 108 + wb-shell 54 + wb-recolor 25 + wb-glom 15 + wb-ui 36 +
  barwright 55 + doc 3 + 集成 1）。
- `cargo clippy --workspace --all-targets --release`：0 error。
- `cargo build --release --bins` 后实跑两个产品的 `--check-update` / `--status`，输出正常。
- 未截图、未启动 GUI；关于页按钮的实际观感由用户界面验收。

**版本判定：不升版本**（等全部收尾工作后统一按 SemVer 判定；收尾时两产品均按 MINOR 升，
见 §2.33）。

### 2.33 收尾：升版、出包、发版（2026-12-01）

1. **SemVer 判定**：两产品都新增了向下兼容的能力（主题体系、设置项默认值与共享卡片、
   可改数据目录、随影安装包与命令行补齐）→ **MINOR**：随影 1.5.6 → **1.6.0**、
   栏匠 0.3.0 → **0.4.0**；内部库 workspace 1.5.5 → **1.6.0**。
2. **命名统一**：两产品的便携版与安装版都改为 `中文名英文名_v版本号`：
   `随影ShadeBar_v1.6.0.exe` / `_setup.exe`、`栏匠BarWright_v0.4.0.exe` / `_setup.exe`。
   **网上资产名会被 GitHub 滤掉中文**（实测上传后只剩 `ShadeBar_v1.6.0.exe` /
   `BarWright_v0.4.0.exe`），所以更新引擎的 `asset_prefix` 只写英文名；
   安装包匹配规则仍是 `<英文名>_v<版本>_setup.exe`。
3. **安装包补齐**：新增 `installer/shadebar.nsi`（此前只有栏匠有安装包）；
   `build.ps1` 两产品都产出便携版 + 安装版 + `.sha256`（`.sha256` 改为 UTF-8 无 BOM，
   文件名含中文不再变成 `?`）。
4. **全量验证**：`npm build` 通过；`cargo test --release --workspace` 379 passed /
   1 ignored；`cargo clippy --workspace --all-targets --release` 0 error；
   两产品五项门禁全绿。
5. **发版**：tag `v1.6.0`（随影，延续历史形态）与 `barwright-v0.4.0`（栏匠）；
   各自 Release 上传便携版、安装版与两个 `.sha256`。Release notes 见 CHANGELOG 同版本条目。
6. **仓库体检**：提交前扫描 token / 私钥 / 本机绝对路径，`dist/*.exe`、`dist/*.sha256`
   已在 `.gitignore` 中，不进仓库。
7. **dist 清理**：只删本轮构建产生的 `*.new.exe`，历史版本存档全部保留。

### 2.34 版本线统一（2026-12-02）

1. **决定**：两产品共用同一个版本号、同一个 tag、同一个 Release；本次基线 **1.7.0**
   （高于两产品现有版本，保证更新比较成立）。版本统一属发行体系变更，不对应兼容性变化。
2. **代码**：两个 `Cargo.toml` 与 workspace 同步为 1.7.0；栏匠 `POLICY.accept_plain_v`
   改为 `true`，因此同时认 `v1.7.0` 与历史 `barwright-v*`；随影原本就接受 `v<版本>`。
3. **打包与发布**：`build.ps1` 逻辑不变（各读自己的 manifest，版本同号）；一个 tag
   `v1.7.0`，一个 Release，8 个资产（两产品各 便携版 / 安装版 / 两个 `.sha256`）。
4. **升版规则**：此后任一产品有变更，两个产品一起按最高影响级别升版（SemVer 2.0.0）。
5. **迁移**：随影 1.6.0 可自动升级；**栏匠 0.4.0 的旧二进制只认 `barwright-v*`，需手动
   安装一次 1.7.0**，从 1.7.0 起可自动更新。

### 2.35 用户反馈批次（2026-12-02，按组交付，逐组验收）

| 组 | 内容 | 状态 |
|---|---|---|
| G1 | #3 判定粒度为「全任务栏统一」时，其下 5 项分区设置灰显；#4 数据目录改两行式布局 | 已验收 |
| G2 | #5 主页面每页「恢复默认设置」+ 全部恢复按钮在默认状态下置灰 + 栏匠默认值 + 同步 skill | 已验收 |
| G3 | #2 安装器增加「桌面快捷方式」「安装完运行」选项 | 已验收 |
| G4 | #1 退出后任务栏选中态指示条立即还原，无需重启资源管理器 | **已实现，待验收** |

**G4 实现要点**（本地提交，hash 见 `git log`）：
- 根因一（日志实证）：选中态 `Fill` 有多层，**首层是透明覆盖层**（`ReadColorOfBrush`
  读回 `0x00000000`）。旧实现只缓存首层原色 → `indSelected=0` → 退出时选中态还原整段
  被跳过；「按内容兜底」又只改首层，真正渲染的深层留着自定义色。
- 根因二（第二轮验收实证）：载荷运行中会建立新连接，`ResetTreeHandles` 丢弃句柄缓存；
  之后若没有图标处于选中态，退出时 `选中层=0 画刷=0/0`，之前染过的画刷无人还原。
- 根因三（第三轮验收实证）：选中态画刷染色后，即使元素变回正常态，**视觉/合成层仍
  继续引用那个画刷对象**，而它已从当前属性链消失；按元素遍历完全摸不到，退出时
  `选中层=0 正常层=0`，屏幕上仍是白色。
- 最终方案（三路兜底）：①染色前 `RecordBrushOrigins` 按画刷对象逐层记录原色，
  **重连不清空**；②退出时 `RestoreTintedLayersOf` 按内容把选中色残留→选中态原色、
  正常色残留→正常态原色；③仍在选中态的 `SetAllBrushColorsOfProp` 逐层写回；
  ④最后按句柄表直接写回所有染过的画刷。元素自身 `Fill` 槽统一复位为正常态原色。
- 新增 `tools/check_indicator_restore.py`：日志 fixture 自检（含"仅画刷表收回"场景）
  + 源码约定校验。
- 注意：explorer 内已驻留旧载荷时不会重新注入，**验收前需重启一次资源管理器 / 电脑**
  让新载荷生效；此后每次退出都立即还原。

**G3 实现要点**：
- 两个产品的 NSIS 在**完成页**同时提供「创建桌面快捷方式」与「运行」两个复选框
  （都默认勾选），不再单独占一页；
- 快捷方式名：`栏匠BarWright` / `随影ShadeBar`（无空格），卸载时一并删除；
- 静默安装（自动更新）不弹页面：桌面快捷方式**只在原来就存在时重建**，不新增；
- **安装与卸载都先 `taskkill` 结束正在运行的程序**：安装时避免 exe 被占用导致
  "装完还是旧版"，卸载时避免文件占用留下残留；卸载还会清掉 HKCU Run 自启动项；
- 新增 `installer\shadebar.nsi`，注册表 `HKCU\Software\ShadeBar`、程序名
  `shadebar-app.exe`、图标与栏匠统一为 `resources\barwright.ico`、装到
  `%LOCALAPPDATA%\Programs\ShadeBar`；
- 两个安装包已用 makensis 实测编译通过。

**G2 实现要点**：
- `Section` 增加 `atDefaults`：产品按"恢复默认会动的项"逐节比较，数据目录不参与；
- 前端主页面与设置页每个功能节都显示「恢复默认设置」，`atDefaults` 为真或命令在途时置灰；
  「关于」不显示；沿用二次确认；
- **栏匠产品默认值改为用户当前配置**（只属于栏匠，随影不变）：不合并任务栏按钮、
  隐藏标签、颜色自适应开、采样间隔 1000ms、图标区宽度 80%、托盘左键双击；
  `from_values` 的缺项也按栏匠默认补齐；
- skill 同步补充：主页面恢复默认与置灰规则、两行式路径、开关也支持 `choiceWhen`；
  **未写入任何具体默认值**。

**G1 实现要点**：
- `Toggle` 新增 `choice_when`（与 `Field` 同语义），前端开关的禁用判断同时看
  `enabledWhen` 与 `choiceWhen`；
- 两个产品的「判定区域」组里，粒度下方的图标区开关 / 宽度 / 起点 / 托盘区 / 时钟区
  统一加 `color.mode == per-region` 条件；
- 路径行加 `.row-path`：第一行标签 + 说明，第二行路径占满整行 + 按钮；
- 测试：新增 `toggle_choice_when_serializes`，两个产品补「分区行必须受粒度约束」断言。

---

## 3. 关键决策（含理由，勿重新发明）

| 决策 | 结论 | 理由 |
|---|---|---|
| 仓库形态 | **单仓多产品**（一仓、两个 bin crate、两个 tag、两个 Release、各自下载页） | 同步不是被优化，是被设计成不存在——只有一份代码。拆仓/submodule/cherry-pick 都要人工同步，正是要避免的动作 |
| 目录层级 | 两个产品**平级并排**，不套娃 | 套娃会让文件归属说不清，且 `build.rs:32` 靠 `parent().parent()` 推根，多一层直接 panic |
| 改名时机 | 用户已搬目录后一次性做完；GitHub 改名 + 推送已完成 | GitHub 改名自动跳转，star/issue/历史 Release 全保留 |
| 共享层边界 | 壳（托盘/设置页/配置/i18n/日志/注入宿主）全共享；功能模块各自独立 | feature 只依赖 `wb-core` + 契约；`*-app` 是唯一装配点，功能名只许出现在 `main.rs` |
| Feature 契约形状 | `settings()` 返回 `&'static [SettingSpec]`（键 + 中英标签），值类型留到阶段二 | 现在只有一个实现，改契约成本最低；等三个实现再改就要动三个 crate |
| 身份冲突 | 产品身份由 bin 注入，重复 init 同身份幂等、不同身份报错且不覆盖 | 否则两个产品抢同一互斥体（第二个静默退出）并共用配置目录（互覆盖） |
| 版本来源 | 产品版本取各自 `env!("CARGO_PKG_VERSION")`；workspace 版本只管内部库 | 取家族库版本会在库升级时让 exe 名 / About / VERSIONINFO 三处漂移，违反 FR-16 |
| dist 语义 | 已发布件存档，同名不覆盖、新构建另存 `.new.exe` | 原行为会用本地新构建悄悄换掉线上已发布件 |
| exe 比对口径 | **必须用 `tools/compare-exe-builds.py`（内容口径），禁用 `Get-FileHash`** | LTO(fat)+codegen-units=1 会把 .text 整体重排，同样代码搬到不同地址；按位置比误报"改了 99%"，实测体积完全相同、内容只差 0.78% |
| 标识符判据 | PCRE 三段式：注释整段跳过 / 含词字符串报告 / 其余字符串跳过 | 不"剥注释"，字符串里的 `//` 不会被误当注释起点。注释里写产品名必须在 `///` 首行；字符串字面量（含测试样例）一律不许写死产品名或目录名 |
| 验收判据本身 | 每条判据必须能敲出来、能跑过 | 曾有"两次构建 md5 必须相同"这条永远不成立的判据，比没有判据更坏 |
| 证据口径 | 日志/报告保留被否掉的过程结论，不删原记录 | 过程证据比结果更值钱；QA 在第一轮写下的 No-Go 一字未删 |
| 栏匠载荷 | 与随影载荷**分离**：各自数据目录、各自指纹名、独立失败域；**两者共用一个 `ShadeBarTap.dll`** | G5b 时期是两个 DLL，A 组发现同一 explorer 只能有一个 XAML 实时消费者（§2.17），于是隐藏标签并入着色载荷、意愿走 IPC `reserved[3]`。不合并=原生设置，隐藏标签=XAML 写 Visibility，无需二进制 hook（§4.1） |
| 随影既有身份值 | `PRODUCT_NAME`/`APP_ID`/`SINGLE_INSTANCE_MUTEX`/`DATA_DIR_NAME`/`ACTIVATE_PIPE_NAME`/`LOG_FILE_PREFIX` **不得改** | 载荷 DLL 硬编码了 `%LOCALAPPDATA%\ShadeBar\`（`payload/ShadeBarTap.cpp` 拼 `L"\\ShadeBar"`，`ShadeBarIpc.h` 定义 `Local\\ShadeBar.Ipc.v1`）。改一个字节着色链路静默断掉 |
| 夺回事件流 | 新线程 + 新连接名重新 `InitializeXamlDiagnosticsEx`；同一连接 `Unadvise` 后再 `Advise` 必 `E_UNEXPECTED` | 失败线程复用无效；旧连接保持订阅、不退订 |
| 自动重连触发 | 首连 +10 s 兜底；TTB 进程启动 +8 s；`ExplorerTAP` 加载 +2 s（取最早），两次自动重连至少间隔 10 s | 一次性逻辑下 TTB 晚开 4 分钟会再次抢走事件流 |
| 清树时机 | `g_clearOnAdd` 在 `Advise` **之前**置位，失败回滚 | 快照在 `Advise` 内同步投递，晚置位会把整棵树误清 |
| 元素定位 | 按 Name 定位（`TimeInnerTextBlock` 等），只认 `AdaptiveTextBlock` 的 `Base` 层 `InnerTextBlock` | 不依赖符号/偏移/版本；其余层透明或强调覆盖 |
| 指示条状态检测 | UI 线程 250 ms（空闲 1 s）轮询 `ActualWidth` | `OnElementStateChanged` 对指示条不触发 |
| 正常/选中指示条 | 正常态改元素 `Fill`（共享画刷）；选中态改画刷 `Color` | 选中态 `Fill` 被 VisualState 压住 |
| 开机自启 | HKCU Run，不注册 schtasks | 零 UAC |
| 设置页重做 | **旧设置窗口不抽进壳**；栏匠与随影的设置页将统一重做风格 | 用户 2026-12-01 决定。现在把旧页面搬进壳等于搬两遍，等重设计时一次到位 |
| 栏匠图标 | 白圆角底板 + 三卡左上→右下堆叠；整幅彩虹（紫→红）由三卡截取；白色 50px 描边；**卡边长 0.50 / 位移 0.142** | 用户逐轮筛选定稿。必须三卡共享同一条渐变才连续；小尺寸需单独加间距与保底白边 |
| 图标渐变的落点 | 按 `x+y` 精确投影，stops 首尾压在**圆角与白边之内**的可见角上 | 压在包围盒角上等于看不见：三卡有圆角 + 50px 白边，最外那个尖角画不出来。`e4e5d94` 前只见蓝→橙就是这个原因 |
| ≤32px 不画渐变 | 卡内改纯色（取该卡在渐变里的中心色） | 16px 单卡仅约 7px，渐变只是噪点；且三卡在渐变里相邻，铺满后彼此同色、边界消失 |
| 出包门禁 | **两个产品都跑五项**，栏匠不再跳过 Gate 3–5 | 跳过等于门禁半失效。补 `.rc` + manifest + VERSIONINFO 后没有理由再跳；`rc.exe` 缺失直接失败 |
| 栏匠退出行为 | **退出托盘 = 把系统还给原状**：写回 `TaskbarGlomLevel` 原值、删 `glom-unmerge.state`、标签恢复显示；**配置一个字不改** | 2026-12-01 用户裁定按 README 口径统一（此前代码不还原、文档说还原，属缺陷）。配置留着，下次启动重新应用——「退出」是暂时不生效，不是"忘掉设置" |
| 版本 / 验收 | 严格 SemVer；每组实机验收 | 用户长期规则 |
| 窗口技术栈 | **Tauri 2 + React 18 + TS + Vite**，落在 `crates/wb-ui`；前端 `dist` 入库 | 用户 2026-12-01 拍板。要"两个产品同一套窗口" + 能做出 PointHub 那种完成度，手绘 D2D 的工作量是数倍。代价（体积 526 KB→3148.5 KB、窗口开着时多一个 WebView2 进程）见 ADR-0001 |
| 窗口起在独立线程 | 托盘既有消息循环一行不改，Tauri 起在专门线程；**必须调 `Builder::any_thread()`** | 托盘行为已多轮实机验收，不该为塞 WebView 去动它。tao 默认拒绝非主线程建事件循环，漏了这行 release 下整个进程当场消失（踩过） |
| 谁能看到哪些节 | 由 **能力集**（`Capabilities`）决定，装配点填内容，`assemble` 统一排序/过滤/去重 | 两个产品共用一套窗口前端，产品差异必须**只能**通过能力集发生；误传的内容会被丢掉，不会漏到界面 |
| 开关命令语义 | **「设为」不是「取反」**；同一条命令重复发送结果相同 | 取反语义会因网络/界面重试把开关来回拨；`dispatch` 里有反向锁死的测试 |
| 窗口里不放模拟条/预览 | 只看开关，效果去任务栏上看 | 用户 2026-12-01 明确否决："效果本来就在任务栏上" |
| 视觉方向 | 暖中性灰 + 紫 `#7C5CD6`；导航选中态是 2px 紫竖条，不整块染紫 | 与 PointHub 的冷蓝灰/绿强调/高密度表格拉开距离，避免"同一个模子" |
| 托盘菜单命令号 | **新增命令只追加编号**，不重排既有 | 编号随日志与验收记录对账，挪一次就对不上历史（「打开设置」取 4，退出仍是 3） |
| 设置键放哪 | **放进功能 crate**（`wb_recolor::settings`），产品只决定"带不带"与"存哪" | 两个产品共用同一节窗口，键与文案留两份必漂移。这条改写了「功能不认识设置表」的旧分工，理由见 §2.15 |
| 窗口层的开关 ID | **字符串**，不是枚举 | 枚举等于把功能清单写进窗口层；拼错由装配点的 `Key` 枚举兜底，未知 ID 一律拒绝 |
| 着色服务启停 | 关着就停 / 已在跑就热更新 / 没在跑才启动 | 重启线程会让任务栏闪一下原色；`Drop` 里兜底停服务 |
| 新设置项 | **一律追加在落盘数组尾部** | 否则旧配置文件的下标整体错位，用户升级后会发现"我明明关了的开关自己开了" |
| 数据目录默认位置 | **exe 所在目录**，不是 `%LOCALAPPDATA%` | 用户要"删掉文件夹 = 彻底干净"；放 AppData 里删文件夹清不干净 |
| 数据目录指针 | 写注册表 `HKCU\Software\BarWright\DataDir`，不放旧目录里 | 旧目录搬家后要整个删掉，指针放里面会被一起删 |
| 存量数据迁移 | 只搬 `config.json`，其余全部重建；首次启动自动做、不弹窗 | 173 B 的配置重设一遍要很久；dll / 日志 / 状态文件都能自己生成 |
| 更新检查 | tag 前缀 `barwright-v<版本>`，不用 `releases/latest` | 栏匠从未发版，`releases/latest` 现在返回随影 v1.5.6，会误报 |
| 自动更新边界 | 安装版无感替换，便携版只提示不自动换 | 便携版没有安装目录可依附，无承载对象 |
| 安装包 | NSIS（`installer/<产品>.nsi`），两产品都产出便携版与安装版 | 用户口径：自动更新只属于安装版 |
| 资产命名 | 本地/发布说明用 `中文名英文名_v<版本>.exe` / `…_setup.exe`；**GitHub 上的实际资产名会被滤掉中文**（`ShadeBar_v1.6.0_setup.exe`）。更新引擎的 `asset_prefix` 因此只写英文名 `ShadeBar` / `BarWright` | 用户明确说明 GitHub 过滤中文名是正常现象；若按中文名精确匹配，自动更新将永远找不到安装包 |
| tag 形态 | 统一后一律 `v<版本>`（两产品同 tag、同 Release）；历史 tag 保留：随影 `v1.3.0`~`v1.6.0`、栏匠 `barwright-v0.4.0` | 一个 Release 同时含两个产品资产，必须按资产前缀（`ShadeBar` / `BarWright`）区分，`releases/latest` 不可用 |
| 版本线 | 两产品共用家族版本；任一产品变更，两边一起按最高影响级别升版 | 用户 2026-12-02 决定：便于统一 tag 与统一 Release |
| `.sha256` 编码 | UTF-8 **无 BOM**，首行为 `<hash>  <文件名>` | 应用只读第一个空白前的 hash；BOM 会粘在 hash 上导致校验必失败；ASCII 编码会把中文文件名写成 `?` |
| 主题色实现 | 四预设 + CSS 变量（`data-accent`），组件不读当前颜色 | 写死 40 多处颜色引用，切换必漏；变量驱动下新增预设只改一处 |

---

## 4. 待办与已结案调研

### 4.1 栏匠首个功能可行性调研（已结案，勿重做）

完整结论与证据：`docs/spike-glom-feasibility.md`。

- **Q1**：26H2 Build 26300.9974 上切「从不」后 `TaskbarGlomLevel` 由 0 变 2，任务栏立即取消合并。
  映射：**0=始终合并、1=满了合并、2=从不合并**（旧版本文档写反，已订正）。
- **Q2**：ExplorerPatcher（`dxgi.dll` 劫持）与 Windhawk（服务注入 + 符号 hook）仅作原理参考，
  26H2 可用性未核实；本方案两者都不需要。
- **Q3**：`TaskListButton → Grid "IconPanel" → TextBlock "LabelControl"`；写
  `Visibility=Collapsed` 隐藏 8/8、还原 8/8，新开窗口的标签也会自动隐藏。
  **不需要 hook、PDB、特征码扫描。** 前提是同一 explorer 只有一个 XAML 实时消费者（见 §2.10）。
- **Q4/Q5**：XAML 路线与着色同级风险；五步验证已完成，过程与回滚见调研文档 §6。

### 4.2 阶段二：抽共享壳（已完成）

> G1–G5b 是"把栏匠立起来"的那五步，已全部完成。窗口换代之后的工作重新切成 A–E 五组，
> 见 §4.3。本表保留作为历史脉络。

用户 2026-12-01 晚修正的节奏（以此为准）：**加测试 → 测试通过 → 更新相关文档（README / 本文件 / CONTEXT）
→ 本地提交 → 用户验收（附验收步骤与进度）→ 有问题先解决 → 用户说「没问题」才进下一组**。

| 组 | 内容 | 状态 |
|---|---|---|
| G1 | `config.json` 补显式 `schema` 版本字段 | 完成 `9da6ab4`（见 §2.6） |
| G2 | 新建 `crates/wb-shell`，只搬配置存储层（原子写 / 损坏备份 / 数据目录） | 完成 `025062a` |
| G3 | 托盘 + 单实例互斥体 + 激活管道搬入壳 | 完成 `a653684`（见 §2.7） |
| G4 | 日志 + 注入宿主搬入壳；着色抽成 `wb-recolor` | 完成 `dbfa488`（见 §2.8） |
| G5a | `barwright-app` 接壳：单实例 + 托盘菜单 + 配置/日志走壳（无设置页） | 完成 `5299150`（见 §2.9） |
| G5b | `wb-glom` 实功能：不合并（注册表）+ 隐藏标签（独立载荷 + 注入） | 完成 `9b8f646` + 实机修复 `be20cc8`（见 §2.10） |
| — | **设置页面暂不做**：旧设置窗口不搬进壳，等栏匠与随影统一重做 | 用户 2026-12-01 决定 |

要点与红线：

- **落盘形态**：`{"schema":1,"version":N,"values":[...]}`（G1 时为 49 项，随影现为 51 项，见 §2.27）。`schema` = 格式版本，
  `version` = 热重载计数。旧说法「第一步键仍用 `"S-13"`」有误——落盘是**位置数组**，
  没有 `S-xx` 键；不变量是**数组下标与项数不变**。
- `schema 1` = 现行扁平数组；将来切成按功能分节时才升 `2` 并写迁移，格式不变不得凭空加一。
- 迁移防回归：fixture 前后逐项断言；tmp → 改名旧文件 v1 → 改名正式；load 兜底顺序先新后旧最后才判损坏；
  数据目录仍是 `%LOCALAPPDATA%\ShadeBar\`；真机装 v1.5.5 改 5 项后升级逐项比对。
- G5b 后两个 exe 均可常驻，身份门禁（同时运行、日志分目录、互斥体不冲突）已可全跑，见 `docs/00-repo-layout.md` §5。

### 4.3 其它待办

**栏匠发布状态（0.4.0 已发；以下为历史记录）**

- ~~图标接入~~ **已完成**（`e4e5d94`）：`.ico` 已编进 exe，托盘与资源管理器用同一张图。
- ~~exe 无 `.rc` 资源~~ **已完成**（`e4e5d94`）：VERSIONINFO + manifest 已补，
  五项门禁全绿，不再跳过 Gate 3–5。
- ~~无 CHANGELOG 条目与 release notes~~ **已完成**：CHANGELOG 增加「栏匠 BarWright」
  `[0.4.0]` 一节，随 Release notes 发布。
- **仍缺需求与验收基线**（未做）：`docs/01-requirements.md` 只覆盖随影；栏匠没有 FR /
  验收编号，"做完没有"目前靠本文件 §2 叙述。**不阻塞发布**，列为长期改进项。
- **一次性迁移待办**：栏匠 0.4.0 用户需手动安装 1.7.0（旧二进制不认 `v1.7.0`）；
  安装完成后无需再处理。
- 历史产物 `dist\栏匠BarWright_v0.1.0/0.2.0/0.3.0.exe` 与 `BarWright_v0.3.0_portable.exe`
  / `_setup.exe` 按用户决定保留，不删。

**窗口换代（分组 A–E，2026-12-01 起）**

用户 23 条验收意见把窗口工作切成五组，**每组：加测试 → 测试过 → 更新文档 → 本地提交 →
用户验收（附验收步骤与进度）→ 用户说「没问题」才进下一组**。

| 组 | 内容 | 状态 |
|---|---|---|
| A | 任务栏页：节名、合并语义、隐藏标签修复、子标题外移 | ✅ 已验收 `e3551e9` + `3c2b32e`（§2.17） |
| A2 | 颜色自适应页：重排、成对取色、图标区锚点、橙色主题 | ✅ 已验收 `1dc86eb`（§2.18） |
| 修正 | 四条：子标题对齐 / 不透明度改名移位 / 行垂直居中 / 任务栏页小字 | ✅ 已验收 `33dbb44`（§2.19） |
| B1a | 外观节 + 主题色四预设 + 关于页重写 | ✅ **已验收** `f5fb5d8`（§2.22） |
| S1 | 设置页（同一窗口内切换）：功能页瘦身 + 通用/外观/关于 + 开机自启/关窗行为 | ✅ 已验收 `3a32be2` + `a700231`（§2.23） |
| B1b | 数据目录默认改 exe 目录 + 可改 + 迁移 + 删旧目录 | ✅ 已验收 `40dd798` + `9069864`（§2.24） |
| B2 | NSIS 安装包 + 自动更新（安装版无感替换） | ✅ 已验收 `e713664`（§2.25）；安装实机验收留到 0.4.0 发布 |
| C | 随影换新窗 + 删旧窗（约 4500 行）+ 统一图标到 `barwright.ico` | ✅ **已验收** `8c07b30` + `f893741`（§2.26） |
| D | 视觉打磨：深色模式 + 键盘可达（Ctrl+F / Esc）+ 清理英文死代码 | ✅ 已验收 `1782c9f`（§2.27） |
| E | 全量回归 + 升版本 | ✅ 已完成（§2.33） |

**B 组的所有硬问题已拍板并落地**（结论见 §2.20、落地见 §2.24–§2.25）：更新按
`barwright-v<版本>` tag 找版、安装版无感替换 / 便携版只提示、数据目录默认 exe 目录 +
注册表指针 + 只搬 `config.json`、主题色四预设。
**C 组已落地**（§2.26）：随影换用 `wb-ui` 新窗、旧窗口与诊断/预览/导入导出物理删除、
两产品统一图标到 `barwright.ico`；采样专业项按用户拍板与栏匠同口径。


**「通用」节已接**：开机自启与关窗行为已落地（S1）；随影的启动时最小化、托盘单击 / 双击动作已在 C 组并入「通用」。**语言项已在 D 组明确取消**（不做双语，界面固定简体中文）。


**其余待办**

- **Q-1**：`resources/app.manifest` 的 XML 注释残留 `runas` 字样，与「全程不提权」
  表述矛盾；已登记为 v1.5 遗留待办，不阻塞发布，待清理。
- **XAML 消费者共存**：同一 explorer 只能有一个实时诊断连接。栏匠隐藏标签与随影着色同时开启时，
  后连接者接管增量事件流；任务栏重建后先连接者的句柄会失效。**用户 2026-12-01 裁定：
  保持现状、只写文档**（README 已升级为"已知限制"），共存仲裁（错峰重连/共享订阅）不做。
- **副屏**：只处理主任务栏的 `TaskbarGlomLevel`；`MMTaskbarGlomLevel` 未跟随开关。
- ~~栏匠无开机自启~~ **已完成**（S1，§2.23）：`barwright-app/src/autostart.rs` 写 HKCU Run
  的 `BarWright` 值，与随影的 `ShadeBar` 值互不覆盖。
- **载荷卸载**：GlomTap 无法卸载，关闭开关或退出后仍驻留 explorer（按 `labels.state` 待命），
  重启 explorer 后消失；与随影的"载荷副本不清理"是同一类有意设计。
  **注意**：`GlomTap` 已在 A 组停用（§2.17），旧目录里那 6 份废弃 dll 由 B1b 搬家时统一删。
- 悬停高亮块（S-32 / S-34~S-37）：生产载荷尚未实现。
- 多显示器：1.x 只处理含任务栏的主屏。
- 崩溃恢复：`RegisterApplicationRestart` 仅在注释里，未接线（`restart.rs` 不存在）。
- 日志：单文件追加 + 262144 字节轮转，未实现按天切分。
- 载荷副本：`%LOCALAPPDATA%\ShadeBar\ShadeBarTap_v*.dll` 无清理（有意设计）。
- 自启项跟随"最后运行的那个 exe"：从 `target\` 启动过就指回 `target\`。
- 非 TTB 的第三方诊断消费者若在随影自动重连之后才连接，仍需手动哨兵兜底。
- 既有 clippy 风格 warning 约 70 条（dead_code 46 + 风格 lint 若干），**本轮零新增**，未清。
- ~~栏匠没有预览入口~~ **已完成**（`afb4ff3`）：根目录 `1. 栏匠BarWright一键启动预览.bat`
  编译 `target\` 最新代码并直接开设置窗口（`--settings`），不碰 `dist\` 存档；会先清掉
  正在跑的旧实例（含 `dist` 里中文名那份），否则单实例互斥让新进程秒退。与
  `2. 随影ShadeBar一键启动预览.bat` 成对：1 = 栏匠，2 = 随影。**验收时用这个，不用重新打包。**

---

## 5. 踩坑清单（本项目最贵的资产）

| 症状 | 真因 | 处置 |
|---|---|---|
| 冷开机新开程序指示条灰 | 单进程 XAML 诊断只有最后连接者收增量事件；TTB 后连接 | v1.5.5 新连接重连 + TTB 启动触发 |
| 重连后树被清空成 n=1 | 快照在 `Advise` 内同步投递，清树标志置位太晚 | 先置 `g_clearOnAdd`，失败回滚 |
| 自动重连只做一次后失效 | TTB 晚于 10 s 窗口启动 | 改为 TTB 每次启动都重新排程 |
| 新版本没修好旧问题 | explorer 同时驻留多版载荷，旧副本在生效 | 清场；日志格式与源码对不上 = 跑的不是这份代码 |
| 开机后指示条不着色（旧） | 首拍重放 + `Advise` 返 `E_UNEXPECTED` | v1.5.2 起只订阅一次 |
| 一部分指示条永远不亮（旧） | 宿主重复注入拿到失效连接 | v1.5.3 注入前探测存活 |
| 指示条状态切换色滞后 ~2 s | `OnElementStateChanged` 对指示条不触发 | 250 ms 轮询 `ActualWidth` |
| 托盘图标"改了没变" | 只有 `Base` 层 `InnerTextBlock` 可见 | 按父级名收 `Base` 层 |
| 托盘箭头"改了没变"（**误报**） | 箭头一直是白的 | 勿再查箭头 |
| 以为写入成功就生效 | `SetProperty` 返回 `S_OK` 只代表写进去 | 写完回读画刷 `Color` |
| 跑完 `cargo test` 机器着色全失效 | 测试启动真实服务 / 写真实注册表 | 已隔离（`6bd7223` 等） |
| `cargo` 跑很久、一行输出都没有 | ① **等构建目录锁**（上一次 cargo 被超时/中断，孤儿进程还活着）；② 在 AI 工具里**覆盖重建**已有产物时，文件保护服务拦子进程删除/替换，rustc 卡在同步等待（CPU≈0）。两者都不是"编译慢" | 先查残留 `cargo`/`rustc` 并清掉；**不要中途 Ctrl+C 或用超时杀**。**涉及重建的编译交给用户自己的终端跑**（实测 `cargo test --workspace` 12 s 全绿）；工具里只做改代码与文档 |
| `failed to download xxx` 但机器有网 | 加了 `--offline`。本机缓存缺过 `async-channel` 一个包，`--offline` 等于禁止下载 | **不要用 `--offline`**；直接 `cargo test --workspace` |
| 免编译核对单 crate 用例数 | cargo 不好用时 | 直接跑 `target/x86_64-pc-windows-msvc/debug/deps/<crate>-<hash>.exe`，能拿到该 crate 的用例数与失败详情 |
| 曾误判"E 盘 SMR 慢 / 沙箱禁止删文件" | 在错误前提（等锁 + `--offline`）上反复做对照实验，浪费约一小时 | 遇到 cargo 无输出**先查锁、先查是否加了 `--offline`**，再谈别的；不要换目标盘 / 并发 / 沙箱反复试 |
| 日志证据消失 | `payload.log` 262144 字节轮转 | 取证前先归档 |
| `HitTest` 恒 `E_INVALIDARG` | 此 Win11 诊断会话下不可用 | 已否决 |
| 软件在跑、托盘没图标 | 不响应 `TaskbarCreated`；`added` 失败不清零 | 广播补挂 + 失败归零 |
| **打包覆盖已发布件** | `build.ps1` 用新构建覆盖同名 `dist` 文件 | 同名不覆盖、另存 `.new.exe`；已发布原件从 Release 下回并校验 md5 |
| **exe 比对误报 49%** | LTO 重排让代码搬家，按字节位置比 | 用 `tools/compare-exe-builds.py` 内容口径；体积其实一字不差 |
| **验收判据永远不成立** | "两次构建 md5 相同"无视 PE TimeDateStamp | 换四条可执行判据；判据本身也要被验收 |
| **壳层硬编码产品名** | 设置页标题写死"随影 ShadeBar" | 改成 `identity::current().full_name()`；字符串字面量不许写死产品名 |
| **版本号取错来源** | `--version` 读家族库版本 | 统一取产品 crate 的 `CARGO_PKG_VERSION` |
| **大图上只见蓝→橙，看不到紫和红** | 渐变"竖条旋转 45° 再裁中心"把首尾裁到画布外；而且卡片的圆角 + 50px 白边会吃掉最外那个尖角 | 改按 `x+y` 精确投影，并把 stops 首尾压在**可见角**（圆角与白边之内）上，`inset` 之外平涂端色。见 §2.13 |
| **小尺寸没有渐变，只有三块纯色** | 16px 单卡约 7px，渐变在里面只是噪点；三卡在渐变里又是相邻色，铺满后彼此同色、边界消失 | 有意的设计：≤32px 取"该卡在渐变里的中心色"纯色，卡间色差最大。见 §2.13 |
| **打包脚本一跑就停在 `cargo build` 那行** | 脚本第 72 行 `$ErrorActionPreference = 'Stop'`；原生命令的 stderr 只要被**重定向或管道捕获**，PowerShell 5.1 就当成致命错误（cargo 连 `Finished` 都往 stderr 写） | 不要重定向、不要接管道，让脚本往控制台输出；需要留证据时另开机位复制，别在调用处收流 |
| **预览 bat 报 `'f'` / `'compile'` / `'-'` 不是命令** | 文件是 UTF-8 无 BOM + LF，且 `chcp 65001` 写在中文注释之后；cmd 按 GBK 逐行解析时把中文 `rem` 行拆坏 | `.bat` 一律**纯 ASCII + CRLF**（`ef74baa`）；注释用英文，不依赖 `chcp`。改完可用"跳过实际动作"的副本验证解析 |

---

## 6. 环境、命令与限制

### 6.1 构建与测试

```bash
cd "E:\Projects\BarWright"

# 载荷（C++，必须先编，宿主编译期内嵌它）
& 'C:\Program Files\Git\bin\bash.exe' payload/build.sh

# 宿主 / 测试 / 打包
cargo build --release --bin shadebar-app --bin barwright-app
cargo test --release --workspace        # 379 passed, 0 failed, 1 ignored
cargo clippy --workspace --all-targets --release  # 0 error
powershell -ExecutionPolicy Bypass -File build.ps1                  # 随影（便携 + 安装 + sha256）
powershell -ExecutionPolicy Bypass -File build.ps1 -Product barwright  # 栏匠（同上）

# 回归分析（均带 --self-test）
python tools/check_payload_sync.py
python tools/check_reconnect_logic.py --self-test
python tools/check_shutdown_logic.py --self-test
python tools/check_indicator_coldboot.py --self-test
python tools/compare-exe-builds.py      # exe 比对，禁用 Get-FileHash
```

预览：**1 = 栏匠，2 = 随影**。双击 `1. 栏匠BarWright一键启动预览.bat` 验栏匠（重编 `target\`
最新版、直接开设置窗口，不覆盖 `dist\`），双击 `2. 随影ShadeBar一键启动预览.bat` 验随影。
两者都会先清掉正在跑的旧实例，避免单实例互斥让新版秒退。验收时不必重新打包。
`payload/build/`、`dist/verify/`、`dist/compare/` 是构建中间物，不进仓库。

### 6.2 本机硬限制（踩过）

- 工具调用起的 GUI 进程会被回收：启动与断言必须写在同一命令里。
- 截图必须先征得用户同意（用户长期规则）。
- 工具链：VS `D:\APP\VS2026`（MSVC 14.52.37025）、Windows SDK 10.0.26100.0。
- Git 远端 `git@github.com:Yi-One1/BarWright.git`（**SSH 可用；HTTPS 报 `Empty reply from server`**）；
  `gh` CLI 已登录 Yi-One1，用它查 Release / 仓库信息正常；**`curl` 在本机不通**（exit 7）。
- Bash 里不能调 PowerShell（安全策略拦截）；打包要用 PowerShell 工具。
- PowerShell 输出中文路径会显示乱码（编码问题），不影响实际文件。
- dist 版进程名 `随影ShadeBar_v<ver>`，`target` 版是 `shadebar-app`；单实例互斥会让后者启动即退出——测新代码前先按 PID 停旧实例。
- Win+R 不支持 `type` 等 cmd 内置命令。

### 6.3 数据与路径

- 配置：`config.json`（`{"schema":1,"version":N,"values":[51 项]}`；`version` 是热重载计数），
  **默认在 exe 所在目录**；两个产品各自独立
- 数据目录指针：`HKCU\Software\ShadeBar\DataDir` / `HKCU\Software\BarWright\DataDir`
  （设置里改目录后写入；安装目录另见 `InstallDir`，自动更新据此判断安装版）
- 日志：`payload.log`（载荷，带毫秒时间戳，262144 字节轮转）、宿主的 `*-runtime.log`
- 载荷副本：`ShadeBarTap_v<产品版本>_<指纹>.dll`（各释放到自己的数据目录）
- 手动重连哨兵：`%LOCALAPPDATA%\ShadeBar\reconnect.req`（随影历史路径；创建即触发，载荷消费后删除）
- 探针触发：`reconnect.req` 同目录的 `probe.trigger`（只读探针，默认关闭）
- 采样分区：时钟 93–99%、托盘 84–93%、图标区 0–84%

### 6.4 关键参数

- IPC `ShadeBarIpc` **80 字节**；`reserved[0]` 元素掩码、`[1]` 代际、`[2]` 探针触发、`[6]` 载荷活跃计数。
- `SettingKey as usize` 队列位序，新增项只能追加末尾（`SETTING_COUNT`=49）。
- 分项色：S-52/53 正常条、S-54/55 选中条、S-56/57 托盘、S-58/59 时间日期；S-60 正常条不透明度。
- 采样必须用屏幕 DC，不能用窗口 DC；体积随 WebView2 窗口涨到约 3.5 MB（v1.6.0 实测
  3661312 B，硬上限 4096 KB）；`windows` 锁 `=0.58.0`。

---

## 7. 用户偏好（长期有效）

- 语言：简体中文。
- 截图前必须询问并取得同意（保护个人隐私，任何窗口/区域/全屏/录屏都算）。
- 安装软件先问、由用户选路径；删除文件先列清单、说明影响、获授权后再删。
- 版本号严格 SemVer 2.0.0；修 bug 是 PATCH，新功能是 MINOR。
- 每组实机验收，说「没问题」才继续；汇报带任务清单与进度。
- 每组完成后**不要打包**软件；只在收尾阶段统一用 `build.ps1` 出包（本次收尾已完成）。
- 用户自述是外行：解释要给结论和理由，避免术语堆砌；不可逆操作先问。
- 不要替用户判断"这个不重要"；发现问题先说清根因，再给方案。
- 不要用"应该没问题"交差，必须有证据。禁止 emoji 图标。

---

## 8. 证据与文档索引

| 路径 | 内容 |
|---|---|
| `docs/00-repo-layout.md` | 仓库布局与依赖规则**唯一定义**；四条判据、标识符外溢检查、命名沿革、exe 比对口径 |
| `README.md` | 两产品的用户口径；栏匠段已同步为三节窗口与两个开关的真实做法 |
| `CONTEXT.md` | 术语表：**节 / 组 / 子标题 / 行**的定义；卡片上方是子标题、**不再有小字说明** |
| `docs/adr/0001-adopt-tauri-webview2.md` | 窗口技术选型的代价与 `any_thread()` 踩坑 |
| `evidence/stage1-qa.md` | 阶段一验收与两轮复验全过程（原 No-Go 记录保留） |
| `docs/03-recolor-mechanism.md` | 随影改色机制、元素定位表与全部踩坑 |
| `docs/02-architecture.md` | 架构规格（**顶部有历史命名提示**；文中 crate 名为历史命名，现状以 00-repo-layout.md 为准） |
| `evidence/INVESTIGATION-STATUS.md` | 冷开机根因、实证数据与最终结论 |
| `evidence/coldboot-20261127/FINDINGS.md` | 冷开机根因首证（Add 停在 201、ind 恒为 1） |
| `evidence/coldboot-20261127/IVTS-feasibility.md` | 接口论证（含官方来源） |
| `evidence/coldboot-20261127/{before,after}/` | 首轮冷开机前后日志 |
| `evidence/probe*-coldboot-20261127/` | HitTest 探针两轮记录（已否决） |
| `evidence/tap-consume-20261127/` | 唯一消费者 A/B 实证（**本地保留，未入库**，含机器路径） |
| `tools/compare-exe-builds.py` | exe 内容口径比对（禁 `Get-FileHash` 的直接原因） |
