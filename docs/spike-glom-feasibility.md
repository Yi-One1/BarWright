# 栏匠首个功能可行性调研：任务栏「不合并 + 隐藏标签」

> 文档编号：BW-SPK-001
> 日期：2026-12-01
> 状态：**已实现并实机验收（G5b，`9b8f646` + 修复 `be20cc8`），见 `progress.md` §2.10**
> 后续补充：同一 explorer 只能有一个 XAML 实时消费者；旧载荷叠加会让写入"返回成功但不生效"。
> 正式载荷在 `payload/GlomTap.cpp`，本文中的实验开关已移除。
> 范围：只读调研（读注册表、读公开资料、读本项目代码）；**未改注册表、未装软件、未下载/运行第三方二进制、未截图**

---

## 0. 结论摘要（先看这里）

### 0.1 最重要的一条

**「不合并」和「隐藏标签」在 Windows 11 里不是同一个开关，而且原生只有两种组合：**

| 组合 | 原生是否支持 | 说明 |
|---|---|---|
| 不合并 + **显示标签** | 支持（Windows 11 23H2 起） | 设置页「合并任务栏按钮并隐藏标签」选「从不」 |
| 合并 + **隐藏标签** | 支持 | 默认行为 |
| 合并 + 显示标签 | 不支持 | 需 Windhawk 等 mod |
| **不合并 + 隐藏标签** | **不支持** | 正是 `wb-glom` 定义的功能，需 mod 级改造 |

也就是说：**如果只做「不合并、但显示标签」，大概率不需要改 explorer，只要写系统的原生设置；如果坚持「不合并 + 隐藏标签」，就不是系统能力，必须走 hook / XAML 改造路线。** 这直接决定栏匠第一个功能的成本与风险等级。

### 0.2 五个问题的结论

| 问题 | 结论 | 证据等级 |
|---|---|---|
| Q1 旧注册表开关在 26H2 是否仍被消费 | **已实机确认有效**。用户在设置页切到「从不」后，`TaskbarGlomLevel` 由 0 变为 2，任务栏立即取消合并。写入方式就是设置页，系统读它。 | 已核实（本机实测） |
| Q2 社区工具用什么手段 | ExplorerPatcher：`dxgi.dll` 搜索顺序劫持（需管理员写 `C:\Windows`），恢复 Win10 任务栏；Windhawk：服务注入 explorer + 符号扫描 hook + XAML 元素操作 + 覆盖注册表读取。两者都依赖未公开符号。 | 公开资料=已核实；26H2 可用性=未核实 |
| Q3 现有 `IXamlDiagnostics` 轻路径能否做到 | **能（隐藏标签）**。实测把 `LabelControl` 的 `Visibility` 写成 `Collapsed`：8/8 成功、按钮收缩到图标大小、还原 8/8 成功；新开窗口的标签也会自动隐藏。**不需要 hook `HasLabel`**。 | 已核实（本机实测） |
| Q4 风险 | 原生设置路线风险低；XAML 隐藏标签只需注入只读/写属性（与随影同级），不碰二进制；hook / 补丁路线仍高风险。 | 实测 + 推断 |
| Q5 最小验证步骤 | 见 §6。1–5 步全部完成，结论见 §0.5。 | 已完成 |

### 0.3 对现有设计的直接影响

- `crates/wb-glom/src/lib.rs` 里旧常量 `UNSUPPORTED_REASON = "需要 explorer 二进制补丁，阶段二实现"` **结论错误**（G5b 已移除）。实测证明不需要二进制补丁，也不需要 hook，只需 XAML 属性写入。
- 产品目标确定：**不合并（系统设置）+ 隐藏标签（XAML `LabelControl.Visibility`）**。
- 这意味着栏匠仍需要自己的独立载荷（注入 explorer），但风险与随影同级，远低于 hook 路线；不需要符号解析，不受 Windows 更新导致的偏移失效影响。

### 0.4 用户实机确认（2026-12-01，决定性输入）

用户在本机设置页确认：**「合并任务栏按钮并隐藏标签」只有两档——「不合并 + 显示标签」与「合并 + 隐藏标签」**。
因此：

