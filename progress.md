# BarWright 家族 — 进度与续接

> 本文件面向「新开对话继续工作」：先读 §0/§1，按需查 §3 决策与 §4 待办。
> 历史细节以 `CHANGELOG.md` 与 `git log` 为准；硬约束与踩坑见 §5，不要重复踩。

## 0. 一句话现状

两个产品（**随影 ShadeBar** 任务栏自适应着色、**栏匠 BarWright** 不合并 / 隐藏标签）
共用同一套 Tauri 2 + React 窗口、同一份载荷代码与同一个版本号。**v1.9.0 已发布**；
功能层面无未完成项；四态图标背景与图标边框已实现，待验收。

## 1. 当前状态（2026-12-02）

| 项 | 值 |
|---|---|
| 版本 | **1.9.0**（两产品同号；`Cargo.toml` workspace + 两个 app crate） |
| tag / Release | `v1.9.0`（已发布：一个 tag、一个 Release、8 个资产，tag 指向 `0910432`） |
| 分支 / 远程 | `main` → `git@github.com:Yi-One1/BarWright.git` |
| 测试基线 | `cargo test --workspace` **391 passed / 1 ignored**；clippy 0 error |
| 前端构建 | `npm --prefix crates/wb-ui/ui run build` |
| 打包 | `powershell -ExecutionPolicy Bypass -File build.ps1`（随影）<br>`powershell -ExecutionPolicy Bypass -File build.ps1 -Product barwright`（栏匠） |
| 产物（dist） | 1.9.0：随影便携 3588.5 KB（3674624 B）/ 安装包 1485283 B；栏匠便携 3598 KB（3684352 B）/ 安装包 1489956 B；各带 `.sha256`，4/4 实测一致 |
| 数据目录 | 默认 exe 目录下的 `data`；可改，记在 `HKCU\Software\<BarWright|ShadeBar>\DataDir` |
| 构建环境 | Windows 11 26H2 26300.9974；VS2026（MSVC 14.52 / SDK 10.0.26100.0）；静态 CRT |
| makensis | `%LOCALAPPDATA%\tauri\NSIS\makensis.exe` |

> `build.ps1` 退出码 0 且输出 `BUILD OK` 才算通过；它会跑 5 道门（体积、VC 运行库、
> VERSIONINFO、PerMonitorV2 清单、图标）。

## 2. 已完成事项

### 2.1 v1.9.0 更新提示与关于页（本轮，全部验收）

| 组 | 内容 | 状态 |
|---|---|---|
| 1 | 标题栏版本号右侧「新版本 + 更新」提示；`UpdateInfo.notes` 纯文本；调试构建支持伪造新版本 | 已验收 |
| 2 | 关于页顺序调整、版本形态并入版本行、更新组单按钮、更新内容独立面板 | 已验收 |
| 3 | 本次设计同步进 `win11-desktop-ui-standards` 技能 | 已完成 |

- **标题栏提示**：仅在发现新版本时出现，位于版本号右侧、拖动区之外；安装版点击静默安装，
  便携版点击打开发布页；窗口打开或重新获得焦点时刷新，检查结果晚到只做有限次数刷新。
- **关于页**：顺序固定「版本与作者 → 仓库与许可 → 更新」；版本行显示
  `vX.Y.Z（安装版 / 便携版）`，不再单列「通道」；更新组只有一个按钮，发现新版本后由
  「检查更新」变为「更新」/「手动更新」；状态文字用强调色 + 600 字重、不带结尾句号；
  更新内容放在状态下方的独立面板（淡底、细边框、圆角，超过 240px 内部滚动）。
- **更新正文**：后端把 Release 正文转成纯文本（去标题井号、列表与链接标记，保留段落，
  截断约 4000 字）；API 回退到订阅源时正文为空，界面提示到发布页查看。
- **调试开关**：`BW_FAKE_UPDATE` / `BW_FAKE_UPDATE_NOTES` 只在调试构建生效，正式包不编译。

### 2.2 用户反馈批次 G1–G4（1.8.0，已验收）

| 组 | 内容 |
|---|---|
| G1 | 「全任务栏统一」时下方判定区域 5 项整体灰显；数据目录两行式、按钮右对齐 |
| G2 | 主页面每节 + 设置页通用 / 外观加「恢复默认设置」，默认态置灰、只重置本节 |
| G3 | 安装器完成页桌面快捷方式与安装后运行（默认勾选）；安装 / 卸载前结束旧进程；卸载清理快捷方式与 Run 自启 |
| G4 | 退出后任务栏选中态指示条当场恢复系统默认，无需重启 explorer |

- G2 的 `Settings::default()` 是**栏匠专属**口径（不合并、隐藏标签、颜色自适应开、
  间隔 1000ms、图标区 80%（本轮起改为 50%）、托盘双击）；随影不受影响，
  也不要写进通用 skill。
- G4 的三轮根因（多层透明覆盖层、重连清表、画刷脱离属性链）与四路还原方案见
  `docs/03-recolor-mechanism.md`；自检 `python tools/check_indicator_restore.py --self-test`。

### 2.3 版本线与发行体系（1.7.0）

