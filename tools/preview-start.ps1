<#
两个产品共用的预览流程（由根目录的两个中文入口调用）。

流程：
  1. 关闭正在运行的栏匠 / 随影（两个产品共用任务栏注入，同时开会互抢）；
  2. 编译指定产品的最新 release 代码（不打包，不动 dist\ 里的发布件）；
  3. 载荷 DLL 变化时才重启 Explorer；
  4. 启动 target\ 里的最新 exe，交给 preview-launch.ps1 放进作业对象并跟随日志。

本文件含中文，必须保存为 UTF-8 with BOM（tools/check-ps1-encoding.ps1 会检查）。
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][ValidateSet('barwright', 'shadebar')][string]$Product,
    [Parameter(Mandatory = $true)][string]$Launcher
)

$Product = $Product.ToLowerInvariant()
$isBar = $Product -eq 'barwright'
$display = if ($isBar) { '栏匠 BarWright' } else { '随影 ShadeBar' }
$bin = "$Product-app"
$exeName = "$Product-app.exe"
# 日志名必须跟各产品 storage.rs 的 log_file 一致：随影是 shadebar.log，不是 shadebar-runtime.log。
$logName = if ($isBar) { 'barwright-runtime.log' } else { 'shadebar.log' }
$marker = 'WB_PREVIEW_WINDOW_' + $Product.ToUpperInvariant()