1. **26H2 原生「不合并」确实存在**（此前"是否还有该能力"的疑问关闭）；
2. **产品目标就是非原生组合**：用户明确表示"正是因为缺「不合并 + 隐藏标签」才做这个功能"；
3. 「只写系统设置」的零注入方案**出局**，必须解决"不合并状态下隐藏标签"；
4. 后续技术验证只围绕一个问题：**隐藏标签用 XAML 属性够不够，还是必须 hook 任务栏的 ViewModel / 布局函数。**

### 0.5 实测结论（2026-12-01，本机 26H2）：XAML 路线成立

实测结构与操作：

```
Taskbar.TaskListButton
└─ Grid "IconPanel"
   ├─ Image "Icon"
   ├─ Rectangle "RunningIndicator"
   └─ TextBlock "LabelControl"   ← 标签
```

- 用 `IVisualTreeService::CreateInstance("Windows.UI.Xaml.Visibility", "Collapsed")`
  + `SetProperty(LabelControl, value, VisibilityIndex)` 隐藏标签。
- 结果：**8 个标签全部成功（ok=8 / fail=0）**；按钮自动收缩到图标大小；60 秒后
  `Visibility=Visible` 还原 **8/8 成功**。
- 隐藏期间新开窗口（字符映射表、注册表编辑器）：新标签自动被隐藏
  （日志 `known` 从 9→10→11，每次 `ok=1 fail=0`）。
- **不需要 hook `HasLabel`，不需要 PDB，不需要特征码扫描。**
- 仍需注意（未验证）：长时间稳定性、显示/隐藏动画、悬停预览、多显示器副屏、与
  第三方 XAML 消费者的抢占。


---

## 1. 本机只读事实（2026-12-01 实测）

| 项 | 实测值 | 备注 |
|---|---|---|
| 系统显示名 | `Windows 10 Pro` | 注册表遗留字段，不代表实际版本 |
| 版本 | **26H2** | `DisplayVersion` |
| 内部版本 | **26300.9974** | progress.md 记的是 26300.9711，已变化 |
| 架构 | x86_64 | 与随影一致 |
| `HKCU\...\Explorer\Advanced\TaskbarGlomLevel` | **DWORD = 2**（切换后；切换前为 0） | 用户从设置页切「从不」后系统写入；0=始终合并、1=满了合并、2=从不合并 |
| `HKCU\...\Explorer\Advanced\MMTaskbarGlomLevel` | **DWORD = 0** | 副屏任务栏仍"始终合并"，多屏需单独处理 |
| `HKCU\...\Explorer\Advanced\TaskbarGlomming` | 不存在 | 旧 Win10 键，未使用 |
| `HKCU\...\Explorer\Advanced\SystemSettings_DesktopTaskbar_GroupingMode` | 不存在 | 见 §2.3 的文档歧义 |
| `HKCU\...\Explorer\Taskband` | 存在（Favorites* 等） | 任务栏固定项数据 |
| `Taskbar.View.dll` | `2609.12001.100.0`（9.9 MB） | `C:\Windows\SystemApps\MicrosoftWindows.Client.Core_cw5n1h2txyewy\`；本机无 PDB |
| `TaskbarDa` / `TaskbarSd` | 0 / 1 | 小组件 / 搜索，与本功能无关 |

> 采集方式：PowerShell `Get-ItemProperty`，只读。未修改任何值，未重启 explorer。

---

## 2. Q1：旧注册表开关（`TaskbarGlomLevel`）

### 2.1 官方与社区口径

- 微软官方「Windows 11 设置参考」把「个性化 → 任务栏 → 合并按钮」列在
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced` 下，取值 0/1/2：
  **0 = Always（始终合并）、1 = When taskbar is full（满了才合并）、2 = Never（从不合并）**。
- 社区教程（NinjaOne、Pureinfotech、WindowsDebloat）口径一致：`TaskbarGlomLevel` DWORD，
  `0=始终合并并隐藏标签`、`1=任务栏满时合并`、`2=从不合并并显示标签`。
