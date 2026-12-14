# 项目设计记录

> 本文件只写「选了什么」与「和官方不同在哪」，不复制规范全文。
> 具体字号 / 色值 / 圆角以代码里的 token 与官方文档为准，官方更新后以官方为准。

| 项 | 内容 |
|---|---|
| 平台 | Windows 11 桌面（Win32 宿主 + Tauri 2 + WebView2） |
| 技术栈 | Rust（crates/wb-*）+ React 18 + Vite；前端产物编译期内嵌进 exe |
| 界面范围 | 单个主窗口，内部两页：功能页（任务栏 / 颜色）+ 设置页（通用 / 外观 / 关于） |
| 选用设计系统 | **Fluent 2 / Windows 11（WinUI 3）**，零组件库、自绘近似 |
| 官方入口 | 排版 learn.microsoft.com/windows/apps/design/style/typography<br>几何 learn.microsoft.com/windows/apps/design/signature-experiences/geometry<br>标题栏 learn.microsoft.com/windows/apps/design/basics/titlebar-design<br>颜色 learn.microsoft.com/windows/apps/design/signature-experiences/color<br>Fluent 2 fluent2.microsoft.design |
| 核对日期 | 2026-12-12 |
| 品牌字体 | **三档光学尺寸**：正文 `"Segoe UI Variable Text"`、≤12px `"… Small"`、≥20px `"… Display"`。裸名 `"Segoe UI Variable"` **禁用**——浏览器解析不到它（实测与不存在的字体名同宽），写了等于白写；等宽 `Cascadia Mono` → `Consolas`；图标 `Segoe Fluent Icons` |
| 品牌色 | 无独立品牌色。前三档主题用 Win11 系统蓝（浅 `#0067c0` / 深 `#4cc2ff`）；自定义档提供橙 / 粉 / 绿 / 蓝 / 紫五套，只改 `--accent*` 与相关 tint |
| 负责人 | 毅One |
| 相关文档 | 评审报告 `docs/05-design-review.md`；界面规范 `win11-desktop-ui-standards`（用户级 skill） |

## 一、为什么是"自绘近似"而不是引入组件库

Tauri + WebView2 里能用 Fluent UI React，但会带进一整套依赖与另一套视觉口径，而这个界面
只有「左栏 + 卡片行 + 六种控件」，自绘的成本更低、体积更小、且能精确对齐 Win11 的实测值。
代价是：官方的每一条样式规则都得自己写，所以规则集中在唯一一份 `crates/wb-ui/ui/src/styles.css`，
并用测试锁住（见 §四）。

## 二、与官方默认值一致的部分（不要改回去）

- 类型梯度：正文 14/20、说明 12/16、页标题 20/28/600、组标题 14/20/600、对话框标题 18/24/600；
  字重只用 400 / 600；字号下限 12。
- 数值读数（滑轨右侧）用 Small 档 12/16 + `font-variant-numeric: tabular-nums`，**不用等宽字体**；
  等宽（`Cascadia Mono` → `Consolas` → `Microsoft YaHei UI`）只给路径 / URL / 版本串这类机器字符串。
- 圆角分两级（**取值是有意偏离，见 §三**）：容器 12、控件 6；胶囊 999；内嵌小件 4。
- 间距 4 的网格；按钮之间 8、控件与标签 12、内容区之间 12。
- 深色：底 `#202020`、卡片 `#2b2b2b`、控件 `#323232`、三级文字与边框一起换；窗口按钮关闭悬停 `#c42b1c`。
- 阴影底色中性黑（`--shadow-rgb`），跟随主题，不带暖棕。

## 三、例外清单（偏离官方，已确认保留）

| 项 | 项目取值 | 官方值 | 理由 |
|---|---|---|---|
| **圆角两级** | **容器 12 / 控件 6** | **8（顶层容器）/ 4（页内元素）** | 见下方小节，按尺寸比例核算 |
| 标题栏高 | **40px** | 32px（放搜索框/头像时 48px） | 这一条要同时放产品名、版本号、更新胶囊与更新按钮；压到 32px 会挤。40px 介于官方 32/48 之间 |
| 窗口图标 | **18px** | 16px | 与左栏品牌图标同一张图，18px 在这个高度上更清楚；16px 试过偏小 |
| 标题栏产品名 | **14px / 600** | 窗口标题用 Caption 12/16 | 同上，32px 标题栏的 Caption 口径在 40px 的自绘栏里偏小；14/600 仍在官方梯度内 |
| 左栏宽 / 内容区宽 | **186px / 720px** | 无（NavigationView 自适应） | 固定宽度让长按拖动改窗口时内容不跳；720px 是按最长的说明文案定的可读上限 |
| 开关尺寸 | **40×23**，滑块 17px、内缩 3px | 无官方 px | 与 Win11 设置页目测一致；40×23 能放下 17px 滑块且轨道圆角刚好 |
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
`geometry.test.ts` 用白名单盯住这一点，其他位置出现 4px 会被测试判红。

## 四、怎么守住这些值

前端有 6 份契约测试（`crates/wb-ui/ui/tests/`，`npm test` 跑，项数以实际输出为准）：

| 文件 | 锁住的东西 |
|---|---|
| `type-scale.test.ts` | 字号白名单、字号下限 12、字重 400/600、字号与行高配对、三档字体族各自以正确族名开头、裸名禁令、12px 必须挂 Small、页标题必须挂 Display |
| `layout-budget.test.ts` | 固定高度控件装得下文字行高、最小窗口下标签宽度、页面骨架尺寸 |
| `geometry.test.ts` | 容器 12 / 控件 6 两级、4px 只准出现在内嵌小件、色块与取色器同尺寸、间距 4 的网格 |
| `color.test.ts` | 阴影走变量、无暖棕残留、深色档配色齐全 |
| `cursor.test.ts` | 可点控件用手型、禁用态回箭头、窗口按钮保持箭头、文本框用 I 形 |
| `theme.test.ts` | 磁贴底色 `--ctl` 两档、悬停叠加色、色块内阴影 / 1.06 放大 / 禁用 35%、取色器同款放大 |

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
