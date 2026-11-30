# 仓库布局与依赖规则

本文是 BarWright 家族仓库的目录与依赖方向唯一定义。要加目录、加 crate、动依赖，先改这里再改代码。
架构规格（渲染上屏方案、采样链路）仍见 `docs/02-architecture.md`；两者冲突时，**布局与依赖以本文为准**。
读者：产品负责人看第 1、3 节即可；第 2、4、5 节是改代码的人的硬约束；第 6 节是命名与版本的历史口径。

## 1. 一页看懂

`# 现状` = 阶段一形状（代码已落地）；`# 阶段二` = 目标形状，现在还不存在，只在本文里出现。

```text
BarWright/                     家族仓库：两个产品共用一份代码，各自能单独出包、单独发版
├─ Cargo.toml                  工作区成员清单；[workspace.package] version 只管内部 crate
├─ build.ps1                   打包脚本，-Product shadebar|barwright 两个出口（阶段一已落地）
├─ crates/
│  ├─ wb-core/                 # 现状 纯逻辑核心：color/engine/win/error + identity + feature 契约；将来只加"两产品都要"的东西，不加 UI 与窗口
│  ├─ wb-glom/                 # 现状 栏匠功能：只落地契约，availability 恒为 Unsupported；阶段二装"不合并 + 隐藏标签"
│  ├─ barwright-app/           # 现状 栏匠 exe 0.1.0：只有 CLI 骨架（--version / --status），无托盘；阶段二加托盘与设置窗口
│  ├─ shadebar-app/            # 现状 随影 exe 1.5.6：仍自带 recolor/ ui/ tray/ config.rs；阶段二只剩 main.rs（装配点）
│  ├─ wb-shell/                # 阶段二 尚未存在 壳：托盘/设置窗口/配置落盘/i18n/日志/注入宿主
│  └─ wb-recolor/              # 阶段二 尚未存在 从 shadebar-app 的 recolor/ 提出，随影专用
├─ payload/                    注入 DLL（ShadeBarTap）源码 # 阶段二 拆 payload/<product>/
├─ resources/                  图标、manifest、中英 TSV 文案 # 阶段二 按产品分目录
├─ tools/                      验收与取证脚本，只读产物与注册表；compare-exe-builds.py 是 exe 比对专用工具
├─ docs/                       需求、架构、发布说明；本文件是布局领域的唯一定义
├─ dist/                       历史出包，进 git 只为对账
└─ evidence/                   真机取证输出，不是源码，删掉不影响构建
```

三个词的人话：**crate** = 一个能单独编译的代码包，没被列进某产品的依赖它就不会进那个 exe；
**装配点** = 唯一允许写出功能名字的文件（两个 app 的 `main.rs`）；**契约** = `wb-core` 里的 trait 与数据结构，功能实现它、壳只认它，双方互不认识对方的名字。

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

`shadebar-app`/`barwright-app` = 装配点，功能名只允许出现在这两个 `main.rs`；`wb-shell` = 产品无关的壳；`wb-recolor` = 随影的着色；`wb-glom` = 栏匠的不合并；`wb-core` = 纯逻辑 + identity + Feature 契约。

**功能契约的最终形状**（`crates/wb-core/src/feature.rs`，阶段一已落地）：

```rust
/// 一个设置项的规格。
pub struct SettingSpec {
    pub key: &'static str,       // 配置 key 与日志用，稳定不变
    pub label_zh: &'static str,  // 界面中文名
    pub label_en: &'static str,  // 界面英文名
}

/// 一个可开关的产品功能。
pub trait Feature {
    fn id(&self) -> &'static str;                  // 稳定标识（小写下划线），进配置 key 与日志
    fn display_name(&self) -> &'static str;        // 界面上显示的功能名
    fn availability(&self) -> Availability;        // Ready 或 Unsupported(一句面向人的原因)
    fn settings(&self) -> &'static [SettingSpec];  // 本功能的设置段；wb-glom 阶段一返回 &[]
}
```

`Availability` 只有两态：`Ready`，或 `Unsupported(&'static str)`（那句原因要能直接显示给用户，不许用占位文案）。