- **本项目 progress.md 原先把 0/2 的含义写反了**（写成 0=从不合并、2=合并显示），已按本节订正。
- 「从不合并」是 Windows 11 **23H2** 才加入的原生能力：预览版 KB5031455（22621.2506 / 22631.2506，
  2023-10-31）首次出现，正式版 KB5032190（22621.2715 / 22631.2715，2023-11-14）推送。

### 2.2 三档结论

| 档位 | 是否成立 | 依据 |
|---|---|---|
| 完全无效（任务栏代码根本不读） | **不成立** | 实测：设置页切「从不」后 `TaskbarGlomLevel` 由 0 变 2，任务栏立即取消合并 |
| 有效但需重启 explorer | **仅"直接写注册表"时可能** | 本次通过设置页修改即时生效；直接改注册表是否需要重启 explorer，未实测 |
| 有效（即时生效） | **成立** | 用户实测：每个窗口独立按钮、显示标签 |

**最终判定：26H2 上 `TaskbarGlomLevel` 有效，设置页会把它写成 2（从不合并）。**
注意：`MMTaskbarGlomLevel` 仍为 0，副屏任务栏不跟随，多显示器是独立问题。

### 2.3 一处文档歧义（必须记录，别当结论用）

微软「Windows 11 设置参考」的同一节里，标题写的是
`HKCU\...\Explorer\Advanced\TaskbarGlomLevel`，表格里的值名却是
`SystemSettings_DesktopTaskbar_GroupingMode`（REG_SZ，0/1/2）。
两种可能：
1. 设置页写的是 REG_SZ `SystemSettings_DesktopTaskbar_GroupingMode`，旧 DWORD 只是兼容；
2. 文档排版把"设置项标识"和"注册表值名"混在了一起。

本机只存在旧 DWORD、不存在 REG_SZ，无法据此区分。**在实机验证前，不把任何一方当唯一真相。**

---

## 3. Q2：社区工具的手段、权限与可用性

### 3.1 ExplorerPatcher（EP）

| 项 | 内容 |
|---|---|
| 注入方式 | **DLL 搜索顺序劫持**：把 `dxgi.dll` 放到 `C:\Windows`，explorer.exe 启动时优先加载它，再由它转发到真正的 dxgi |
| 权限 | 需要管理员（写 `C:\Windows`）；注入后运行在 explorer 的用户会话内 |
| 目标进程 | explorer.exe、StartMenuExperienceHost.exe、ShellExperienceHost.exe |
| 怎么做到"不合并" | 它主要是**恢复 Windows 10 任务栏**：hook `RoGetActivationFactory`，让系统走 Win10 的 `TrayUI_CreateInstance()`，而不是 Win11 的 XAML 任务栏 |
| 26H2 可用性 | **未核实**。这类工具依赖系统内部行为，大版本更新后经常需要跟进修复 |
| 与随影的关系 | **直接冲突**：EP 换掉的是整个任务栏实现；随影按 `TimeInnerTextBlock` / `RunningIndicator` 等 Win11 XAML 元素名定位，换成 Win10 任务栏后这些元素不复存在 |

### 3.2 Windhawk 的 Taskbar Labels mod（m417z）

从 mod 源码与公开解析（DeepWiki）可确认两条实现路径：

| 路径 | 适用 | 手段 |
|---|---|---|
| 原生实现（Win11 22H2+） | 系统已有标签/合并能力 | hook `taskbar.dll` 的 `CTaskListWnd_GroupChanged`、`CTaskGroup_GetTitleText`、`IconContainer_IsStorageRecreationRequired`；hook `RegGetValueW` 覆盖 `TaskbarGlomLevel`；hook `Taskbar.View.dll` 的 `TaskbarSettings_GroupingMode`、`TaskListButton_UpdateVisualStates`、`ITaskbarAppItemViewModel_HasLabels` 等符号 |
| 自定义实现（更老版本） | 系统没有标签能力 | 直接往 XAML 的 `IconPanel` 里注入 `TextBlock`，用 `TaskListButton_UpdateVisualStates` 控制显示 |

关键事实：

