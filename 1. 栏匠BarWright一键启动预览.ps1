# 栏匠 BarWright 一键预览入口；具体流程在 tools\preview-start.ps1。
# 用法：右键本文件 →「使用 PowerShell 运行」。
$ErrorActionPreference = 'Stop'

$launcher = $PSCommandPath
if ([string]::IsNullOrEmpty($launcher)) { $launcher = $MyInvocation.MyCommand.Path }
if ([string]::IsNullOrEmpty($launcher)) {
    Write-Host '无法确定入口脚本的路径。' -ForegroundColor Red
    Read-Host '按回车键关闭'
    exit 1
}

& (Join-Path $PSScriptRoot 'tools\preview-start.ps1') -Product barwright -Launcher $launcher
