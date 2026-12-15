# 项目设计记录

> 本文件只写「选了什么」与「和官方不同在哪」，不复制规范全文。
> 具体字号 / 色值 / 圆角以代码里的 token 与官方文档为准，官方更新后以官方为准。

| 项 | 内容 |
|---|---|
| 平台 | Windows 11 桌面（Win32 原生窗口 + Direct2D / DirectWrite） |
| 技术栈 | Rust（crates/wb-*）；`wb-ui` 原生自绘界面，无 WebView2 / React / 前端构建链 |
| 界面范围 | 单个主窗口，内部两页：功能页（任务栏 / 颜色）+ 设置页（通用 / 外观 / 关于） |
| 选用设计系统 | **Fluent 2 / Windows 11（WinUI 3）**，零组件库、原生自绘近似 |
| 官方入口 | 排版 learn.microsoft.com/windows/apps/design/style/typography<br>几何 learn.microsoft.com/windows/apps/design/signature-experiences/geometry<br>标题栏 learn.microsoft.com/windows/apps/design/basics/titlebar-design<br>颜色 learn.microsoft.com/windows/apps/design/signature-experiences/color<br>Fluent 2 fluent2.microsoft.design |
| 核对日期 | 2026-12-12（设计值）；2026-12-15 原生窗口按同一套值重绘并复验 |
| 品牌字体 | **三档光学尺寸**：正文 `"Segoe UI Variable Text"`、≤12px `"… Small"`、≥20px `"… Display"`。裸名 `"Segoe UI Variable"` **禁用**；等宽 `Cascadia Mono` → `Consolas` |
| 品牌色 | 无独立品牌色。前三档主题用 Win11 系统蓝（浅 `#0067c0` / 深 `#4cc2ff`）；自定义档提供橙 / 粉 / 绿 / 蓝 / 紫五套，只改 `--accent*` 与相关 tint |
| 负责人 | 毅One |
| 相关文档 | 评审报告 `docs/05-design-review.md`；界面规范 `win11-desktop-ui-standards`（用户级 skill） |

## 一、为什么是"自绘近似"而不是引入组件库

界面只有「左栏 + 卡片行 + 六种控件」，直接由 `crates/wb-ui` 用 Direct2D + DirectWrite
原生绘制，不引入组件库，也不带 WebView2 / 前端运行时，体积与后台占用更小，且能精确对齐
Win11 的实测值。代价是官方样式规则都得自己写，所以数值与配色集中在
`crates/wb-ui/src/native/theme.rs` 与 `draw.rs`，布局与交互在 `native/layout.rs`，
并用 Rust 单测锁住（见 §四）。

## 二、与官方默认值一致的部分（不要改回去）

- 类型梯度：正文 14/20、说明 12/16、页标题 20/28/600、组标题 14/20/600、对话框标题 18/24/600；
  字重只用 400 / 600；字号下限 12。
- 数值读数（滑轨右侧）用 Small 档 12/16 + 等宽数字（tabular figures），**不用等宽字体**；
  等宽（`Cascadia Mono` → `Consolas` → `Microsoft YaHei UI`）只给路径 / URL / 版本串这类机器字符串。
- 圆角分两级（**取值是有意偏离，见 §三**）：容器 12、控件 6；胶囊 999；内嵌小件 4。
- 间距 4 的网格；按钮之间 8、控件与标签 12、内容区之间 12。
- 深色：底 `#202020`、卡片 `#2b2b2b`、控件 `#323232`、三级文字与边框一起换；窗口按钮关闭悬停 `#c42b1c`。
- 阴影底色中性黑（中性 shadow token），跟随主题，不带暖棕。
- 文本垂直位置按 DirectWrite 字体真实 `ascent/descent` 计算基线：`(行高 - (ascent + descent)) / 2 + ascent`，与 CSS 固定行高对齐，不用 `字号 × 0.8` 估算。
- 图标用原始 SVG 路径离线展开后以圆头描边绘制（齿轮 24 网格 stroke 1.8；外观等 16 网格 stroke 1.5）。
- 组透明度（禁用态）先按背景预混成不透明色（`fade_over/overlay`）再绘制，不逐元素叠 alpha，避免重叠处二次混合。

## 三、例外清单（偏离官方，已确认保留）

| 项 | 项目取值 | 官方值 | 理由 |
|---|---|---|---|
| **圆角两级** | **容器 12 / 控件 6** | **8（顶层容器）/ 4（页内元素）** | 见下方小节，按尺寸比例核算 |
| 标题栏高 | **40px** | 32px（放搜索框/头像时 48px） | 这一条要同时放产品名、版本号、更新胶囊与更新按钮；压到 32px 会挤。40px 介于官方 32/48 之间 |
| 窗口图标 | **18px** | 16px | 与左栏品牌图标同一张图，18px 在这个高度上更清楚；16px 试过偏小 |
| 标题栏产品名 | **14px / 600** | 窗口标题用 Caption 12/16 | 同上，32px 标题栏的 Caption 口径在 40px 的自绘栏里偏小；14/600 仍在官方梯度内 |
| 左栏宽 / 内容区宽 | **186px / 720px** | 无（NavigationView 自适应） | 固定宽度让长按拖动改窗口时内容不跳；720px 是按最长的说明文案定的可读上限 |
| 开关尺寸 | **40×23**，滑块 15px、内缩 4px、位移 17px | 无官方 px | 与 Win11 设置页及 Barline / PowerHub 口径一致；40×23 能放下 15px 滑块且轨道圆角刚好 |
| 紧凑按钮高 | **24px** | 无（官方只有标准 32px） | 「恢复默认设置」「检查更新」在行内要与 20px 文字同高 |
| 分段按钮水平内边距 | **10px** | 无 | 12px 会让两字选项显得空 |
| 关闭态开关灰 | `#c9c9c9` | 无 | 与系统开关关闭态实测一致 |