**1. `wb-core` 不认识任何产品与功能。** 它只提供纯逻辑、`identity`（每个产品一组常量：app_id、互斥体名、数据目录、管道名、日志前缀）和 `Feature` 契约。若 `wb-core` 里 `use wb_recolor::…`：栏匠只要链接 `wb-core` 就编译进着色代码，栏匠被迫背上随影的体积；`cargo test -p wb-core` 从秒级变成必须起 D2D 与窗口。可查：`crates/wb-core/src` 里搜 `ShadeBar`、`BarWright` 只允许命中 `identity.rs`；`cargo tree -p wb-core` 不含任何 `wb-*` 或 `*-app`。

**2. 壳不认识任何功能。** 壳只做所有产品都要的事。若壳依赖 `wb-recolor`：加第 N 个功能要改壳，于是每次改壳都要回归两个产品的托盘与设置页；栏匠用 glom 时壳被迫拖上 recolor，栏匠的托盘菜单里会冒出"着色"；删功能删不干净，壳的 i18n 表里永远留着死文案。可查：阶段二 `cargo tree -p wb-shell` 只有 `wb-core` 加第三方。

**3. 功能之间互不依赖。** 若 `wb-glom` 依赖 `wb-recolor`：栏匠想用 glom 就必须拖上 recolor，而"不合并 + 隐藏标签"根本不需要着色；两个功能从此版本同进同退，"随影单独发版"这条前提当场失效；一个功能的编译错误会同时卡死两个产品的构建。可查：`cargo tree -p wb-glom` 只有 `wb-core` 加第三方。

**4. `*-app` 是唯一装配点。** `main.rs` 用一份清单列出"这个产品带哪些功能"，其它任何文件不许出现功能名、不许 `if product == …`。若功能名散落进壳或工具函数：换产品要满仓库搜 `recolor`；某产品不想带某功能时无法靠删一行依赖实现，只能加编译分支；`cargo tree` 再也答不出"这个 exe 到底带了什么"。可查：`cargo tree -p shadebar-app` 不含 `wb-glom`；`cargo tree -p barwright-app` 不含 `shadebar-app`。

**一次改动之后，用这四条判据验收（缺一不可）**

| 判据 | 怎么查 | 过了说明什么 |
|---|---|---|
| 依赖树方向 | `cargo tree -p shadebar-app` 不含 `wb-glom`；`cargo tree -p barwright-app` 不含 `shadebar-app` | 两个 exe 没有互相拖进对方的 crate |
| 随影体积 | 随影 exe 体积增幅 ≤ 2%（用 `tools/compare-exe-builds.py` 看体积差） | 没有功能代码漏进随影 |
| 三处版本一致 | 文件名、关于页、exe 属性三处版本号相同 | 版本口径没漂 |
| 测试未退化 | `cargo test --release` 全绿，功能 crate 的单测也算在内 | 契约行为没被改坏 |

**"两次构建 exe 字节完全相同"不是可用判据**：PE 头的 TimeDateStamp 每次链接都写入当前时间，同源码同机连编两次也差 2 字节，拿 `Get-FileHash` 比 exe 只会得到噪声，还会把真正的漏依赖淹没在里面。

---

## 3. 新增第 N 个功能：5 步

前置判断：它得是"功能"（有用户可见行为、能被某个产品单独取舍）。纯工具函数放 `wb-core`，产品相关的窗口与托盘放 `wb-shell`，不要为了整齐而新建 crate。

1. **建 crate。** `crates/wb-<name>/Cargo.toml`：`version.workspace = true`，`[dependencies]` 只写 `wb-core`；`src/lib.rs` 开头一句写清"这个功能做什么、哪个产品用"。把 `crates/wb-<name>` 加进根 `Cargo.toml` 的 `members`。
2. **实现契约。** `src/lib.rs` 实现 `wb_core::feature::Feature` 的四个方法（完整签名见第 2 节）：`id`、`display_name`、`availability`、`settings`。`settings()` 返回本功能的设置段，阶段一没有设置项就返回 `&[]`（`wb-glom` 就是这样）。平台接线放本 crate 内部（如 `mod platform`），不许写回 `wb-core`。
3. **声明依赖。** 在**需要它的**产品 `Cargo.toml` 的 `[dependencies]` 加一行 `wb-<name> = { path = "../wb-<name>" }`。不需要它的产品一个字都不加——这是两个 exe 体积差别的唯一来源。
4. **注册一行。** 在目标产品 `src/main.rs` 的功能清单里加一个数组元素（不是 `if`）。这是全仓库唯一允许出现该功能名的业务代码位置。
5. **可选：独立载荷。** 需要注入 DLL 或独立子进程时，建 `payload/<feature>/`，并在 `build.ps1` 的打包清单加一行（`-Product` 决定谁把哪个载荷塞进包）；不需要就跳过，不许预先建空目录。