- 两产品统一版本号、同一个 tag 与 Release，一起出包（8 个资产：两产品各
  `便携 exe` / `setup` / 两份 `.sha256`）。
- 栏匠更新检查同时接受 `v<版本>` 与历史 `barwright-v<版本>`；随影只认自己的资产前缀。
- 自动更新强制校验 `.sha256`，缺失即拒绝静默安装。

### 2.4 更早阶段（1.6.0 及以前，详见 CHANGELOG）

- 1.6.0：随影换用共享 `wb-ui`（Tauri 2 + React），单窗口两页；主题体系、可改数据目录、
  更新 403 回退、安装版 / 便携版。
- 更早：C++ 注入载荷 + XAML 诊断改色链路、心跳还原、代际令牌、单消费者重连、
  栏匠 glom / hide-labels 并入同一载荷。

### 2.5 本轮开发（未发布，按组验收中）

- **第 1 组（配置与默认值，已验收）**：数据目录默认改为 exe 目录下的 `data`，首次启动
  把旧版留在 exe 根目录的自有文件自动迁移进去；采样间隔界面单位改为秒（内部仍存毫秒，
  显示 0.2–5.0s）；图标区宽度默认两产品统一为 50%。
- **第 2 组（关于页与主题色，已验收）**：「GitHub 仓库」「问题反馈」两行右侧各加按钮，
  用默认浏览器打开对应页面；「强调色」改名「主题色」，从下拉改为 5 个纯色圆角按钮
  （无文字，选中态描边；色块值：橙 #FF8000 / 粉 #FF99FF / 绿 #00FF00 / 蓝 #00FFFF /
  紫 #B266FF，仅按钮颜色，实际主题配色不变）。
- **第 3 组（悬停高亮块，已修复待验收）**：「图标悬停背景」暗底/亮底两色，复用图标区
  判定（关图标区时一并停用），两产品都开放。真机日志确认目标元素是任务栏应用按钮
  `Taskbar.TaskListButton` 模板里的 `BackgroundElement`（Border），其悬停画刷系统色为
  `0x80FFFFFF`。载荷只改属性链上**非全透明**的 `Background` 画刷颜色（全透明画刷不能碰，
  否则高亮块会常亮），离开悬停按记录原色写回。
- **第 3 组修复（悬停闪烁 + 透明度）**：用官方 WinRT `IDependencyObject2::
  RegisterPropertyChangedCallback` 监听 `Border.Background`，VisualState 一换背景就在同一帧
  重染，消除先闪系统色的问题（无 inline hook；注册失败时退回 250 ms 轮询）。新增
  「图标悬停背景透明度」滑块（0–100%，默认 50% = 系统 alpha 0x80），并把「正常态指示条
  不透明度」移到正常态颜色行**下面**、悬停透明度放在悬停行下面。配置迁移：栏匠的着色块
  仍按旧宽度（8 色）落盘，两色与透明度追加在**整个配置数组末尾**，避免旧配置里主题色、
  自启动等项错位；随影用 S-64/S-65/S-66。
- **第 3 组补齐（四态图标背景 + 图标边框，待验收）**：按 CTM 命名对齐为「默认 / 热点(悬停) /
  选中 / 通知」四态背景，加「边框热点 / 边框选中」两种 1px 边框与独立开关（默认关）。
  状态从 `TaskListButton` 的 `IsPointerOver` / `IsActive` / `IsRequestingAttention` 读取，
  优先级 通知 > 选中 > 悬停 > 默认；读不到时退回只按画刷 alpha 判悬停。默认/选中/通知
  背景默认透明度 0%（与系统一致），悬停 50%；四种背景的滑块与颜色同一行（滑块在暗底色块
  左侧）。系统全透明背景画刷可能被多个按钮共享，默认态改用独立新建画刷，离开即
  `ClearProperty` 交还 VisualState；边框复用系统 `BorderBrush` 槽位（1px，不改厚度）。
  配置：栏匠尾部追加 10 色 + 3 透明度 + 边框开关（`ITEM_COUNT` 51）；随影 S-67~S-80
  （`SETTING_COUNT` 69）；IPC 主结构 80 字节不变，新增 `Local\ShadeBar.Ipc.ext.v2`
  扩展映射（64 字节），主结构 `reserved[5]` 写协议标记 `0x00020000`。

## 3. 关键决策（改代码前先对齐）

1. **单一窗口与单一设置模型**：两产品共用 `crates/wb-ui`；差异只在后端装配的 `Model`。
2. **恢复默认按节独立**：只重置本节；默认态按钮置灰；有二次确认。
3. **退出 = 还原系统，不改配置**：注册表 / 标签 / 颜色全部还原，配置保留，下次启动重新应用。
4. **共用载荷 + 单消费者**：同一 explorer 只允许一个 XAML 实时消费者；栏匠的隐藏标签
   与着色共用 `ShadeBarTap`，不得拆成两个 DLL。
5. **同一连接不重放**：第二次 `Advise` 会 `E_UNEXPECTED`；新元素靠增量事件，必要时建
   **新连接**夺回事件流，旧连接保持订阅但不再依赖。