### 3.1 圆角为什么用 12 / 6 而不是官方的 8 / 4

**判据是圆角占元素尺寸的比例，不是绝对值。** 同一套 4/8 在小控件上合适，放到 719px 宽的面板上
就偏方；反过来 12px 用在 24px 高的分段块上又会接近胶囊。

| 元素 | 官方口径落在这个元素上是 | 项目取值 | 参照 |
|---|---|---|---|
| 卡片（内容区 719px 宽） | 8 → **1.1%** | 12 → **1.7%** | 微软 ContentDialog 约 500px 宽、8px 圆角 = 1.6% |
| 按钮（32px 高） | 4 → 12.5% | 6 → 18.8% | macOS 按钮约 28px 高、6px = 21% |
| 分段选中块（24px 高） | 4 → 16.7% | 6 → 25% | 用 8px 会到 33%，接近胶囊（50%） |
| 主题色块（26px 高） | 4 → 15.4% | 6 → 23% | — |

补充事实：微软内部对「卡片算不算顶层容器」也不统一——WinUI 的 `SettingsCard` 用 4px，
而 Fluent 系实现把 `Card` 当作顶层容器用 8px。Fluent UI React v9 的令牌阶梯本身就是
2 / 4 / 6 / 8 / 12 / 16，`12` 与 `6` 都是合法档位；M3 卡片 12、GitHub Primer 卡片 12、
macOS 面板 10–12。所以 12/6 落在主流区间内，不是自造值。

**4px 只允许出现在比控件更小的内嵌件上**：18/26px 的图标、取色器内填充、磁贴里的演示色块。
原生布局测试用白名单盯住这一点，其他位置出现 4px 会被测试判红。

## 四、怎么守住这些值

界面契约测试随 `cargo test --release --workspace` 一起跑（`crates/wb-ui`）：

| 测试位置 | 锁住的东西 |
|---|---|
| `native/theme.rs` 单测 | 浅色 / 深色 token 与旧样式逐项一致、自定义五色强调色、跟随系统 / 固定明暗解析、色块原色 |
| `native/layout.rs` 单测 | 标题栏命中区、设置入口尺寸、开关几何（40×23 轨道、15px 滑块、内缩 4px / 位移 17px）、联动禁用项不产生命中、开关 / 分段 / 下拉的命令参数、滚动范围与命中裁剪、模态遮罩阻断背景命中、搜索过滤、布局尺寸与间距 |
| `native/draw.rs` 单测 | 矩形裁剪、内嵌 logo PNG 解码（预乘 BGRA） |
| `native/icon.rs` 单测 | 高清 logo 按 DPI 面积缩放、预乘不变量 |
| `field.rs` / `model.rs` 单测 | 数值钳制与步长、分段与联动条件、节装配 / 能力集 / 空节提示、命令与更新信息 |

当前 `crates/wb-ui` 共 57 项单测（2026-12-15，含组透明度预混、SVG 路径边界、图标缩放与开关几何）。

改这些值时，测试会先红——**先在 `PROJECT-DESIGN.md` 登记例外，再改测试**，不要直接把断言改宽。

## 五、本次（2026-12-12）做了什么

见 `docs/05-design-review.md` 与 `progress.md` §8：字号归位官方梯度、圆角定档为 12/6
（先按 8/4 落地，验收时按观感与比例复核后调整）、主题色块 22×22 → 44×26、阴影中性化、
组间距 22 → 12。

**字体族经过三次修正才定论**（每次都以实测推翻上一次）：

1. 最初全站写 `"Segoe UI Variable Text"`；
2. 评审时改成裸名 `"Segoe UI Variable"` + `font-optical-sizing: auto`，理由是「官方说 opsz 自动」；
3. 实测发现裸名在浏览器里**解析不到**——它与不存在的字体名同宽，且完全跟随 `serif` / `Arial`
   回退；GDI 枚举也只给出 `Small / Text / Display` 三个带后缀的族名，没有裸名。
   微软自家设计系统（`microsoft/atlas-design` PR #607）原文印证：「不能在 CSS 里直接用
   Segoe UI Variable，必须用 Segoe UI Variable Text」。系统自带这版也没有可用的 opsz 轴，
   `font-optical-sizing` 与 `font-variation-settings:'opsz'` 实测都是零变化。

最终改为**按字号选族**：`--font-text`（14/18）、`--font-small`（12）、`--font-display`（20），
正好对应官方类型梯度 Small 12/16、Text 14/20 与 18/24、Display 20/28 起。
前两项（字号、圆角等）随 **1.13.1** 发布，字体族这一步随 **1.13.2** 发布。
