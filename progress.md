# BarWright 家族 — 进度与续接

> 本文件面向「新开对话继续工作」：先读 §0/§1，按需查 §3 决策与 §4 待办。
> 历史细节以 `CHANGELOG.md` 与 `git log` 为准；硬约束与踩坑见 §5，不要重复踩。

## 0. 一句话现状

两个产品（**随影 ShadeBar** 任务栏自适应着色、**栏匠 BarWright** 不合并/隐藏标签）
共用同一套 Tauri 2 + React 窗口、同一份载荷代码与同一个版本号，已发布 **v1.8.1**。
G1–G4 用户反馈批次全部完成并验收，功能层面暂无未完成项。

## 1. 当前状态（2026-12-02）

| 项 | 值 |
|---|---|
| 版本 | **1.8.1**（已发布；两产品同号；`Cargo.toml` workspace + 两个 app crate） |
| tag / Release | `v1.8.1`（一个 tag、一个 Release、8 个资产，tag 指向 `2cd6089`） |
| 分支 / 远程 | `main` → `git@github.com:Yi-One1/BarWright.git` |
| 测试基线 | `cargo test --workspace` **383 passed / 1 ignored**；clippy 0 error |
| 前端构建 | `npm --prefix crates/wb-ui/ui run build` |
| 打包 | `powershell -ExecutionPolicy Bypass -File build.ps1`（随影）<br>`powershell -ExecutionPolicy Bypass -File build.ps1 -Product barwright`（栏匠） |
| 产物（dist） | 1.8.1：随影便携 3584.5 KB（3670528 B）/ 安装包 1483816 B；栏匠便携 3593.5 KB（3679744 B）/ 安装包 1486988 B；各带 `.sha256` |
| 数据目录 | 默认 exe 所在目录；可改，记在 `HKCU\Software\<BarWright|ShadeBar>\DataDir` |
| 构建环境 | Windows 11 26H2 26300.9974；VS2026（MSVC 14.52 / SDK 10.0.26100.0）；静态 CRT |
| makensis | `%LOCALAPPDATA%\tauri\NSIS\makensis.exe` |

> `build.ps1` 退出码 0 且输出 `BUILD OK` 才算通过；它会跑 5 道门（体积、VC 运行库、
> VERSIONINFO、PerMonitorV2 清单、图标）。

## 2. 已完成事项

### 2.1 用户反馈批次 G1–G4（1.8.0，全部验收）

| 组 | 内容 | 状态 |
|---|---|---|
| G1 | 判定粒度为「全任务栏统一」时，下方判定区域 5 项整体灰显；数据目录改两行式，按钮右对齐 | 已验收 |
| G2 | 主页面每节 + 设置页通用/外观加「恢复默认设置」；当前值=默认时置灰不可点；栏匠默认值按产品专属口径 | 已验收 |
| G3 | 安装器完成页两个默认勾选：桌面快捷方式（`栏匠BarWright` / `随影ShadeBar`）、安装完运行；随影图标统一；安装/卸载前先关闭旧进程；卸载清理快捷方式与 Run 自启项 | 已验收 |
| G4 | 退出后任务栏选中态指示条立即恢复系统默认，无需重启 explorer | 已验收 |

**G2 默认值归属**：`Settings::default()` 是栏匠专属（不合并、隐藏标签、颜色自适应开、
间隔 1000ms、图标区 80%、托盘双击）；随影不受影响；该口径**不要写进通用 skill**。

**G4 三轮根因与最终方案**（`payload/ShadeBarTap.cpp`）：

1. 选中态 `Fill` 有多层，首层是透明覆盖层（Color 读回 `0x00000000`）。只缓存首层会把
   原色记成 0，退出还原整段被跳过。
2. 载荷运行中会新建诊断连接；旧实现重连时清空「句柄→原色」表，之后若没有图标处于
   选中态，退出时 `选中层=0 画刷=0/0`，染过的画刷无人还原。
3. 选中态画刷染色后，即使元素变回正常态，视觉/合成层仍引用该画刷，而它已从属性链
   消失；按元素遍历摸不到（`选中层=0 正常层=0`），屏幕仍是白色。

最终采用四路兜底：①染色前 `RecordBrushOrigins` 按画刷对象逐层记录原色，**重连不清空**；
②退出时 `RestoreTintedLayersOf` 按内容把「选中色残留→选中态原色」「正常色残留→正常态
原色」；③仍在选中态的 `SetAllBrushColorsOfProp` 逐层写回；④按句柄表直接写回所有染过的
画刷（属性链已消失时兜底）。自检：`python tools/check_indicator_restore.py --self-test`。

### 2.2 版本线与发行体系（1.7.0）

- 两产品统一版本号、同一个 tag 与 Release，一起出包（8 个资产：两产品各
  `便携 exe` / `setup` / 两份 `.sha256`）。
- 栏匠更新检查同时接受 `v<版本>` 与历史 `barwright-v<版本>`；随影只认自己的资产前缀。
- 自动更新强制校验 `.sha256`，缺失即拒绝静默安装。

### 2.3 更早阶段（1.6.0 及以前，详见 CHANGELOG）

- 1.6.0：随影换用共享 `wb-ui`（Tauri 2 + React），单窗口两页；主题体系、可改数据目录、
  更新 403 回退、安装版/便携版。