- 「隐藏标签 + 不合并」是该 mod 的**非原生**模式（四种模式里只有前两种是 Windows 原生）。
- 它明确依赖**未公开符号**（`CTaskListWnd_GroupChanged` 等），靠符号扫描定位；Windows 大版本一变就可能失效。
- 运行方式：Windhawk 通过服务把 mod DLL 注入 explorer；安装 Windhawk 本身需要管理员。
- 26H2 可用性：**未核实**。

### 3.3 与随影注入是否冲突

| 组合 | 判断 |
|---|---|
| 随影 + EP（Win10 任务栏模式） | **不兼容**：元素名全部改变，随影会静默失效 |
| 随影 + Windhawk Taskbar Labels | **潜在冲突**：同进程注入、都会动任务栏 XAML；随影依赖 `InitializeXamlDiagnosticsEx` 的单一实时事件流，多一个消费者就可能被抢（与 TranslucentTB 的坑同源） |
| 随影 + 栏匠 glom 载荷 | 必须**独立 DLL、独立诊断连接、独立失败域**，否则一个功能的错误会连带拖垮另一个 |

> 本次未下载、未安装、未运行上述任何工具；以上只来自公开源码说明与文档。

---

## 4. Q3：随影现有 `IXamlDiagnostics` 轻路径的能力边界

### 4.1 已有能力（本项目已实证）

`docs/03-recolor-mechanism.md` 的 F1–F14 已证明：

- 能通过 `InitializeXamlDiagnosticsEx` 建立 XAML 诊断会话，并在 UI 线程 `AdviseVisualTreeChange`；
- 能按 **Name** 定位任务栏元素（`TimeInnerTextBlock`、`RunningIndicator`、`SystemTray.ChevronIconView` 等）；
- 能 `SetProperty` 改 `Foreground` / `Fill` / 画刷 `Color`，并回读校验；
- `GetPropertyIndex` 对任务栏元素不可用，必须走 `GetPropertyValuesChain` 取索引；
- 所有读写必须在 XAML UI 线程，跨线程返回 `RPC_E_WRONG_THREAD`；
- 视觉状态会覆盖写入，`SetProperty` 返回 `S_OK` 不等于屏幕变了。

### 4.2 能不能改任务栏按钮的布局

| 目标 | 判断 | 说明 |
|---|---|---|
| 定位任务栏按钮（`TaskListButton`）及标签元素 | **能（高置信）** | 任务栏是 XAML 树；Windhawk 的自定义实现就是直接操作 `IconPanel` / `TaskListButton` 的 XAML 元素 |
| 改元素宽度、可见性、前景色等视觉属性 | **可能能，但会被覆盖** | `SetProperty` 只改元素属性；布局 pass、VisualState、数据绑定都可能把它改回去。写完必须回读并观察一段时间 |
| 把"已合并的一个按钮"拆成多个独立按钮 | **不能** | 分组由任务栏的数据/布局层决定（`CTaskGroup`、`CTaskListWnd_GroupChanged` 等），`SetProperty` 改不了 ItemsSource 或分组模型 |
| 在"不合并"状态下隐藏标签 | **社区实现不是改元素，而是 hook getter** | Windhawk 的 `noLabelsWithoutCombining` 模式：hook `ITaskbarAppItemViewModel::get_HasLabel` 并令其返回 false（见 §4.3）。纯 XAML 隐藏是待验证的替代方案，未证实稳定 |

### 4.3 决定性证据：标签可见性由 ViewModel getter 决定

2026-12-01 直接阅读 Windhawk Taskbar Labels mod 源码（GPLv3，仅作原理参考，不复制代码）确认：

- 目标组合 `noLabelsWithoutCombining` 的实现是两步：
  1. **分组**：hook `RegGetValueW`，把 `TaskbarGlomLevel` / `MMTaskbarGlomLevel`
     的读取结果从 0 改成 2（强制"从不合并"）；这证明任务栏代码确实在运行时读这两个值。
  2. **标签**：hook `TaskListWindowViewModel_ITaskbarAppItemViewModel_get_HasLabel`
     与 `TaskListGroupViewModel_..._get_HasLabel`，在原函数返回后把 `*hasLabels` 改成 false。
- 也就是说：**标签显不显示由 ViewModel 的 `HasLabel` getter 决定，不是 XAML 元素的普通属性。**
  纯 `SetProperty` 想达到同样效果，只能事后改标签元素的可见性/宽度，是否会被布局或
  绑定刷回，必须实机验证。
