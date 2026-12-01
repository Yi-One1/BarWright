@echo off
setlocal
title BarWright - Preview
cd /d "%~dp0"

rem Preview launcher: build the latest target\ code and open the settings window.
rem It does not use build.ps1, so the dist\ release archives are left untouched.
rem Why not just double-click the exe: the copy in release\ is whatever was
rem compiled last time. This script guarantees "what you see is the current code".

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
rem Single-instance mutex: a live old instance makes the new one exit at once.
rem Clear both names: barwright-app.exe from target\, and the published copy in dist\.
powershell -NoProfile -Command "Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -eq 'barwright-app' -or $_.ProcessName -like '*BarWright*' } | Stop-Process -Force -ErrorAction SilentlyContinue"

start "" "%~dp0target\x86_64-pc-windows-msvc\release\barwright-app.exe" --settings

echo.
echo   Started. Closing the window only hides it to the tray;
echo   use the tray menu to quit completely.
echo.
timeout /t 3 >nul