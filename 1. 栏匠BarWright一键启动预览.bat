@echo off
rem 栏匠 BarWright - preview launcher
rem
rem 验收用：编译 target\ 最新代码并直接打开设置窗口。
rem 不走 build.ps1，所以不会碰 dist\ 里的已发布存档。
rem
rem 为什么不直接双击 exe：release 目录里那份是上一次编译的结果，
rem 改完代码不重编，看到的就是旧界面。这个脚本保证"看到的就是当前代码"。
setlocal
chcp 65001 >nul
title BarWright - Preview
cd /d "%~dp0"

echo [1/3] Checking payload DLL ...
if not exist "payload\build\ShadeBarTap.dll" (
    echo.
    echo   payload\build\ShadeBarTap.dll is missing.
    echo   The exe embeds it at compile time, so the build cannot run without it.
    echo   Fix: run payload/build.sh from Git Bash once.
    echo.
    pause
    exit /b 1
)

echo [2/3] Building latest code (release) ...
cargo build --release --bin barwright-app
if errorlevel 1 (
    echo.
    echo   Build FAILED - nothing was started. Compiler output is above.
    echo   Tip: "cargo test --workspace" is fast and catches most problems first.
    echo.
    pause
    exit /b 1
)

echo [3/3] Stopping old instances and starting ...
rem 单实例互斥体：旧实例还活着时，新起来的那个会立刻退出，看起来像"没反应"。
rem 两种都要清：target 里那份 barwright-app.exe，以及 dist 里已发布的那份（名字带中文）。
powershell -NoProfile -Command "Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -eq 'barwright-app' -or $_.ProcessName -like '*BarWright*' } | Stop-Process -Force -ErrorAction SilentlyContinue"

start "" "%~dp0target\x86_64-pc-windows-msvc\release\barwright-app.exe" --settings

echo.
echo   Started. Closing the window only hides it to the tray;
echo   use the tray menu to quit completely.
echo.
timeout /t 3 >nul
