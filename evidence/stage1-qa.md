# 阶段一改造独立验收（第二层 QA）

- 仓库：`E:\Projects\BarWright`，被验收提交：`16dc4fb`（未 push，46 文件 +1195/-171）
- 验收人：mvp-dev-expert-team-qa2（不采信实现者自报，全部自跑）；日期：2026-11-30

## 0. 裁决

**No-Go**（无 P0；2 项 P1 红项 + 3 项 P2 文档项，均为小改，约 1 小时可清）

阻断理由：阶段一唯一的"随影零变化"验收机制——`docs/00-repo-layout.md` §3 的硬门禁「改前先打包记下 `Get-FileHash`，改完再打一次，**两次
hash 必须相同**」——在本改造下被实测证伪；且实现者关于"已用备份还原旧 exe"的自报与工作区实际状态不符。修复清单见 §1。另需澄清：`dist/` 是 gitignore
的本地产物目录，**GitHub Release v1.5.5 已发布件未被污染**（我下载实测 MD5 =
`6DD6DB2237AD7C711B1141FC4A367FDF`，与实现者自报一致）。问题出在工作区那份。

## 1. 红项（阻断项）

| # | 级别 | 问题 | 证据 | 最小修复 |
|---|---|---|---|---|
| R1 | P1 | 工作区 `dist/随影ShadeBar_v1.5.5.exe` 已不是已发布的那份；实现者"用备份还原了旧 exe"不成立 | 实测 MD5 依次为 `484FFCBAB4789ACAB8BB3DC326E287EA`(22:41,改造后构建) -> 我跑 `build.ps1` 后变 `29367C52D9EC0901B20D06D2C1D9BFB4`(23:01)；GitHub Release v1.5.5 实测 `6DD6DB2237AD7C711B1141FC4A367FDF`。三者互不相同 | (1) 用 Release 件覆盖 `dist/随影ShadeBar_v1.5.5.exe`；(2) `build.ps1:281` `Copy-Item $built $distExe -Force` 会用同名新构建覆盖同版本历史产物，须改写目录（如 `dist\rebuilt\`）或加 `-Force` 开关保护历史件；(3) `progress.md` 标注"dist 这份是重构建件，非已发布件" |
| R2 | P1 | 硬门禁「两次 hash 必须相同」在当前构建配置下**永远不可能通过**，本次改造使其第一次被真正触发 | 同一份改造前源码、同机连编两次：MD5 `7F787C64…` vs `E81DA1C4…`，字节级仅差 **2 字节**——PE `TimeDateStamp`（偏移 128）及其副本（偏移 646052）。即构建不可复现；再叠加本次改名导致 LTO 后代码布局重排（改造前后差 346,276 字节 = 49%） | 门禁改为"归一化比对"（排除 `TimeDateStamp` 与校验和），或在链接期加 `--no-insert-timestamp` 使产物可复现。`docs/00-repo-layout.md` §3 同步改写 |
| R3 | P1 | `shadebar-app --version` 打印的是**家族库版本** `wb_core::VERSION`，不是产品自身版本 | `crates/shadebar-app/src/main.rs:64` `use wb_core::{PRODUCT_NAME, VERSION};`，`:190` `writeln!(out, "{PRODUCT_NAME} v{VERSION}")`。改造后 shadebar-app 版本已与 workspace 解耦（显式 1.5.5），而 `wb_core::VERSION` 仍继承 `[workspace.package] version`——将来家族库升到 1.5.6，exe 会打印 v1.5.6 而产物名/VERSIONINFO 仍是 v1.5.5，FR-16/A-16「三处一致」当场破。`wb-core/src/lib.rs:141-143` 自己已写明"产品 exe 应取 `env!("CARGO_PKG_VERSION")`"，但 main.rs 未改 | `main.rs` 改用 `env!("CARGO_PKG_VERSION")`（1 行），同步改 `crates/shadebar-app/src/main.rs` 内 `print_version` / `print_usage` |

P2（不阻断，须一并订正）：
- `progress.md:17`「应全绿（**235 项**：app 136 + core 97 + doc 2，1 ignored）」-> 实测 **250 项**。
- `progress.md:29`「版本号 1.5.5（`Cargo.toml` -> `[workspace.package] version`，唯一来源）」-> 已不成立（见 R3）。
- `README.md:175` 目录树仍写 `crates/shadebar-core/`；全仓 `.md` 共 **59 处**旧路径引用（`docs/02-architecture.md` 31、`docs/spike-report.md` 24、`docs/qa-report.md` 1、`evidence/NFR-03-dual-criteria.md` 1、`README.md` 1）。`.rs/.toml/.ps1/.bat` 零残留。

## 2. A 随影零回归（最高优先级）

| 核查项 | 命令 | 结果 | 判定 |
|---|---|---|---|
| 载荷未动 | `git diff --stat 16dc4fb~1 16dc4fb -- payload/` | 空输出 | 通过 |
| app 源码无逻辑改动 | `git diff -U0 16dc4fb~1 16dc4fb -- crates/shadebar-app/src/ \| grep -E '^[+-]' \| grep -vE 'shadebar_core\|wb_core'` | 仅 1 行：`ipc_server.rs:17` 注释 `shadebar-core::lib.rs` -> `wb-core::lib.rs`。**其余全部为 `shadebar_core`->`wb_core` 纯引用替换；`assert`/`if`/`match` 附近零变化** | 通过（A 节明确结论：**无逻辑改动**） |
| core 源码未动 | 逐文件 `git show 16dc4fb~1:crates/shadebar-core/src/X` 与 `crates/wb-core/src/X` 比对 | `error.rs` **逐字节相同**；`win/mod.rs`、`engine/mod.rs` 各差 2 行文档；`color/engine/*` 0 差异；仅 `lib.rs` 因新增 `identity`/`feature` 模块而变 | 通过 |
| 身份字符串一字未变 | `grep -n "ShadeBar.SingleInstance\|ShadeBar.activate\|\"ShadeBar\"" crates/wb-core/src/identity.rs crates/wb-core/src/lib.rs` | `identity.rs:98` `Local\ShadeBar.SingleInstance`、`:101` `\\.\pipe\ShadeBar.activate`、`:99` `"ShadeBar"`；`lib.rs:150/155/191` 三常量同值，`identity.rs:202` 单测逐字比对 | 通过 |
| 数据目录未改 | `crates/shadebar-app/src/config.rs:592` | `PathBuf::from(base).join(wb_core::DATA_DIR_NAME)`，`DATA_DIR_NAME = "ShadeBar"` -> `%LOCALAPPDATA%\ShadeBar\` | 通过 |
| 未 init 不变 BarWright | `grep -rn identity crates/shadebar-app/src/` | 随影进程**完全不调用** `identity::init`，`current()` 恒返回 `SHADEBAR`（`identity.rs:185`） | 通过 |
| 测试未删未改 | `#[test]` 计数 before/after | app 159->159；core 97->103（+6）；新增 barwright-app 5、wb-glom 3 | 通过 |
| **测试数（我独立跑）** | 改前：`git worktree` 检出 `16dc4fb~1` 跑 `cargo test --release --workspace`；改后：同命令 | 改前 **235 passed / 0 failed / 1 ignored**（app 136 + core 97 + doc 2）；改后 **250 passed / 0 failed / 1 ignored**（barwright-app 5 + shadebar-app 136 + wb-core 103 + wb-glom 3 + doc 3） | 通过 |

## 3. B 双产品身份不冲突

| 核查项 | 命令 | 结果 | 判定 |
|---|---|---|---|
| 身份断言覆盖面 | `crates/wb-core/src/identity.rs:217` `products_never_share_runtime_resources` | 断言 6 项：`mutex`(:219)、`data_dir`(:220)、`activate_pipe`(:224)、`app_id`、`log_prefix`、`full_name` —— **mutex / data_dir / activate_pipe 三项全覆盖** | 通过 |
| 随影逐字闸门 | `identity.rs:201` `shadebar_identity_matches_legacy_constants` | 8 个字段与 `lib.rs` 旧常量逐字比对 | 通过 |
| init 幂等 | 临时用例（`crates/wb-core/tests/tmp_qa_identity_probe.rs`，跑完已删） | `init(SHADEBAR)`->Ok；再 `init(SHADEBAR)`->Ok（幂等，`identity.rs:160` 用 `core::ptr::eq`） | 通过 |
| init 拒绝切换且不覆盖 | 同上 | `init(BARWRIGHT)`->`Err(InitError{existing:SHADEBAR, requested:BARWRIGHT})`，报错文案「身份已被绑定为 随影 ShadeBar，无法改为 栏匠 BarWright」；随后 `current()` 仍为 `随影 ShadeBar`（`identity.rs:158-177`） | 通过 |
| 两产品判定管道不同 | `identity.rs:245` | `\\.\pipe\ShadeBar.12345` vs `\\.\pipe\BarWright.12345` | 通过 |

## 4. C 两个 exe 真实可跑（`cargo build --release` 后实测退出码）

| 用例 | 退出码 | 输出 | 判定 |
|---|---|---|---|
| `barwright-app --version` | 0 | `栏匠 BarWright v0.1.0` | 通过 |
| `barwright-app --status` | 0 | 数据目录 `C:\Users\...\Local\BarWright\`；互斥体 `Local\BarWright.SingleInstance`；激活管道 `\\.\pipe\BarWright.activate`；`功能 glom : 不合并与隐藏标签 —— 需要 explorer 二进制补丁，阶段二实现`（四项齐且正确） | 通过 |
| `barwright-app --bogus` | **2** | stderr「未知参数：--bogus」+ 帮助 | 通过 |
| `barwright-app --help` | 0 | 帮助全文 | 通过 |
| `barwright-app`（无参数） | 0 | 等同 `--help` | 通过 |
| `shadebar-app --version` | 0 | `随影 ShadeBar v1.5.5` | 通过（但来源有 R3） |
| `shadebar-app --bogus` | 2 | — | 通过 |

## 5. D 依赖方向（机械判据）

| 核查项 | 命令 | 结果 | 判定 |
|---|---|---|---|
| 随影不碰 wb-glom | `cargo tree -p shadebar-app \| grep -c wb-glom` | `0`（树 = shadebar-app -> wb-core -> windows） | 通过 |
| 栏匠不碰着色 | `cargo tree -p barwright-app` | = barwright-app -> wb-core、wb-glom；无 `shadebar-app`、无 `recolor`、无 `UI_Xaml` | 通过 |
| wb-core 不认产品 | `grep -rn "随影\|栏匠\|ShadeBar\|BarWright" crates/wb-core/src/` | 命中 5 个文件：`identity.rs`（预期内）、`lib.rs` 旧常量与注释（允许）、**`error.rs:19`（文档注释）、`error.rs:321`（`#[cfg(test)]` 内硬编码路径 `C:\Program Files\ShadeBar`，历史文件本次未改）、`win/mod.rs:24/50/148`（文档注释 + `#[cfg(test)]` 往返用例，本次未改）、`feature.rs:18`（本次新增文件的一行文档注释）** | 通过（严格判据下 `feature.rs:18` 属 P3 偏差；`error.rs`/`win/mod.rs` 为未改动的历史文件，不构成"新增耦合"） |

## 6. E 出包脚本与产物

| 核查项 | 命令 | 结果 | 判定 |
|---|---|---|---|
| 栏匠出包 | `powershell -ExecutionPolicy Bypass -File build.ps1 -Product barwright` | 退出码 0；`BUILD OK (formal gates green)`；产物 `dist\栏匠BarWright_v0.1.0.exe`（229888 B）存在；Gate 1/2 绿，Gate 3/4/5 `[skip]`（阶段一无资源，符合脚本设计） | 通过 |
| 随影出包 | `powershell -ExecutionPolicy Bypass -File build.ps1` | 退出码 0；`BUILD OK (formal + verify + no-en gates all green)`；产物 `dist\随影ShadeBar_v1.5.5.exe` 存在；五项门禁 formal/verify/no-en 全绿；A-26 双语差 9216 B（≤40 KB） | 通过 |
| **MD5 比对** | `Get-FileHash dist\随影ShadeBar_v1.5.5.exe -Algorithm MD5` vs 自报 `6dd6db22…` | 工作区实测 `484FFCBAB4789ACAB8BB3DC326E287EA`（**≠** 自报）-> 我跑 build.ps1 后再变 `29367C52D9EC0901B20D06D2C1D9BFB4`。**GitHub Release v1.5.5 资产实测 `6DD6DB2237AD7C711B1141FC4A367FDF`（= 自报，已发布件未被污染）** | **不通过 -> R1** |
| 已发布件是否被污染 | `gh release download v1.5.5` 后取哈希 | SHA256 `A9DB6C464DCA3E14A3B857740BE64A31032047FA7A14A1732E9F8D94D62BCA1D`，与本地任何一份均不同 | 未污染（澄清项） |
| 字节级归因 | Python 逐字节比对三份 exe | 已发布 vs 改造前本地构建：**仅 2974 字节差**（PE 时间戳 2 + 校验和 + worktree CRLF 换行），清单资源**逐字节相同** -> 改造前源码等价于已发布件；已发布 vs 改造后：**343,318 字节差（49%）** -> 改名经 LTO 后使随影二进制整体重排 | 见 R2 |
| 构建可复现性 | 同一源码同机连编两次 | 仅 2 字节差（`TimeDateStamp`），MD5 却不同 | 门禁失效 -> R2 |

## 7. F 文档与状态一致性

| 文件 | 不符表述 | 与代码实测 | 级别 |
|---|---|---|---|
| `docs/00-repo-layout.md:63` | 「`crates/wb-core/src` 里搜 `ShadeBar`、`BarWright`，只允许命中 `identity`」 | `ShadeBar` 还命中 `lib.rs`/`error.rs`/`win/mod.rs`（共 10 处），该机械判据按字面执行必然失败 | P2 |
| `docs/00-repo-layout.md:81` | 要求 `Feature` 契约含 `settings()`（本功能设置段与默认值）与启停入口 | 实现的 trait 只有 `id()`/`display_name()`/`availability()`（`wb-core/src/feature.rs:52-59`），**无 `settings()`** | P2 |
| `docs/00-repo-layout.md:150` | 身份门禁「同时启动两个 exe，**两者都必须常驻**，任一退出即说明 identity 没接上」 | `barwright-app` 是纯 CLI，无参数时打印帮助后以 0 退出，**阶段一永远不可能常驻**，该条在阶段一不可执行 | P2 |
| `docs/00-repo-layout.md:98/103` | `engine/` ~3800、`ui/` ~3600；且「采样、判定…都是着色专用 -> wb-recolor」 | 实测 `shadebar-app/src/engine/` **4260 行**、`ui/` **3944 行**；采样/判定的纯逻辑（`wb-core/src/engine/`，4968 行，含 sampler/judge/mask）**早已在 wb-core**，与本文 L16「wb-core = 纯逻辑：采样/判定/颜色」自相矛盾 | P2 |
| `progress.md:17` | 「应全绿（**235 项**）」 | 实测 250 项 | P2 |
| `progress.md:29` | 「版本号 1.5.5（`[workspace.package] version`，唯一来源）」 | shadebar-app 已改显式 1.5.5；且 `--version` 打印的却是库版本 | P2 |
| `README.md:93` | 「单 exe **672 KB**（688640 B）」 | v1.5.5 实测 701952 B = 685.5 KB；688640 B 是 v1.5.0 的数（历史遗留，非本次引入） | P3 |
| `README.md:175` | 目录树写 `crates/shadebar-core/` | 实际 `crates/wb-core/` | P2 |
| `docs/00-repo-layout.md` 其余章节 | §4 表逐文件行数：`main.rs` 208、`app.rs` 734、`autostart.rs` 181、`config.rs` 1064、`ipc_server.rs` 135、`render.rs` 648、`tray.rs` 665、`window.rs` 927、`recolor/` 1536 | **实测全部精确吻合**；§2 依赖方向三条禁令与实际依赖树一致 | 通过 |

## 8. 改造声明逐条证伪

| 声明 | 实测 | 判定 |
|---|---|---|
| 1 改名 `wb-core`，全仓无 `shadebar_core`/`shadebar-core` 残留 | `.rs/.toml/.ps1/.bat` **零残留**；`.md` 残留 **59 处**（见 P2 表） | 基本成立（文档未跟进） |
| 2 `identity.rs` 六字段值与行为不变 | `identity.rs:94-102` 与 `lib.rs` 旧常量逐字相同，`:201` 单测为闸门；init 幂等/拒绝切换已独立验证 | 成立 |
| 3 `feature.rs` + `wb-glom` 空壳（availability=Unsupported） | `feature.rs` 齐备；`wb-glom/src/lib.rs:60-62` 恒 `Unsupported`，`:81` 单测锁死 | 成立 |
| 4 `barwright-app` CLI 0.1.0 | 版本 0.1.0，四参数退出码全对 | 成立 |
| 5 `shadebar-app` 显式 1.5.5 | `crates/shadebar-app/Cargo.toml` `version = "1.5.5"` | 成立（但见 R3） |
| 6 `build.ps1 -Product`，版本读产品 crate | 实测两产品各跑一遍，版本分别取到 1.5.5 / 0.1.0 | 成立 |
| 7 既有 235 项一项未删未改 | 我独立跑出 before=235、after=250 | 成立 |

## 9. 未覆盖的风险（不假装验过）

1. **未做真机验证**：未启动随影主 exe、未注入 explorer、未观察任务栏着色。无参数运行会真实改动用户任务栏，主动不跑。
2. **未验证 payload DLL 与 exe 的配合**：`payload/` 未改，但未重新编译 DLL、未做注入烟雾测试；`payload/build/ShadeBarTap.dll` 是 11-27 的旧件，本次未重建。
3. **未验证「两 exe 同时常驻」**：随影未启动；栏匠无常驻形态（见 P2 表第 3 条）。
4. **未实跑 `shadebar-app --ui` / `--verify`**：本 commit 改过 `main.rs` 的 import 行，仅编译通过；`build.ps1 -Clean` 路径与 barwright 的 verify/no-en 变体（脚本设计为 skip）也未跑；**未审计 `docs/02-architecture.md` 等历史文档的整体一致性**，仅做残留检索；未逐个核对其它历史版本的 Release 资产（只核对了 v1.5.5 一个 tag）。

## 10. 方法与清理声明

- 全部结论由本次独立执行得出：自跑 `cargo test --release --workspace`（改前用 `git worktree` 检出 `16dc4fb~1` 独立复现基线 235）、自跑两个 `build.ps1`、自跑两个 exe 的 7 个命令行用例、自下载 Release 资产取哈希、自做 PE 逐字节归因。 临时验证文件 `crates/wb-core/tests/tmp_qa_identity_probe.rs`（身份 init 幂等/拒绝切换）**跑完已删除**；临时 worktree `git worktree remove --force` 已清理。
- 未改业务代码、未改 `Cargo.toml`、未改 `build.ps1`、未提交 git。验收结束时 `git status --porcelain` 仅剩本文件（`?? evidence/stage1-qa.md`），其余为空。
- 副作用（如实记录）：本人在验收中运行 `build.ps1` 两次，覆盖了 `dist/` 下 `随影ShadeBar_v1.5.5.exe`（MD5 变为 `29367C52…`）与 `栏匠BarWright_v0.1.0.exe`（MD5 `802A6308…`，字节未变），并生成了 `dist/verify/`、`dist/compare/` 对照件；`dist/` 在 `.gitignore` 内，不影响仓库状态。R1 的修复需把已发布件重新放回 `dist/`。