- 本机环境：`Taskbar.View.dll` 位于
  `C:\Windows\SystemApps\MicrosoftWindows.Client.Core_cw5n1h2txyewy\Taskbar.View.dll`，
  版本 `2609.12001.100.0`，约 9.9 MB；**本机没有 PDB 符号文件**（系统目录与常见符号缓存均无）。
  Windhawk 能 hook 这些内部函数，靠的是符号服务器解析 PDB；自研产品要复刻，
  需要自己解决"符号解析或特征码扫描"这一层。


### 4.4 结论：能 / 不能 / 部分能

**隐藏标签：能（已实测）；不合并：靠系统原生设置（已实测）。**

- "不合并"：`SetProperty` 做不到，但不需要 hook——直接使用系统原生设置
  （`TaskbarGlomLevel=2`，或设置页改「从不」）。
- "隐藏标签"：**纯 XAML `SetProperty` 可行**。实测把 `LabelControl.Visibility`
  写成 `Collapsed`（`CreateInstance("Windows.UI.Xaml.Visibility","Collapsed")`）：
  8/8 成功，按钮自动收缩到图标大小，60 秒后还原 8/8 成功；隐藏期间新开窗口的标签
  也被自动隐藏。
- 因此**不需要** hook `HasLabel`，也不需要 PDB / 特征码扫描。
- 仍需实测：长时间稳定性、悬停/动画、多显示器副屏、与 TranslucentTB / Windhawk 共存。

---

## 5. Q4：风险清单

| 风险 | 形态 | 触发条件 | 缓解 |
|---|---|---|---|
| explorer 崩溃/重启 | 桌面闪一下、任务栏重建、未保存的 explorer 窗口状态丢失 | 错误的 hook、补丁偏移错位、在任务栏构建期操作 | 只走官方接口；失败立即收手；不做内联 hook |
| 杀软/EDR 拦截 | 注入被拦、DLL 被删除、进程被结束 | 远程线程注入 + 未知 DLL 进 explorer | 与随影同一套注入方式已长期存活；但 glom 若做 hook，检测面更大 |
| Windows 更新必然失效 | 功能突然不生效，或更糟：崩溃 | 未公开符号/偏移随版本变化 | 版本号白名单 + 未知 build 拒绝启用；默认关闭 |
| 与随影冲突 | 随影着色失效、事件流被抢 | 两个载荷同时订阅 XAML 诊断；或 EP 换任务栏 | 独立载荷、独立连接、独立失败域；检测到 EP 模式直接拒绝启用 |
| 与 TranslucentTB / Windhawk 冲突 | 事件流被抢、标签被两个工具同时改 | 多个 XAML/hook 消费者 | 沿用随影的"新连接夺回"策略；文档写明只留一个 |
| 不可逆的系统状态 | 注册表/固定项被改乱 | 直接写注册表 | 只通过系统设置页改；提供一键回滚；不碰 `Taskband` |

---

## 6. Q5：最小验证步骤（编号表）

> 纪律：第 1–2 步完全只读；第 3 步改系统设置，需授权；第 4 步注入只读；第 5 步写 XAML 属性。
> 1–5 已全部执行完毕。

| # | 动作 | 结果 | 判定 | 回滚 | 风险 |
|---|---|---|---|---|---|
| 1 | 读系统版本与 `TaskbarGlomLevel` | 26H2 / 26300.9974；切换前 0 | 完成，见 §1 | 无 | 零 |
| 2 | 确认设置页档位 | 只有两档 | 原生不合并存在；目标组合非原生（§0.4） | 未改动 | 零 |
| 3 | 设置页改「从不」 | `TaskbarGlomLevel` 0→2；每窗口独立按钮、显示标签 | 不合并可行，无需补丁 | 改回原档位 | 低 |
| 4 | 只读枚举任务栏 XAML 树 | 得到 `TaskListButton → IconPanel → LabelControl` | 定位成立 | 停探针 | 中（注入只读） |
| 5 | `SetProperty` 隐藏标签 | 8/8 成功；按钮收缩；60 s 还原 8/8；新窗口标签自动隐藏 | **XAML 路线成立，不需要 hook** | `Visibility=Visible` / 重启 explorer | 中（写 XAML） |