**验收**：`python tools/compare-exe-builds.py <改前的随影.exe> <改后的随影.exe>`，看体积差（应 ≤ 2%）与"分节字节直方图差"（内容口径）两列。
**不要用 `Get-FileHash` 直接比 exe**：改名 + LTO(fat) + codegen-units=1 会把 `.text` 整体重排，同样的代码搬到不同地址，按字节位置比会看到"约 99% 对不上"的假象，而体积可以完全不变、内容只差千分之几。要判断内容差异就用这个工具的"内容口径"与"分节 raw size"两列。

---

## 4. 阶段二拆分清单

| 模块（现状 `crates/shadebar-app/src/`） | 实测行数 | 归属 | 理由 |
|---|---|---|---|
| `main.rs` | 221 | 留在 shadebar-app | 唯一装配点。阶段二它变成"列功能清单 + 起消息循环"，约 60 行；变短是目标，不是副产物 |
| `app.rs` | 735 | 待定 | 混了四件事：采样调度、着色同步、诊断导出、剪贴板。先把 config 与 recolor 拆出去才判得准；倾向"采样与着色同步 → wb-recolor，诊断与剪贴板 → wb-shell"。拆完若还剩跨功能胶水，说明壳的契约缺入口 |
| `autostart.rs` | 181 | → wb-shell | 开机自启是产品无关能力；注册表项名与 AppId 必须取自 `identity`，不许自带字符串 |
| `config.rs` | 1064 | → wb-shell（+各功能设置段） | 见 4.1—4.3，它是整个阶段二的次序瓶颈 |
| `engine/` | 4260 | → wb-recolor | 采样、判定、UIA、截图取证都是着色专用；其中窗口查找、DPI、进程信息这类纯 Win32 小工具下沉 `wb-core::win` |
| `ipc_server.rs` | 135 | 拆：单实例与激活 → wb-shell；判定下发 → wb-recolor | 单实例互斥体与激活管道属于产品身份（每产品一套）；判定管道是着色内部协议。不拆就会出现"栏匠的进程被随影的激活消息唤到" |
| `recolor/` | 1536 | → wb-recolor | 功能本体，整体搬家；最省事，也应当最先做 |
| `render.rs` | 648 | → wb-shell | 设置窗口的 D2D 渲染上下文；任务栏上的画由注入 DLL 负责，与本文件无关 |
| `tray.rs` | 665 | → wb-shell | 托盘是壳；菜单里的功能项必须由 `Feature` 提供，不许在托盘里硬编码设置项编号 |
| `ui/` | 3944 | → wb-shell（页面内容按功能分段） | 控件、布局、主题、i18n 是壳；设置页的着色分组由 wb-recolor 提供设置段与预览，壳只负责渲染 |
| `window.rs` | 927 | → wb-shell | 主窗口、消息循环、DPI；除 `main.rs` 外唯一知道窗口句柄的地方 |

shadebar-app 内部合计 14322 行，阶段二目标是它只剩 `main.rs` 一个文件。**行数会随迭代漂移，用它做判据不如用依赖树判据稳**：上表数字是 2025-11-30 实测，只用来定位工作量，不用来判"拆干净了没有"。

### 4.1 为什么 `config.rs` 必须先拆

