# 仓库布局与依赖规则

本文是 BarWright 家族仓库的目录与依赖方向唯一定义。要加目录、加 crate、动依赖，先改这里再改代码。
架构规格（渲染上屏方案、采样链路）仍见 `docs/02-architecture.md`；两者冲突时，**布局与依赖以本文为准**。
读者：产品负责人看第 1、3 节即可；第 2、4、5 节是改代码的人的硬约束。

## 1. 一页看懂

`# 现状` = 阶段一形状（本轮正在落地，未落完的以代码为准）；`# 阶段二` = 目标形状，现在还不存在。

```text
BarWright/                     家族仓库：两个产品共用一份代码，各自能单独出包、单独发版
├─ Cargo.toml                  工作区成员清单 + 共享依赖版本（windows 锁 =0.58.0）
├─ build.ps1                   打包脚本 # 阶段一 增加 -Product shadebar|barwright 两个出口
├─ crates/
│  ├─ wb-core/                 # 现状 纯逻辑：采样/判定/颜色 + identity（产品身份）+ feature（功能契约）
│  │                           往这里只加"两个产品都要"的东西；加 UI、加窗口一律驳回
│  ├─ shadebar-app/            # 现状 随影 exe 1.5.6：仍自带 recolor/ ui/ tray/ config.rs
│  │                           # 阶段二 只剩 main.rs（装配点），其余全部搬走
│  ├─ barwright-app/           # 现状 栏匠 exe 0.1.0：只有 CLI 骨架
│  │                           # 阶段二 加托盘与设置窗口，成为栏匠唯一装配点
│  ├─ wb-glom/                 # 现状 空壳 crate # 阶段二 装"窗口不合并 + 隐藏标签"
│  ├─ wb-recolor/              # 阶段二 从 shadebar-app 的 recolor/ 提出，随影专用
│  └─ wb-shell/                # 阶段二 壳：托盘/设置窗口/配置落盘/i18n/日志/注入宿主
├─ payload/                    注入 DLL（ShadeBarTap）源码 # 阶段二 拆 payload/<product>/
├─ resources/                  图标、manifest、中英 TSV 文案 # 阶段二 按产品分目录
├─ docs/                       需求、架构、发布说明；本文件是布局领域的唯一定义
├─ tools/                      验收与取证脚本，只读产物与注册表，不改业务代码
├─ dist/                       历史出包 v1.3.0~v1.5.6，进 git 只为对账
└─ evidence/                   真机取证输出，不是源码，删掉不影响构建
```

三个词的人话：**crate** = 一个能单独编译的代码包，没被列进某产品的依赖它就不会进那个 exe；
**装配点** = 唯一允许写出功能名字的文件（两个 app 的 `main.rs`）；**契约** = `wb-core` 里的 trait 与数据结构，
功能实现它、壳只认它，双方互不认识对方的名字。

---

## 2. 依赖方向（最重要）

```text
                 ┌──────────────────────────────────────────┐
                 │  shadebar-app        barwright-app       │
                 └───┬──────────┬────────────┬──────────────┘
                     │          │            │
        ┌────────────┘          │            └─────────────┐
        ▼                       ▼                          ▼
  ┌───────────┐        ┌───────────────┐          ┌──────────────┐
  │  wb-shell │        │  wb-recolor   │          │   wb-glom    │
  └─────┬─────┘        └───────┬───────┘          └──────┬───────┘
        │                      │                         │
        └──────────────────────┴─────────┬───────────────┘
                                         ▼
                                 ┌───────────────┐
                                 │    wb-core    │
                                 └───────────────┘
```

`shadebar-app`/`barwright-app` = 装配点，功能名只允许出现在这两个 `main.rs`；`wb-shell` = 产品无关的壳；
`wb-recolor` = 随影的着色；`wb-glom` = 栏匠的不合并；`wb-core` = 纯逻辑 + identity + Feature/Availability 契约。

