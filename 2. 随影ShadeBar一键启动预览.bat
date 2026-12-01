@echo off
setlocal
title ShadeBar - Preview
cd /d "%~dp0"

rem Preview launcher: build the latest target code and open the settings window.
rem It does not use build.ps1, so the dist release archives are left untouched.

echo [1/3] Stopping running BarWright / ShadeBar ...
rem Both products share the same taskbar XAML. Stop them before building:
rem a live process keeps the exe locked, and two payloads would fight each other.
powershell -NoProfile -Command "Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -eq 'barwright-app' -or $_.ProcessName -eq 'shadebar-app' -or $_.ProcessName -like '*BarWright*' -or $_.ProcessName -like '*ShadeBar*' } | Stop-Process -Force -ErrorAction SilentlyContinue"

echo [2/3] Building latest ShadeBar ...
cargo build --release --bin shadebar-app
if errorlevel 1 (
    echo Build FAILED. Preview not started.
    pause
    exit /b 1
)

echo [3/3] Starting preview ...
start "" "%~dp0target\x86_64-pc-windows-msvc\release\shadebar-app.exe" --ui

echo.
echo   Started. Closing the window only hides it to the tray;
echo   use the tray menu to quit completely.
echo.
timeout /t 3 >nul
