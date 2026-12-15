# 栏匠 BarWright / 随影 ShadeBar v1.14.1

本版为 PATCH：**只调整开关滑块尺寸，功能、界面布局与配置结构都不变，不需要迁移**。
两产品同版本、同 tag、同一个 Release。

## 改了什么

### 开关滑块统一为 15px、内缩 4px

设置页的开关此前两个产品共用同一套原生绘制，但滑块直径与内边距和同系列另外两个项目不一致：

| | 改前（1.14.0） | 改后（1.14.1） |
|---|---|---|
| 开关轨道 | 40×23 | 40×23（不变） |
| 滑块直径 | 17px | **15px** |
| 滑块内缩 | 3px | **4px** |
| 滑块位移 | 17px | 17px（不变） |

改后与 Barline、PowerHub 以及 `win11-desktop-ui-standards` 的默认口径一致；
两个产品的所有开关（功能页、设置页、通用、外观）同步生效。

## 下载

| | 文件名 |
|---|---|
| 安装版（能自动更新） | `栏匠BarWright-v1.14.1-x64-setup.exe` |
| 便携版（解压即用） | `栏匠BarWright-v1.14.1-x64-portable.zip` |

随影同理，把产品名换成 `随影ShadeBar`。Release 资产使用英文名
（`BarWright-v1.14.1-x64-setup.exe`、`BarWright-v1.14.1-x64-portable.zip` 及 ShadeBar 对应文件），
本地 `dist\` 的中文名与它是同一份文件。本版只挂两产品各一份安装包与便携 zip 共 4 个资产。

## 兼容与升级

- **无需迁移**：`config.json`、数据目录、设置项与功能行为不变，可直接覆盖安装或替换便携版 exe。
- **1.13.5 及之后的安装版**：照常通过 `-x64-setup.exe` 自动更新到本版。
- **1.13.4 及更早安装版**：先经 1.13.5 Release 的一次性旧名兼容包升到 1.13.5，再自动升级；
  1.13.2 及更早若未走桥接包，需手动装一次 1.13.5 或更新版。

## 验证

- `cargo test --release --workspace`：456 passed / 0 failed / 1 ignored（`wb-ui` 57 项）
- `cargo test --profile release-inject -p shadebar-inject`：10 passed
- 两产品 `build.ps1` 的 formal 门禁与随影 verify 门禁全绿，FileVersion 均为 1.14.1.0
- 两个便携 zip 解压后运行 `--version`，均输出 v1.14.1