**1. `wb-core` 不认识任何产品与功能。** 它只提供纯逻辑、`identity`（每个产品一组常量：app_id、互斥体名、数据目录、管道名、日志前缀）和 `Feature`/`Availability` 契约。若 `wb-core` 里 `use wb_recolor::…`：栏匠只要链接 `wb-core` 就编译进着色代码，栏匠被迫背上随影的体积；`cargo test -p wb-core` 从秒级变成必须起 D2D 与窗口；以后想单独复用这块逻辑也做不到。
可查：`crates/wb-core/src` 里搜 `ShadeBar`、`BarWright`，只允许命中 `identity`；`cargo tree -p wb-core` 不许出现任何 `wb-*` 或 `*-app`。

**2. 壳不认识任何功能。** 壳只做所有产品都要的事。若壳依赖 `wb-recolor`：加第 N 个功能要改壳，于是每次改壳都要回归两个产品的托盘与设置页；栏匠用 glom 时壳被迫拖上 recolor，栏匠的托盘菜单里会冒出"着色"；删功能删不干净，壳的 i18n 表里永远留着死文案。
可查：`cargo tree -p wb-shell` 只有 `wb-core` 加第三方。

**3. 功能之间互不依赖。** 若 `wb-glom` 依赖 `wb-recolor`：栏匠想用 glom 就必须拖上 recolor，而"不合并 + 隐藏标签"根本不需要着色；两个功能从此版本同进同退，"随影单独发版"这条前提当场失效；一个功能的编译错误会同时卡死两个产品的构建。
可查：`cargo tree -p wb-<任一功能>` 只有 `wb-core` 加第三方。

**4. `*-app` 是唯一装配点。** `main.rs` 用一份清单列出"这个产品带哪些功能"，其它任何文件不许出现功能名、不许 `if product == …`。若功能名散落进壳或工具函数：换产品要满仓库搜 `recolor`；某产品不想带某功能时无法靠删一行依赖实现，只能加编译分支；`cargo tree` 再也答不出"这个 exe 到底带了什么"。
可查：`cargo tree -p shadebar-app` 不许出现 `wb-glom`；`cargo tree -p barwright-app` 不许出现 `wb-recolor`。这两行就是第 3 节"拆干净"的机械判据。

---

## 3. 新增第 N 个功能：5 步

前置判断：它得是"功能"（有用户可见行为、能被某个产品单独取舍）。纯工具函数放 `wb-core`，产品相关的窗口与托盘放 `wb-shell`，不要为了整齐而新建 crate。

1. **建 crate。** `crates/wb-<name>/Cargo.toml`：`version.workspace = true`，`[dependencies]` 只写 `wb-core`；`src/lib.rs` 开头一句写清"这个功能做什么、哪个产品用"。把 `crates/wb-<name>` 加进根 `Cargo.toml` 的 `members`。
2. **实现契约。** `src/lib.rs` 实现 `wb_core::feature::Feature`：`id()`（稳定字符串，落盘与日志用）、`availability()`（在哪些产品可用、缺什么系统条件时降级）、`settings()`（本功能自己的设置段与默认值）、启停入口。平台接线放本 crate 内部（如 `mod platform`），不许写回 `wb-core`。
3. **声明依赖。** 在**需要它的**产品 `Cargo.toml` 的 `[dependencies]` 加一行 `wb-<name> = { path = "../wb-<name>" }`。不需要它的产品一个字都不加——这是两个 exe 体积差别的唯一来源。
4. **注册一行。** 在目标产品 `src/main.rs` 的功能清单里加一个数组元素（不是 `if`）。这是全仓库唯一允许出现该功能名的业务代码位置。
5. **可选：独立载荷。** 需要注入 DLL 或独立子进程时，建 `payload/<feature>/`，并在 `build.ps1` 的打包清单加一行（`-Product` 决定谁把哪个载荷塞进包）；不需要就跳过，不许预先建空目录。

验收（硬）：**不能拿"改前改后两次打包的 hash 相同"当判据**——PE 的 `TimeDateStamp`（偏移 128 及其副本 646052）每次链接都会变，同一份源码同机连编两次就有 2 字节差异，hash 必然不同。这条判据永远不可能成立，只会用噪声淹没真正的漏依赖。**字节级相同不是可用的验收标准**，因为 PE 时间戳每次构建都变。

