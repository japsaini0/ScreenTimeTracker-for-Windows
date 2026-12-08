@echo off
setlocal
title Remove Screen Time Tracker
echo Removing the installed Screen Time Tracker and its dashboard shortcuts.
echo.

set "APP_NAME=ScreenTimeTracker"
set "INSTALL_DIR=%LOCALAPPDATA%\ScreenTimeTracker"
set "DATA_DIR=%APPDATA%\ScreenTimeTracker"
set "STARTUP_REG=HKCU\Software\Microsoft\Windows\CurrentVersion\Run"

:: Kill running instance
echo  [1/5] Closing running instances...
taskkill /f /im "ScreenTimeTracker.exe" >nul 2>&1
timeout /t 1 /nobreak >nul

:: Remove startup entry
echo  [2/5] Removing from startup...
reg delete "%STARTUP_REG%" /v "%APP_NAME%" /f >nul 2>&1

:: Remove shortcuts
echo  [3/5] Removing shortcuts...
powershell -NoProfile -Command ^
    "$ErrorActionPreference = 'Stop'; foreach ($folder in 'Programs','DesktopDirectory') {" ^
    "$shortcut = Join-Path ([Environment]::GetFolderPath($folder)) 'Screen Time Tracker.lnk';" ^
    "if (Test-Path -LiteralPath $shortcut) { Remove-Item -LiteralPath $shortcut -Force } }"
if errorlevel 1 (
    echo Could not remove the dashboard shortcuts.
    pause
    exit /b 1
)
:: Remove install directory
echo  [4/5] Removing application files...
if exist "%INSTALL_DIR%" rmdir /s /q "%INSTALL_DIR%"

:: Ask about data
echo  [5/5] Data cleanup...
echo.
set "DELDATA="
set /p DELDATA="  Delete screen time data? (y/N): "
if /i "%DELDATA%"=="y" (
    if exist "%DATA_DIR%" rmdir /s /q "%DATA_DIR%"
    echo        Data deleted.
) else (
    echo        Data preserved at: %DATA_DIR%
)

echo.
echo  Uninstallation complete.
pause
