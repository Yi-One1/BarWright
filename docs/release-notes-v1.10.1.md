# 栏匠 BarWright / 随影 ShadeBar v1.10.1

本版为 PATCH：安装包校验改用 GitHub Release 资产自带的 SHA-256，打包与发布不再生成
`.sha256` 文件。功能与 v1.10.0 完全一致。

## 变更

- 自动更新读取 GitHub 资产的 `digest`（sha256）校验安装包，不再下载同名 `.sha256`。
- `build.ps1` 不再生成 `.sha256`；Release 只上传 4 个资产
  （两产品各 1 个便携版 + 1 个安装版）。

## 下载与升级

- 栏匠：`栏匠BarWright_v1.10.1.exe`（便携版）、`栏匠BarWright_v1.10.1_setup.exe`（安装版）。
- 随影：`随影ShadeBar_v1.10.1.exe`（便携版）、`随影ShadeBar_v1.10.1_setup.exe`（安装版）。
- **1.8.1–1.10.0 的安装版请手动安装一次 1.10.1**：旧版更新器只认 `.sha256`，会拒绝自动升级；
  从 1.10.1 起恢复自动更新。
- GitHub 发布页会滤掉文件名中的中文，属正常现象，以 `BarWright_*` / `ShadeBar_*` 为准。

## 说明

- 仅支持 Windows 11；Windows 10 未验证。
- 不修改系统主题、不改壁纸、不重启资源管理器；退出即恢复系统原状。
- 本版仍是 MIT 协议。