改用下面四条可机械执行的判据：

1. **依赖树干净**：`cargo tree -p shadebar-app` 里不出现任何只属于别的产品的 crate（`wb-glom` 等）；`cargo tree -p barwright-app` 里不出现 `shadebar-app`。
2. **体积不回归**：随影 exe 的**体积**相对改造前增幅 ≤ 2%。体积是唯一与代码布局无关的量——改名会改符号名，经 LTO 后整个二进制重新布局，字节不同是必然的，但**体积不变**。（实测：改造前后同为 701952 B，差异 0。）
3. **三处版本一致**：随影 exe 的 `--version`、关于页、exe 属性（VERSIONINFO）三处版本号仍然一致，且都来自产品 crate 自己的 `[package] version`。
4. **测试未退化**：`cargo test --release` 全绿，既有测试一项未删未改。

"改造前的 exe"怎么取（可复现）：`git worktree add <临时目录> <改前提交>` → 把 `payload/build/ShadeBarTap.dll` 复制进 worktree（它是 gitignore 的本地产物，worktree 不会自动带过去，缺了 `build.rs` 会直接 panic）→ `cargo build --release -p shadebar-app`。对比时**只看体积**，不要比 hash；用完 `git worktree remove --force` 清理。

---

## 4. 阶段二拆分清单

| 模块（现状 `crates/shadebar-app/src/`） | 行数 | 归属 | 理由 |
|---|---|---|---|
| `main.rs` | 208 | 留在 shadebar-app | 唯一装配点。阶段二它变成"列功能清单 + 起消息循环"，约 60 行；变短是目标，不是副产物 |
| `app.rs` | 734 | 待定 | 混了四件事：采样调度、着色同步、诊断导出、剪贴板。先把 config 与 recolor 拆出去才判得准；倾向"采样与着色同步 → wb-recolor，诊断与剪贴板 → wb-shell"。拆完若还剩跨功能胶水，说明壳的契约缺入口 |
| `autostart.rs` | 181 | → wb-shell | 开机自启是产品无关能力；注册表项名与 AppId 必须取自 `identity`，不许自带字符串 |
| `config.rs` | 1064 | → wb-shell（+各功能设置段） | 见 4.1—4.3，它是整个阶段二的次序瓶颈 |
| `engine/` | ~3800 | → wb-recolor | 采样、判定、UIA、截图取证都是着色专用；其中窗口查找、DPI、进程信息这类纯 Win32 小工具下沉 `wb-core::win` |
| `ipc_server.rs` | 135 | 拆：单实例与激活 → wb-shell；判定下发 → wb-recolor | 单实例互斥体与激活管道属于产品身份（每产品一套）；判定管道是着色内部协议。不拆就会出现"栏匠的进程被随影的激活消息唤到" |
| `recolor/` | 1536 | → wb-recolor | 功能本体，整体搬家；最省事，也应当最先做 |
| `render.rs` | 648 | → wb-shell | 设置窗口的 D2D 渲染上下文；任务栏上的画由注入 DLL 负责，与本文件无关 |
| `tray.rs` | 665 | → wb-shell | 托盘是壳；菜单里的功能项必须由 `Feature` 提供，不许在托盘里硬编码设置项编号 |
| `ui/` | ~3600 | → wb-shell（页面内容按功能分段） | 控件、布局、主题、i18n 是壳；设置页的着色分组由 wb-recolor 提供设置段与预览，壳只负责渲染 |
| `window.rs` | 927 | → wb-shell | 主窗口、消息循环、DPI；除 `main.rs` 外唯一知道窗口句柄的地方 |

app 代码合计约 2 万行，阶段二目标是 `shadebar-app` 只剩 `main.rs` 一个文件。

### 4.1 为什么 `config.rs` 必须先拆

