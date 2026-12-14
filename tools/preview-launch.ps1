<#
Preview launcher: start the tray app inside a kill-on-close job and stream its runtime log.

Closing the console window (or stopping this script) closes the job handle, which
terminates the app. This makes "close the cmd window" also exit the app.

The app writes its data next to the exe in portable/preview mode, or under
LOCALAPPDATA when installed, so the newest existing runtime log is followed.

本文件含中文，必须保存为 UTF-8 with BOM（tools/check-ps1-encoding.ps1 会检查）。
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$LogName
)

$ErrorActionPreference = 'Stop'

$exeDir = Split-Path -Parent $Exe
# Only this product's own data directories. Looking in the other product's folder
# finds unrelated / stale logs that can be newer than the real one (2026-12-07).
$productDir = switch -Wildcard ($LogName) {
    'barwright*' { 'BarWright' }
    'shadebar*'  { 'ShadeBar' }
    default      { '' }
}
$candidates = @(
    (Join-Path $exeDir ('data\' + $LogName))
)
if ($productDir -and $env:LOCALAPPDATA) {
    $candidates += (Join-Path $env:LOCALAPPDATA ($productDir + '\' + $LogName))
}

# Kill-on-job-close: when this PowerShell process dies (console closed, Ctrl+C),
# the OS closes the job handle and terminates every process assigned to it.
Add-Type -TypeDefinition @"
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;

public static class PreviewJob
{
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr CreateJobObject(IntPtr attributes, string name);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool SetInformationJobObject(IntPtr job, int infoClass, IntPtr info, uint length);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);

    [StructLayout(LayoutKind.Sequential)]
    private struct JOBOBJECT_BASIC_LIMIT_INFORMATION
    {
        public long PerProcessUserTimeLimit;
        public long PerJobUserTimeLimit;
        public uint LimitFlags;
        public UIntPtr MinimumWorkingSetSize;
        public UIntPtr MaximumWorkingSetSize;
        public uint ActiveProcessLimit;
        public UIntPtr Affinity;
        public uint PriorityClass;
        public uint SchedulingClass;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct IO_COUNTERS
    {
        public ulong ReadOperationCount;
        public ulong WriteOperationCount;
        public ulong OtherOperationCount;
        public ulong ReadTransferCount;
        public ulong WriteTransferCount;
        public ulong OtherTransferCount;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct JOBOBJECT_EXTENDED_LIMIT_INFORMATION
    {
        public JOBOBJECT_BASIC_LIMIT_INFORMATION BasicLimitInformation;
        public IO_COUNTERS IoInfo;
        public UIntPtr ProcessMemoryLimit;
        public UIntPtr JobMemoryLimit;
        public UIntPtr PeakProcessMemoryUsed;
        public UIntPtr PeakJobMemoryUsed;
    }

    private const uint JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE = 0x2000;
    private const int JobObjectExtendedLimitInformation = 9;

    public static IntPtr CreateKillOnClose()
    {
        IntPtr job = CreateJobObject(IntPtr.Zero, null);
        if (job == IntPtr.Zero) { throw new Win32Exception(); }
        var info = new JOBOBJECT_EXTENDED_LIMIT_INFORMATION();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        int length = Marshal.SizeOf(info);
        IntPtr buffer = Marshal.AllocHGlobal(length);
        try
        {
            Marshal.StructureToPtr(info, buffer, false);
            if (!SetInformationJobObject(job, JobObjectExtendedLimitInformation, buffer, (uint)length))
            {
                throw new Win32Exception();
            }
        }
        finally
        {
            Marshal.FreeHGlobal(buffer);
        }
        return job;
    }

    public static void Assign(IntPtr job, IntPtr process)
    {
        if (!AssignProcessToJobObject(job, process)) { throw new Win32Exception(); }
    }
}
"@

$job = [PreviewJob]::CreateKillOnClose()
$started = Get-Date
$app = Start-Process -FilePath $Exe -ArgumentList '--main' -PassThru
try {
    if (-not $app.HasExited) {
        [PreviewJob]::Assign($job, $app.Handle)
    }
} catch {
    # 没放进作业对象就不能保证“关窗即退”，先收掉刚启动的实例再报错。
    if (-not $app.HasExited) { try { $app.Kill() } catch { } }
    throw
}

# Pick the log the launched instance actually writes: a file touched after this
# start wins over a stale file that merely has a newer timestamp from before.
function Get-LogTime {
    param([string]$Path)
    try { (Get-Item -LiteralPath $Path -ErrorAction Stop).LastWriteTime }
    catch { [DateTime]::MinValue }
}
$log = $null
$freshSince = $started.AddSeconds(-2)
for ($i = 0; $i -lt 25; $i++) {
    $fresh = @($candidates |
        Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } |
        Where-Object { (Get-LogTime $_) -ge $freshSince })
    if ($fresh.Count -gt 0) {
        $log = @($fresh | Sort-Object { Get-LogTime $_ } -Descending)[0]
        break
    }
    Start-Sleep -Milliseconds 200
}
if (-not $log) {
    $existing = @($candidates | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf })
    if ($existing.Count -gt 0) {
        $log = @($existing | Sort-Object { Get-LogTime $_ } -Descending)[0]
    } else {
        $log = $candidates[0]
    }
}
$logDir = Split-Path -Parent $log
if (-not (Test-Path -LiteralPath $logDir)) {
    New-Item -ItemType Directory -Force -Path $logDir | Out-Null
}
if (-not (Test-Path -LiteralPath $log)) {
    New-Item -ItemType File -Force -Path $log | Out-Null
}

Write-Host ''
Write-Host "运行日志：$log"
Write-Host "已启动，进程号 $($app.Id)。关闭此窗口即退出软件。"
Write-Host '---- 实时运行日志 ----'
Write-Host ''

# Follow the log AND watch the process: `Get-Content -Wait` never returns when the
# app exits, so a second launcher run left the previous black window behind
# (2026-12-07). Poll instead: read new bytes, and check the process every 200 ms.
$enc = New-Object System.Text.UTF8Encoding($false)
$pos = 0

function Write-NewLogLines {
    param([string]$Path, [ref]$Offset)
    try {
        $fs = [System.IO.File]::Open(
            $Path,
            [System.IO.FileMode]::Open,
            [System.IO.FileAccess]::Read,
            ([System.IO.FileShare]::ReadWrite -bor [System.IO.FileShare]::Delete))
    }
    catch { return }
    try {
        # The log is rotated (.log.1) at app start, so it can suddenly get shorter:
        # restart from the beginning in that case.
        if ($fs.Length -lt $Offset.Value) { $Offset.Value = 0 }
        [void]$fs.Seek($Offset.Value, [System.IO.SeekOrigin]::Begin)
        $reader = New-Object System.IO.StreamReader($fs, $enc)
        $text = $reader.ReadToEnd()
        $Offset.Value = $fs.Length
        if ($text.Length -gt 0) { Write-Host $text.TrimEnd() }
    }
    finally { $fs.Dispose() }
}

# First screen: only the last 20 lines, not the whole (up to 2 MiB) history.
try {
    $tail = @(Get-Content -LiteralPath $log -Encoding UTF8 -Tail 20 -ErrorAction SilentlyContinue)
    foreach ($line in $tail) { Write-Host $line }
    $pos = (Get-Item -LiteralPath $log).Length
}
catch { $pos = 0 }

try {
    while (-not $app.HasExited) {
        Write-NewLogLines -Path $log -Offset ([ref]$pos)
        Start-Sleep -Milliseconds 200
    }
    # Flush whatever the app wrote right before exiting.
    Write-NewLogLines -Path $log -Offset ([ref]$pos)
    Write-Host ''
    Write-Host "软件已退出（进程号 $($app.Id)）。"
}
finally {
    if (-not $app.HasExited) {
        try { $app.Kill() } catch { }
    }
}
