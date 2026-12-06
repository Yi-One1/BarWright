@echo off
setlocal
title BarWright - Preview
cd /d "%~dp0"

rem Preview launcher: build the latest target code and open the main window.
rem It does not use build.ps1, so the dist release archives are left untouched.

echo [1/5] Stopping running BarWright / ShadeBar ...
rem Both products share the same taskbar XAML. Stop them before building:
rem a live process keeps the exe locked, and two payloads would fight each other.
powershell -NoProfile -Command "Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -eq 'barwright-app' -or $_.ProcessName -eq 'shadebar-app' -or $_.ProcessName -like '*BarWright*' -or $_.ProcessName -like '*ShadeBar*' } | Stop-Process -Force -ErrorAction SilentlyContinue"

echo [2/5] Checking payload DLL ...
if not exist "payload\build\ShadeBarTap.dll" (
    echo.
    echo   payload\build\ShadeBarTap.dll is missing.
    echo   The exe embeds it at compile time, so the build cannot run without it.
    echo   Fix: run payload/build.sh from Git Bash once.
    echo.
    pause
    exit /b 1
)

echo [3/5] Building latest code (release) ...
cargo build --release --bin barwright-app
if errorlevel 1 (
    echo.
    echo   Build FAILED - nothing was started. Compiler output is above.
    echo   Tip: "cargo test --release --workspace" is fast and catches most problems first.
    echo.
    pause
    exit /b 1
)

echo [4/5] Restarting Explorer if the payload changed ...
rem The payload DLL is injected into Explorer. An already-loaded old payload
rem keeps running and the new one is skipped, so a changed DLL needs an
rem Explorer restart. UI-only changes leave the DLL untouched and skip this.
set "STAMP=payload\build\.explorer-payload-hash"
set "NEWHASH="
set "OLDHASH="
for /f %%H in ('powershell -NoProfile -Command "(Get-FileHash -Algorithm SHA256 'payload\build\ShadeBarTap.dll').Hash"') do set "NEWHASH=%%H"
if exist "%STAMP%" set /p OLDHASH=<"%STAMP%"
if /I "%NEWHASH%"=="%OLDHASH%" (
    echo   Payload unchanged - no Explorer restart.
) else (
    echo   Payload changed - restarting Explorer ...
    taskkill /f /im explorer.exe >nul 2>&1
    timeout /t 1 >nul
    start "" explorer.exe
    timeout /t 2 >nul
    >"%STAMP%" echo %NEWHASH%
)

echo [5/5] Starting ...
rem Old instances were stopped before the build: the single-instance mutex
rem will not make this new process exit at once.
start "" "%~dp0target\x86_64-pc-windows-msvc\release\barwright-app.exe" --main

echo.
echo   Started. Closing the window only hides it to the tray;
echo   use the tray menu to quit completely.
echo.
set "RUNTIME_LOG=%LOCALAPPDATA%\ShadeBar\barwright-runtime.log"
if not exist "%RUNTIME_LOG%" if exist "%LOCALAPPDATA%\BarWright\barwright-runtime.log" set "RUNTIME_LOG=%LOCALAPPDATA%\BarWright\barwright-runtime.log"
if not exist "%RUNTIME_LOG%" if exist "%~dp0target\x86_64-pc-windows-msvc\release\data\barwright-runtime.log" set "RUNTIME_LOG=%~dp0target\x86_64-pc-windows-msvc\release\data\barwright-runtime.log"
for %%D in ("%RUNTIME_LOG%") do if not exist "%%~dpD" mkdir "%%~dpD" >nul 2>&1
if not exist "%RUNTIME_LOG%" type nul > "%RUNTIME_LOG%"
echo   Runtime log: %RUNTIME_LOG%
echo   Streaming it live below. Keep this window open to watch operations;
echo   close the window when done - the tray app keeps running.
echo.
powershell -NoProfile -Command "Get-Content -LiteralPath '%RUNTIME_LOG%' -Encoding UTF8 -Wait -Tail 20"
echo.
echo   Log stream ended. Press any key to close this launcher window.
pause >nul