它现在是 `SettingKey` 单枚举 49 项 + `SETTING_COUNT` + `Group`/`SettingMeta` + `Config { values: [i64; 49], version }` + 读写落盘 + `to_engine_config()`。三件不同的事挤在一个文件里：壳要的（路径、原子写、损坏改名 `.bak`、导入导出、`MIN_LEGACY_COUNT` 兼容读取）、功能要的（本功能的设置项、默认值、范围、跨项联动）、谁都不该要的（把 49 个整数翻译成引擎配置——那是随影的语义）。

证据在代码里：`Config::set()` 写着"改端色 S-14/S-15 时自动把颜色策略 S-13 切成自定义"，`to_engine_config()` 写着"S-10 用极端阈值实现强制亮/暗"。**这些是着色功能的知识，不是壳的知识。** 壳一旦持有它们，栏匠的设置页里就会冒出随影的联动规则。

不拆就是循环：壳持有 schema 与落盘 → 必须认识 `SettingKey`；功能提供自己的设置段 → 必须认识 `Config`；而第 2 节规定功能不许依赖壳、壳不许依赖功能。`Config` 放壳里功能拿不到；放 `wb-core` 则 `wb-core` 必须认识功能；放功能里则每个功能各存一份 JSON，用户得到 N 个配置文件。三条路都被规则堵死，只能按职责切。

另一个坑：现在文件里的 `version` 字段是"改一次加一"的热重载计数，**不是** schema 版本。阶段二必须新增真正的 `schema` 字段，否则将来无法判断磁盘上这份文件是哪一代格式。

### 4.2 建议的拆法（两步，不要合并成一步）

第一步（低风险，先落地）：
- 壳持有 `SettingDef { id, group, kind, default, min, max, step, i18n_key }` 表 + 落盘 + 迁移 + schema 版本，对外只暴露 `get(id)` / `set(id)` / `changed_at()`。
- 每个功能提供 `fn settings(&self) -> &'static [SettingDef]` 与 `fn derive(&self, store: &Store) -> FeatureCfg`。跨项联动（S-13 自动切换、S-10 极端阈值）搬进 `derive()`。
- 落盘格式**先不动**：仍是 `{"version":N,"values":[...]}`，键仍用 `"S-13"` 与老文件对齐。这一步只搬归属，不动字节。

第二步（单独一个专项，做完立刻发一个 patch 版本）：
- 落盘改为分表 `{"schema":2,"shadebar":{...},"barwright":{...}}`；功能删掉后它的段自然消失，`SETTING_COUNT` 这个跨功能的全局数字消失。
- 枚举处理：**不要长期保留按功能分段的单枚举**。功能删除后枚举空洞永远留着，两个产品会争同一个 `SETTING_COUNT`。改用"功能 id + 功能内 id"的字符串键，枚举只留在各功能 crate 内部做类型安全。
- 迁移写成一个纯函数：输入旧 JSON 文本、输出新 JSON 文本，可单测、不碰文件系统。

### 4.3 最容易出事的一步：落盘格式切换

配置是用户真实数据，路径 `%LOCALAPPDATA%\ShadeBar\config.json`；现有 `load()` 在解析失败时会把文件改名 `.bak` 并回退全部默认值。迁移写坏一次，49 项设置全丢，日志里只留一行 `config corrupted`。