6. **不用 `ClearProperty` 清指示条 `Fill`**：视觉状态驱动，清空会变全透明（曾发生事故）。
7. **数据目录优先级**：注册表 `DataDir` → exe 目录下的 `data` → `%LOCALAPPDATA%\<legacy>`；
   改目录时配置 / 日志 / 载荷整目录搬走；升级后首次启动会把旧版留在 exe 根目录的
   自有文件搬进 `data` 并清掉源文件。
8. **安装器口径**：快捷方式名无空格（中文名 + 英文名）；完成页两项默认勾选；静默升级不
   弹页面、不新增 / 删除桌面快捷方式；安装与卸载前都先 `taskkill` 旧进程。
9. **版本规则**：自 1.7.0 起两产品同号；严格 SemVer 2.0.0；修 bug = PATCH，
   向下兼容新功能 = MINOR，不兼容 = MAJOR；两个产品按最高影响级别一起升。
10. **证据保留**：真机截图 / 日志放在 `evidence/`，用于回溯；不随发行资产上传。
11. **发布资产名**：本地中文名 `中文名英文名_v<版本>.exe`；GitHub 会滤掉中文，
    自动更新按英文前缀匹配；每个 exe 必须配 `.sha256`。
12. **更新提示**：只在发现新版本时出现在标题栏；点击区必须在拖动区外；安装版执行更新，
    便携版打开发布页；不做常驻轮询。
13. **关于页固定结构**：版本与作者 → 仓库与许可 → 更新；产品形态并入版本行；
    更新组单按钮；状态强调、无句号；更新正文用独立面板并在面板内滚动。
14. **更新正文由后端转纯文本**：前端不解析 Markdown；拿不到正文时给发布页提示。
15. **版本号用等宽字体**，括号里的「安装版 / 便携版」用正文常规字体与正常文字色。

## 4. 未完成待办 / 已知限制

- **旧载荷不会热替换**：explorer 中已驻留旧 DLL 时不会重新注入；升级后若颜色异常，
  重启一次资源管理器即可（这是验收 / 升级说明的一部分）。
- 栏匠「隐藏标签」与随影着色**不要同时开启**：会互抢 XAML 事件流，后连接者生效。
- Windows 10 未验证。
- `dist/` 同名版本重打包前需删除旧 `.sha256`，否则哈希不匹配导致更新失败。
- 已知死代码警告（不影响构建）：`publish_model`、`DEFAULT_TRAY_CLICK` 等。

## 5. 踩坑与硬约束（高价值）

- **`build.ps1` 不能被 PowerShell 重定向输出**（`> log` / `2>&1` 会被当成失败）；
  控制台编码问题也要注意。PS1 文件必须 UTF-8 **带 BOM**（Gate 0 会检查）。
- 载荷 DLL 必须由 `payload/build.sh`（Git Bash + cl.exe）构建，Rust 侧只负责内嵌；
  改了载荷要重编两个产品。
- 改色后必须**回读**校验，不能只看 `SetProperty` 返回 S_OK。
- 指示条还原不能只信缓存：见 `docs/03-recolor-mechanism.md` 的三轮根因。
- GitHub 上传：`git push` 曾出现 `github.com:443` 连接失败；`gh` 已登录（`Yi-One1`），
  可用 `gh api` 兜底；Release 资产用 `gh release upload --clobber`。
- 截图必须先征得用户明确同意且有期限；安装应用先询问；删除文件需用户批准。
- 语言：简体中文；不要提交 `dist/`、`target/`、日志、个人路径。

## 6. 常用命令

```powershell
# 测试 / 静态检查
cargo test --workspace
cargo clippy --workspace --all-targets
python tools/check_indicator_restore.py --self-test

# 前端
npm --prefix crates/wb-ui/ui run build

# 载荷
& "C:\Program Files\Git\bin\bash.exe" payload/build.sh

# 打包（产物进 dist\）
powershell -ExecutionPolicy Bypass -File build.ps1
powershell -ExecutionPolicy Bypass -File build.ps1 -Product barwright

# 发布
git tag v1.9.0
git push origin main v1.9.0
gh release create v1.9.0 dist\*.exe dist\*.sha256 --title "..." --notes-file ...
```

## 7. 文档索引

- `README.md`：功能、用法、安装 / 更新、系统要求（面向用户）。
- `CHANGELOG.md`：版本变更（Keep a Changelog 风格）。
- `CONTEXT.md`：术语表（节 / 组 / 模型 / 身份等词的唯一定义）。
- `docs/00-repo-layout.md`：仓库划分、依赖方向、命名与版本口径。
- `docs/03-recolor-mechanism.md`：改色机制与真机结论（含还原的正确做法）。
- `docs/01-requirements.md`、`docs/02-architecture.md`、`docs/qa-report.md`、
  `docs/release-notes-*.md`：历史基线，按 docs/00 §6.3 不改写。
- `docs/adr/`：架构决策记录。
- `evidence/`：真机证据（日志 / 截图），不随发行上传。
- `tools/`：构建 / 自检脚本（含 `check_indicator_restore.py`）。