它现在是 `SettingKey` 单枚举 49 项 + `SETTING_COUNT` + `Group`/`SettingMeta` + `Config { values: [i64; 49], version }` + 读写落盘 + `to_engine_config()`。三件不同的事挤在一个文件里：壳要的（路径、原子写、损坏改名 `.bak`、导入导出、`MIN_LEGACY_COUNT` 兼容读取）、功能要的（本功能的设置项、默认值、范围、跨项联动）、谁都不该要的（把 49 个整数翻译成引擎配置——那是随影的语义）。
证据在代码里：`Config::set()` 写着"改端色 S-14/S-15 时自动把颜色策略 S-13 切成自定义"，`to_engine_config()` 写着"S-10 用极端阈值实现强制亮/暗"。**这些是着色功能的知识，不是壳的知识。** 壳一旦持有它们，栏匠的设置页里就会冒出随影的联动规则。
不拆就是循环：壳持有 schema 与落盘 → 必须认识 `SettingKey`；功能提供自己的设置段 → 必须认识 `Config`；而第 2 节规定功能不许依赖壳、壳不许依赖功能。`Config` 放壳里功能拿不到；放 `wb-core` 则 `wb-core` 必须认识功能；放功能里则每个功能各存一份 JSON，用户得到 N 个配置文件。三条路都被规则堵死，只能按职责切。
另一个坑：现在文件里的 `version` 字段是"改一次加一"的热重载计数，**不是** schema 版本。阶段二必须新增真正的 `schema` 字段，否则将来无法判断磁盘上这份文件是哪一代格式。

### 4.2 建议的拆法（两步，不要合并成一步）

第一步（低风险，先落地）：壳持有 `SettingSpec` 表 + 落盘 + 迁移 + schema 版本，对外只暴露 `get(key)` / `set(key)` / `changed_at()`；每个功能提供 `settings()` 与 `fn derive(&self, store: &Store) -> FeatureCfg`，跨项联动（S-13 自动切换、S-10 极端阈值）搬进 `derive()`；落盘格式**先不动**，仍是 `{"version":N,"values":[...]}`，键仍用 `"S-13"` 与老文件对齐——这一步只搬归属，不动字节。
第二步（单独一个专项，做完立刻发一个 patch 版本）：落盘改为分表 `{"schema":2,"shadebar":{...},"barwright":{...}}`，功能删掉后它的段自然消失，`SETTING_COUNT` 这个跨功能的全局数字消失；枚举**不要长期保留按功能分段的单枚举**（功能删除后枚举空洞永远留着，两个产品会争同一个 `SETTING_COUNT`），改用"功能 id + 功能内 id"的字符串键，枚举只留在各功能 crate 内部做类型安全；迁移写成一个纯函数（输入旧 JSON 文本、输出新 JSON 文本），可单测、不碰文件系统。

### 4.3 最容易出事的一步：落盘格式切换

配置是用户真实数据，路径 `%LOCALAPPDATA%\ShadeBar\config.json`；现有 `load()` 在解析失败时会把文件改名 `.bak` 并回退全部默认值。迁移写坏一次，49 项设置全丢，日志里只留一行 `config corrupted`。
1. 先写测试再动落盘：把 v1.5.6 的真实 `config.json` 存成 fixture，断言"读旧 → 内存值与旧版逐项相等 → 写新 → 再读回逐项相等"。
2. 迁移顺序：写 `config.json.tmp` → 旧文件改名 `config.v1.json`（不覆盖）→ tmp 改名 `config.json`。任一步失败就留在旧格式继续按旧格式跑，降级而不是回退默认。
3. `load()` 的兜底顺序改为：先试新格式、再试旧格式、最后才判损坏。否则新版本读到旧文件会直接当损坏清空。
4. 随影的数据目录仍是 `%LOCALAPPDATA%\ShadeBar\`。**不许**为了家族化改成 `BarWright`——那等于让全部存量用户回退默认值。
5. 真机验收不可省：装 v1.5.6 → 改 5 项 → 升级新 exe → 逐项比对设置页。单测覆盖不到控件绑定与 i18n key 错位。

---

## 5. 三条门禁

| 门禁 | 什么时候跑 | 跑不过意味着什么 | 禁止怎么绕过 |
|---|---|---|---|
| `cargo check --workspace` | 每次改完 `Cargo.toml`、移动文件、改 `mod` 声明后立刻跑（分钟级） | 依赖方向或模块可见性被破坏。任一成员编译不过，后两条门禁都是在污染状态上跑，结论不可信 | 不许用 `#[allow(dead_code)]` 盖住"建了没接线"的新 crate；不许把新 crate 从 `members` 注释掉（等于假装它不存在）；不许靠 `--exclude` 跳过失败成员 |
| `cargo test --release` | 每次提交前；动 `config.rs`、`identity`、`Feature` 契约后必跑 | 契约或落盘行为变了。`--release` 与发布 profile 一致，debug 下通过不代表发出去的包通过 | 不许 `#[ignore]`；不许改断言值去迁就实现（改断言必须在提交说明里写清"旧断言为什么错"）；不许只跑 `-p wb-core` 就宣布通过 |
| 两个 exe 都能出包：`.\build.ps1 -Product shadebar` 与 `.\build.ps1 -Product barwright` | 每次交付前；改 `build.ps1`、`resources/`、`identity`（产品名、数据目录、管道名、图标）后必跑两条 | 有一个产品发不出去，或两个产品串了身份。串身份的症状：写同一份 `config.json`、日志混在一个文件、栏匠 exe 被随影的激活消息唤到 | 不许给 `-Product` 写死默认值让 barwright 走 shadebar 的路径；不许手工改 exe 文件名代替打包（`identity` 常量不跟着变）；不许只跑一个产品就宣布通过 |

