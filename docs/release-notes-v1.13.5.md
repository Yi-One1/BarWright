# 栏匠 BarWright / 随影 ShadeBar v1.13.5

本版为 PATCH：**只改发布方式，功能、界面、配置结构都没动，不需要迁移**。
两产品同版本、同 tag、同一个 Release。

## 改了什么

### 文件名带上架构，便携版改成 zip

安装包与便携包统一为：

```text
栏匠BarWright-v1.13.5-x64-setup.exe
栏匠BarWright-v1.13.5-x64-portable.zip
```

随影把产品名换成 `随影ShadeBar`。便携 zip 里固定放三样东西：
产品 exe、`LICENSE.txt`、`使用说明.txt`。解压到任意目录，双击 exe 就能用；
首次运行会在 exe 旁建 `data`，删掉整个目录即卸载。

### 更新器只认新名字

更新器现在按 `<英文名>-v<版本>-x64-setup.exe` 精确匹配。无架构的旧名
（`BarWright-v1.13.5-setup.exe`）与更早的下划线旧名都不再当作安装包。

### 旧客户端怎么升上来

- **1.13.3 / 1.13.4 的安装版**：本页额外挂了一份无架构的旧名 setup
  （`BarWright-v1.13.5-setup.exe` / `ShadeBar-v1.13.5-setup.exe`），可以照常自动更新。
  这份旧名**只此一次**，升到 1.13.5 后改认 `-x64-` 新名。
- **1.13.2 及更早的安装版**：只认下划线命名，需手动装一次 1.13.5，之后恢复自动更新。
- **便携版**：一向只提示新版本、不替换文件；下载新 zip 解压覆盖即可。

## 下载

| | 文件名 |
|---|---|
| 安装版（能自动更新） | `栏匠BarWright-v1.13.5-x64-setup.exe` |
| 便携版（解压即用） | `栏匠BarWright-v1.13.5-x64-portable.zip` |

随影同理，把产品名换成 `随影ShadeBar`。

Release 资产用英文名（`BarWright-v1.13.5-x64-setup.exe` 等），因为 GitHub 会重命名
含非字母数字字符的资产名；本地 `dist\` 的中文名与它是同一份文件。

## 验证

- `cargo test --release --workspace`：429 passed / 1 ignored
- `npm test`：45 passed / 6 个文件
- 两产品 `build.ps1` 的 formal + verify 五项门禁全绿，FileVersion 均为 1.13.5.0
- 两个便携 zip 解压后运行 `--version`，均输出 v1.13.5