1. 先写测试再动落盘：把 v1.5.5 的真实 `config.json` 存成 fixture，断言"读旧 → 内存值与旧版逐项相等 → 写新 → 再读回逐项相等"。
2. 迁移顺序：写 `config.json.tmp` → 旧文件改名 `config.v1.json`（不覆盖）→ tmp 改名 `config.json`。任一步失败就留在旧格式继续按旧格式跑，降级而不是回退默认。
3. `load()` 的兜底顺序改为：先试新格式、再试旧格式、最后才判损坏。否则新版本读到旧文件会直接当损坏清空。
4. 随影的数据目录仍是 `%LOCALAPPDATA%\ShadeBar\`。**不许**为了家族化改成 `BarWright`——那等于让全部存量用户回退默认值。
5. 真机验收不可省：装 v1.5.5 → 改 5 项 → 升级新 exe → 逐项比对设置页。单测覆盖不到控件绑定与 i18n key 错位。

---

## 5. 三条门禁

| 门禁 | 什么时候跑 | 跑不过意味着什么 | 禁止怎么绕过 |
|---|---|---|---|
| `cargo check --workspace` | 每次改完 `Cargo.toml`、移动文件、改 `mod` 声明后立刻跑（分钟级） | 依赖方向或模块可见性被破坏。任一成员编译不过，后两条门禁都是在污染状态上跑，结论不可信 | 不许用 `#[allow(dead_code)]` 盖住"建了没接线"的新 crate；不许把新 crate 从 `members` 注释掉（等于假装它不存在）；不许靠 `--exclude` 跳过失败成员 |
| `cargo test --release` | 每次提交前；动 `config.rs`、`identity`、`Feature` 契约后必跑 | 契约或落盘行为变了。`--release` 与发布 profile 一致，debug 下通过不代表发出去的包通过 | 不许 `#[ignore]`；不许改断言值去迁就实现（改断言必须在提交说明里写清"旧断言为什么错"）；不许只跑 `-p wb-core` 就宣布通过 |
| 两个 exe 都能出包：`.\build.ps1 -Product shadebar` 与 `.\build.ps1 -Product barwright` | 每次交付前；改 `build.ps1`、`resources/`、`identity`（产品名、数据目录、管道名、图标）后必跑两条 | 有一个产品发不出去，或两个产品串了身份。串身份的症状：两个 exe 抢同一个互斥体（第二个直接退出）、写同一份 `config.json`、日志混在一个文件 | 不许给 `-Product` 写死默认值让 barwright 走 shadebar 的路径；不许手工改 exe 文件名代替打包（`identity` 常量不跟着变）；不许只跑一个产品就宣布通过 |

身份门禁的独立验收比出包更硬：同时启动 `shadebar-app.exe` 与 `barwright-app.exe`，两者都必须常驻，日志分别落在各自数据目录；任一退出即说明 `identity` 没接上。若阶段一的 `-Product` 开关尚未合并，可临时用 `cargo build -p shadebar-app -p barwright-app` 顶上，但不得以此代替出包门禁跨过任何一个版本。

---

## 6. 命名沿革

- **`crates/shadebar-core` → `crates/wb-core`**（包名 `shadebar-core` → `wb-core`，Rust 路径 `shadebar_core::` → `wb_core::`），发生在提交 `16dc4fb`（`refactor(repo): 拆出 wb-core 并落地双产品骨架`，2026-11-30）。
- **为什么改**：仓库从"随影单产品"变成"栏匠 BarWright 家族仓库"，共享核心要同时服务两个产品，名字里不能再带产品名。`wb-core` 是"家族共享核心"的通用名，与具体产品无关。
- **改名的红线**：只改 crate 名与 Rust 路径，**一个用户可见的字符串都没动**——单实例互斥体 `Local\ShadeBar.SingleInstance`、数据目录 `ShadeBar`、日志前缀 `shadebar-`、判定管道 `\\.\pipe\ShadeBar.<pid>`、激活管道 `\\.\pipe\ShadeBar.activate`、应用标识 `Yi-One1.ShadeBar` 全部逐字不变。原因是注入载荷 DLL（C++，独立编译、独立发版）逐字依赖它们，改一个就整条链路静默失效。
- **怎么读历史文档**：`docs/02-architecture.md`、`docs/spike-report.md`、`docs/qa-report.md`、`docs/release-notes-*.md`、`evidence/` 里的 `shadebar-core` / `shadebar_core` 是**当时决策的历史记录，一律不改写**——改了就失真。读它们时把 `shadebar-core` 理解成"今天的 `wb-core`"即可；**现状以本文为准**。
- **版本号的归属**：随影的产品版本由 `crates/shadebar-app/Cargo.toml` 的 `[package] version` 持有；根 `Cargo.toml` 的 `[workspace.package] version` 只管内部库（`wb-core`、`wb-glom`）。两者可以不同，**不要**用库版本冒充产品版本。