**身份门禁分阶段，别拿阶段二的判据卡阶段一。** 阶段一（现在就能跑，脚本可判）：`barwright-app.exe --status` 退出码为 0，输出里的数据目录、单实例互斥体、激活管道三项**全是 BarWright 系**，不出现 `ShadeBar` 字样（判据：把 `--status` 输出当文本，断言 `"ShadeBar" not in output`）；`cargo tree -p barwright-app` 只含 `wb-core` 与 `wb-glom`，不含 `shadebar-app`。
阶段二（栏匠接入共享壳、有了托盘常驻后才可验）：同时启动两个 exe，两者都常驻不退出；日志分别落在 `%LOCALAPPDATA%\ShadeBar\` 与 `%LOCALAPPDATA%\BarWright\`，不混在一份文件；互斥体不冲突，启动第二个不会把第一个顶掉。
阶段一的 `barwright-app` 是 CLI，跑完就退出、没有托盘常驻，所以"两者都必须常驻"在阶段一**不可执行**，不得把它写进阶段一的验收单。
**exe 比对口径**：任何"我改完 exe 变没变"的判断都用 `tools/compare-exe-builds.py`（内容口径 + 分节 raw size），不用 `Get-FileHash`，原因见第 2 节末与第 3 节末。

---

## 6. 命名沿革与版本口径

**6.1 crate 改名。** `shadebar-core` → `wb-core` 发生在提交 `16dc4fb`（refactor(repo): 拆出 wb-core 并落地双产品骨架）。原因一句话：**栏匠不能依赖一个叫随影的库**。库名里带产品名，就等于每加一个新产品都要再改一次依赖名、再全量重编一遍。`shadebar-app` 这个名字**不改**：它是随影的产品 exe，随影要能单独下载、单独发版，exe 名与用户认知一致比"统一命名"重要。

**6.2 版本号。** 随影 1.5.5 → **1.5.6**（PATCH，修缺陷），提交 `31dc0ae`；栏匠 **0.1.0**。产品版本的唯一来源是各产品 crate 自己的 `[package] version`（`crates/shadebar-app/Cargo.toml`、`crates/barwright-app/Cargo.toml`）。内部 crate（`wb-core`、`wb-glom`）用 `version.workspace = true`，跟根 `Cargo.toml` 的 `[workspace.package] version`（现为 1.5.5）——**这个版本号只管内部 crate，不代表任何产品版本**。`build.ps1 -Product <名>` 从对应产品 crate 读版本；不得再从 workspace 抓首条 version（多 crate 后会抓错）。

**6.3 历史文档不改写。** `docs/02-architecture.md`、`docs/spike-report.md`、`docs/qa-report.md`、各 `release-notes-*.md` 里的旧 crate 名（`shadebar-core` 等）是**历史记录，不改写**——它们描述的是当时的代码。解读规则：**看到旧名一律以本文为准**；也不许拿历史文档里的目录结构去指导今天的改动。本文同样不改写历史文档。