- 更早：C++ 注入载荷 + XAML 诊断改色链路、心跳还原、代际令牌、单消费者重连、
  栏匠 glom/hide-labels 并入同一载荷。

### 2.4 1.9.0 开发中（未发布）

本轮为向下兼容的新功能，发布时按 SemVer 升 **MINOR**（1.9.0）。分三组推进，每组测试
通过后更新文档并本地提交，等待用户验收：

| 组 | 内容 | 状态 |
|---|---|---|
| 1 | 后端解析 Release 正文为纯文本（`UpdateInfo.notes`）；标题栏版本号右侧「新版本 + 更新」提示；调试构建支持 `BW_FAKE_UPDATE` 伪造新版本 | 已完成，待验收 |
| 2 | 关于页「更新 / 许可」调换顺序，并在状态行下方展示更新内容（已按验收意见修正） | 待复验 |
| 3 | 把本次设计同步进 `win11-desktop-ui-standards` 技能 | 未开始 |

> 验收「发现新版本」界面：调试构建设置环境变量后启动，例如
> `$env:BW_FAKE_UPDATE="1.9.0"; $env:BW_FAKE_UPDATE_NOTES="..."; cargo run --bin barwright-app -- --main`。
> 正式发布构建不编译这段逻辑。

## 3. 关键决策（改代码前先对齐）

1. **单一窗口与单一设置模型**：两产品共用 `crates/wb-ui`；差异只在后端装配的 `Model`。
2. **恢复默认按节独立**：只重置本节；默认态按钮置灰；有二次确认。
3. **退出 = 还原系统，不改配置**：注册表/标签/颜色全部还原，配置保留，下次启动重新应用。
4. **共用载荷 + 单消费者**：同一 explorer 只允许一个 XAML 实时消费者；栏匠的隐藏标签
   与着色共用 `ShadeBarTap`，不得拆成两个 DLL。
5. **同一连接不重放**：第二次 `Advise` 会 `E_UNEXPECTED`；新元素靠增量事件，必要时建
   **新连接**夺回事件流，旧连接保持订阅但不再依赖。
6. **不用 `ClearProperty` 清指示条 `Fill`**：视觉状态驱动，清空会变全透明（曾发生事故）。
7. **数据目录优先级**：注册表 `DataDir` → exe 目录 → `%LOCALAPPDATA%\<legacy>`；
   改目录时配置/日志/载荷整目录搬走。
8. **安装器口径**：快捷方式名无空格（中文名+英文名）；完成页两项默认勾选；静默升级不
   弹页面、不新增/删除桌面快捷方式；安装与卸载前都先 `taskkill` 旧进程。
9. **版本规则**：自 1.7.0 起两产品同号；严格 SemVer 2.0.0；修 bug = PATCH，
   向下兼容新功能 = MINOR，不兼容 = MAJOR；两个产品按最高影响级别一起升。
10. **证据保留**：真机截图/日志放在 `evidence/`，用于回溯；不随发行资产上传。
11. **发布资产名**：本地中文名 `中文名英文名_v<版本>.exe`；GitHub 会滤掉中文，
    自动更新按英文前缀匹配；每个 exe 必须配 `.sha256`。

## 4. 未完成待办 / 已知限制

- **旧载荷不会热替换**：explorer 中已驻留旧 DLL 时不会重新注入；升级后若颜色异常，
  重启一次资源管理器即可（这是验收/升级说明的一部分）。
- 栏匠「隐藏标签」与随影着色**不要同时开启**：会互抢 XAML 事件流，后连接者生效。
- 悬停高亮块尚未验证，设置项未开放；Windows 10 未验证。
- `dist/` 同名版本重打包前需删除旧 `.sha256`，否则哈希不匹配导致更新失败。
- 已知死代码警告（不影响构建）：`publish_model`、`DEFAULT_TRAY_CLICK` 等。

## 5. 踩坑与硬约束（高价值）

- **`build.ps1` 不能被 PowerShell 重定向输出**（`> log` / `2>&1` 会被当成失败）；
  控制台编码问题也要注意。PS1 文件必须 UTF-8 **带 BOM**（Gate 0 会检查）。
- 载荷 DLL 必须由 `payload/build.sh`（Git Bash + cl.exe）构建，Rust 侧只负责内嵌；
  改了载荷要重编两个产品。
- 改色后必须**回读**校验，不能只看 `SetProperty` 返回 S_OK。
- 指示条还原不能只信缓存：见 §2.1 G4 的三轮根因。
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
git tag v1.8.1
git push origin main v1.8.1
gh release create v1.8.1 dist\*.exe dist\*.sha256 --title "..." --notes-file ...
```

## 7. 文档索引

- `README.md`：功能、用法、安装/更新、系统要求（面向用户）。
- `CHANGELOG.md`：版本变更（Keep a Changelog 风格）。
- `docs/00-repo-layout.md`：仓库划分与依赖方向。
- `docs/03-recolor-mechanism.md`：改色机制与真机结论（含还原的正确做法）。
- `docs/adr/`：架构决策记录。
- `evidence/`：真机证据（日志/截图），不随发行上传。
- `tools/`：构建/自检脚本（含 `check_indicator_restore.py`）。
