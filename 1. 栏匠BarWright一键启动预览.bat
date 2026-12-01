@echo off
setlocal
title BarWright - Preview
cd /d "%~dp0"

rem Preview launcher: build the latest target code and open the settings window.
rem It does not use build.ps1, so the dist release archives are left untouched.

echo [1/4] Stopping running BarWright / ShadeBar ...
rem Both products share the same taskbar XAML. Stop them before building:
rem a live process keeps the exe locked, and two payloads would fight each other.
powershell -NoProfile -Command "Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -eq 'barwright-app' -or $_.ProcessName -eq 'shadebar-app' -or $_.ProcessName -like '*BarWright*' -or $_.ProcessName -like '*ShadeBar*' } | Stop-Process -Force -ErrorAction SilentlyContinue"

echo [2/4] Checking payload DLL ...
if not exist "payload\build\ShadeBarTap.dll" (
    echo.
    echo   payload\build\ShadeBarTap.dll is missing.
    echo   The exe embeds it at compile time, so the build cannot run without it.
    echo   Fix: run payload/build.sh from Git Bash once.
    echo.
    pause
    exit /b 1
)

echo [3/4] Building latest code (release) ...
cargo build --release --bin barwright-app
if errorlevel 1 (
    echo.
    echo   Build FAILED - nothing was started. Compiler output is above.
    echo   Tip: "cargo test --release --workspace" is fast and catches most problems first.
    echo.
    pause
    exit /b 1
)

echo [4/4] Starting ...
rem Old instances were stopped before the build: the single-instance mutex
rem will not make this new process exit at once.
start "" "%~dp0target\x86_64-pc-windows-msvc\release\barwright-app.exe" --settings

echo.
echo   Started. Closing the window only hides it to the tray;
echo   use the tray menu to quit completely.
echo.
timeout /t 3 >nul
