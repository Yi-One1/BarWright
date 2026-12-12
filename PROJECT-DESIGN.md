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
| 品牌字体 | `"Segoe UI Variable"`（系统字体，不打包）；等宽 `Cascadia Mono` → `Consolas`；图标 `Segoe Fluent Icons` |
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
- 圆角两级：卡片 / 对话框 / 浮层 8，页内控件 4；胶囊 999。
- 间距 4 的网格；按钮之间 8、控件与标签 12、内容区之间 12。
- 深色：底 `#202020`、卡片 `#2b2b2b`、三级文字与边框一起换；窗口按钮关闭悬停 `#c42b1c`。
- 阴影底色中性黑（`--shadow-rgb`），跟随主题，不带暖棕。

## 三、例外清单（偏离官方，已确认保留）

| 项 | 项目取值 | 官方值 | 理由 |
|---|---|---|---|
| 标题栏高 | **40px** | 32px（放搜索框/头像时 48px） | 这一条要同时放产品名、版本号、更新胶囊与更新按钮；压到 32px 会挤。40px 介于官方 32/48 之间 |
| 窗口图标 | **18px** | 16px | 与左栏品牌图标同一张图，18px 在这个高度上更清楚；16px 试过偏小 |
| 标题栏产品名 | **14px / 600** | 窗口标题用 Caption 12/16 | 同上，32px 标题栏的 Caption 口径在 40px 的自绘栏里偏小；14/600 仍在官方梯度内 |
| 左栏宽 / 内容区宽 | **186px / 720px** | 无（NavigationView 自适应） | 固定宽度让长按拖动改窗口时内容不跳；720px 是按最长的说明文案定的可读上限 |
| 开关尺寸 | **40×23**，滑块 17px、内缩 3px | 无官方 px | 与 Win11 设置页目测一致；40×23 能放下 17px 滑块且轨道圆角刚好 |
| 紧凑按钮高 | **24px** | 无（官方只有标准 32px） | 「恢复默认设置」「检查更新」在行内要与 20px 文字同高 |
| 分段按钮水平内边距 | **10px** | 无 | 12px 会让两字选项显得空 |
| 关闭态开关灰 | `#c9c9c9` | 无 | 与系统开关关闭态实测一致 |

## 四、怎么守住这些值

前端有 4 份契约测试（`crates/wb-ui/ui/tests/`，`npm test` 跑，共 30 项）：

| 文件 | 锁住的东西 |
|---|---|
| `type-scale.test.ts` | 字号白名单、字号下限 12、字重 400/600、字号与行高配对、字体族唯一、骨架位置字号 |
| `layout-budget.test.ts` | 固定高度控件装得下文字行高、最小窗口下标签宽度、页面骨架尺寸 |
| `geometry.test.ts` | 两级圆角、禁止第三级圆角、色块与取色器同尺寸、间距 4 的网格 |
| `color.test.ts` | 阴影走变量、无暖棕残留、深色档配色齐全 |

改这些值时，测试会先红——**先在 `PROJECT-DESIGN.md` 登记例外，再改测试**，不要直接把断言改宽。

## 五、本次（2026-12-12）做了什么

见 `docs/05-design-review.md` 与 `progress.md` §8：字号归位官方梯度、字体族改为
`"Segoe UI Variable"`、圆角收成两级、主题色块 22×22 → 44×26、阴影中性化、组间距 22 → 12。