# ---- 先确保在 PowerShell 7 的独立窗口里运行 ----
$needRelaunch = ([Environment]::GetEnvironmentVariable($marker) -ne '1') -or ($PSVersionTable.PSVersion.Major -lt 7)
if ($needRelaunch) {
    if ([string]::IsNullOrEmpty($Launcher) -or -not (Test-Path -LiteralPath $Launcher -PathType Leaf)) {
        Write-Host '无法确定入口脚本的路径，请直接用 pwsh 7 运行根目录的中文入口脚本。' -ForegroundColor Red
        Read-Host '按回车键关闭'
        exit 1
    }
    $pwsh = Get-Command pwsh.exe -ErrorAction SilentlyContinue
    if (-not $pwsh) {
        Write-Host '找不到 PowerShell 7（pwsh.exe），请先安装 PowerShell 7。' -ForegroundColor Red
        Read-Host '按回车键关闭'
        exit 1
    }
    [Environment]::SetEnvironmentVariable($marker, '1')
    try {
        Start-Process -FilePath $pwsh.Source `
            -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$Launcher`"" `
            -WorkingDirectory (Split-Path -Parent $Launcher)
    } catch {
        # 新窗口没起来就把标记清掉，免得同一个终端里再运行一次时误以为已经在独立窗口里。
        [Environment]::SetEnvironmentVariable($marker, $null)
        Write-Host ("无法启动 PowerShell 7：{0}" -f $_.Exception.Message) -ForegroundColor Red
        Read-Host '按回车键关闭'
        exit 1
    }
    # 子进程已经继承到标记；父进程立刻清掉，重复运行仍会新开窗口。
    [Environment]::SetEnvironmentVariable($marker, $null)
    exit 0
}

# 已经在这个独立窗口里，标记用完就清掉：在同一窗口里再运行一次仍会新开窗口。
[Environment]::SetEnvironmentVariable($marker, $null)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root
try { $Host.UI.RawUI.WindowTitle = "$display · 预览验收" } catch { }
try {
    [Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
    $OutputEncoding = [System.Text.UTF8Encoding]::new($false)
} catch { }

function Wait-KeyToClose {
    param([string]$Message = '按回车键关闭窗口')
    Read-Host $Message | Out-Null
}

# ---- 1. 关闭正在运行的实例 ----
Write-Host '[1/5] 检查并关闭正在运行的栏匠 / 随影 ...' -ForegroundColor Cyan
$running = @(Get-Process -ErrorAction SilentlyContinue | Where-Object {
    $_.ProcessName -eq 'barwright-app' -or
    $_.ProcessName -eq 'shadebar-app' -or
    $_.ProcessName -like '*BarWright*' -or
    $_.ProcessName -like '*ShadeBar*'
})
if ($running.Count -eq 0) {
    Write-Host '  没有正在运行的实例。'
} else {
    foreach ($p in $running) {
        Write-Host ("  关闭 {0}（PID {1}）" -f $p.ProcessName, $p.Id)
        try {
            $p.Kill()
            [void]$p.WaitForExit(5000)
        } catch {
            Write-Host ("  关闭失败：{0}" -f $_.Exception.Message) -ForegroundColor Yellow
        }
    }
}

# ---- 2. 载荷 DLL ----
Write-Host '[2/5] 检查载荷 DLL ...' -ForegroundColor Cyan
$payload = Join-Path $root 'payload\build\ShadeBarTap.dll'
if (-not (Test-Path -LiteralPath $payload -PathType Leaf)) {
    Write-Host ''
    Write-Host '  找不到 payload\build\ShadeBarTap.dll。' -ForegroundColor Red
    Write-Host '  exe 编译时要把这份 DLL 嵌进去，缺了编不过。'
    Write-Host '  处理：用 Git Bash 跑一次 payload/build.sh，再回来重试。'
    Write-Host ''
    Wait-KeyToClose
    exit 1
}

# ---- 3. 编译最新代码 ----
Write-Host "[3/5] 编译 $display 最新代码（release，不打包）..." -ForegroundColor Cyan
& cargo build --release --bin $bin
if ($LASTEXITCODE -ne 0) {
    Write-Host ''
    Write-Host '  编译失败，没有启动任何程序。编译器的报错在上面的输出里。' -ForegroundColor Red
    Write-Host '  提示：可以先跑 cargo test --release --workspace，通常更快发现问题。'
    Write-Host ''
    Wait-KeyToClose
    exit 1
}

# ---- 4. 载荷变了才重启 Explorer ----
Write-Host '[4/5] 检查载荷是否变化 ...' -ForegroundColor Cyan
$stamp = Join-Path $root 'payload\build\.explorer-payload-hash'
$newHash = (Get-FileHash -LiteralPath $payload -Algorithm SHA256).Hash
$oldHash = ''
if (Test-Path -LiteralPath $stamp -PathType Leaf) {
    $oldHash = [string](Get-Content -LiteralPath $stamp -Raw -ErrorAction SilentlyContinue)
    $oldHash = $oldHash.Trim()
}
if ($newHash -ieq $oldHash) {
    Write-Host '  载荷没变，不重启资源管理器。'
} else {
    Write-Host '  载荷有变化：重启资源管理器（已打开的资源管理器窗口会关闭）...' -ForegroundColor Yellow
    Stop-Process -Name explorer -Force -ErrorAction SilentlyContinue
    Wait-Process -Name explorer -Timeout 5 -ErrorAction SilentlyContinue
    if (-not (Get-Process -Name explorer -ErrorAction SilentlyContinue)) {
        Start-Process -FilePath 'explorer.exe'
        Start-Sleep -Seconds 2
    }
    Set-Content -LiteralPath $stamp -Value $newHash -NoNewline -Encoding ascii
    Write-Host '  资源管理器已重启。'
}

# ---- 5. 启动并跟随日志 ----
Write-Host '[5/5] 启动最新版（关闭此窗口即退出软件）...' -ForegroundColor Cyan
$exe = Join-Path $root "target\x86_64-pc-windows-msvc\release\$exeName"
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
    Write-Host ''
    Write-Host ("  找不到编译产物：{0}" -f $exe) -ForegroundColor Red
    Write-Host ''
    Wait-KeyToClose
    exit 1
}

try {
    & (Join-Path $PSScriptRoot 'preview-launch.ps1') -Exe $exe -LogName $logName
} catch {
    Write-Host ''
    Write-Host ("  启动失败：{0}" -f $_.Exception.Message) -ForegroundColor Red
    Write-Host ''
    Wait-KeyToClose
    exit 1
}

Write-Host ''
Write-Host '预览结束，窗口将在 2 秒后关闭 ...' -ForegroundColor DarkGray
Start-Sleep -Seconds 2