**结论：栏匠第一个功能可以确定为「系统设置不合并 + XAML 隐藏标签」，不需要二进制补丁或内部 hook。**

---

## 7. 未核实清单（不许当结论用）

1. ~~26H2 是否仍消费 `TaskbarGlomLevel`~~ **已确认：有效，设置页写 2（§2.2）。**
2. ~~设置页是否仍提供「从不合并」~~ **已确认：只有两档，原生不合并存在（§0.4）。**
3. Windhawk / EP 在 26H2 上是否仍可用（与本方案无关，仅供参考）。
4. ~~隐藏后能否在窗口增减后保持~~ **已在 3 分钟窗口内验证（含新窗口）；更长时稳定性未测。**
5. 栏匠独立载荷与随影载荷同时驻留 explorer 的稳定性（未实测）。
6. ~~`HasLabel` 符号解析~~ **当前路线不需要 hook，此项仅作备选。**
7. ~~原生「不合并」切换后的实际效果~~ **已确认（§0.5）。**
8. 多显示器副屏（`MMTaskbarGlomLevel=0`）、悬停预览、显示/隐藏动画：未验证。

---

## 8. 来源

- [Reference for Windows 11 settings（微软官方）](https://learn.microsoft.com/en-us/windows/apps/develop/settings/settings-windows-11)
- [Windows 11 Taskbar Behaviour - Never Combine（微软 Q&A）](https://learn.microsoft.com/en-in/answers/questions/5617750/windows-11-taskbar-behaviour-never-combine)
- [KB5031455（22621.2506 / 22631.2506）：首次加入「从不合并」](https://support.microsoft.com/zh-hk/topic/2023-%E5%B9%B4-10-%E6%9C%88-31-%E6%97%A5-kb5031455-%E4%BD%9C%E6%A5%AD%E7%B3%BB%E7%B5%B1%E7%B5%84%E5%BB%BA-22621-2506-%E5%92%8C-22631-2506-preview-6513c5ec-c5a2-4aaf-97f5-44c13d29e0d4)
- [KB5032190（22621.2715 / 22631.2715）：正式推送](https://support.microsoft.com/zh-cn/servicing/os/windows-11/2023/11/november-14-2023-kb5032190-os-builds-22621-2715-and-22631-2715)
- [NinjaOne：Never combine taskbar buttons](https://www.ninjaone.com/blog/how-to-never-combine-taskbar-buttons/)
- [Pureinfotech：Taskbar labels and never combine](https://pureinfotech.com/show-taskbar-labels-never-combine-windows-11/)
- [WindowsDebloat：Combine taskbar never](https://windowsdebloat.com/tweaks/combine-taskbar-never)
- [Windhawk Taskbar Labels mod 源码](https://mods.windhawk.net/mods/taskbar-labels.wh.cpp)
- [Windhawk Taskbar Labels 源码（GitHub，`HasLabel` hook 与 `RegGetValueW` 覆盖见 §4.3）](https://github.com/m417z/my-windhawk-mods/blob/master/mods/taskbar-labels.wh.cpp)
- [DeepWiki：Windhawk Taskbar Labels 实现解析](https://deepwiki.com/m417z/my-windhawk-mods/5.2-taskbar-labels)
- [DeepWiki：ExplorerPatcher 注入机制](https://deepwiki.com/valinet/ExplorerPatcher/1-overview)
- [DeepWiki：ExplorerPatcher 任务栏定制](https://deepwiki.com/zetaloop/ExplorerPatcher/4.1-taskbar-customization)
- [ExplorerPatcher 官网](https://explorerpatcher.dev/)

内部证据：

- `docs/03-recolor-mechanism.md` F1–F14（XAML 诊断能力与限制）
- `payload/ShadeBarTap.cpp`（注入、`SetProperty`、UI 线程编组）
- `crates/wb-glom/src/lib.rs`（现有功能契约与"需要二进制补丁"的旧假设）
- `progress.md` §4.1（本次调研的原始要求）
