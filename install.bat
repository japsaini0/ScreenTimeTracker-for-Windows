@echo off
setlocal
title Install or update Screen Time Tracker
echo.
echo  ======================================================
echo     Screen Time Tracker - Install Activity overview
echo  ======================================================
echo.

set "APP_NAME=ScreenTimeTracker"
set "INSTALL_DIR=%LOCALAPPDATA%\ScreenTimeTracker"
set "EXE_NAME=ScreenTimeTracker.exe"
set "SOURCE_EXE=%~dp0dist\ScreenTimeTracker_Rust.exe"
set "STARTUP_REG=HKCU\Software\Microsoft\Windows\CurrentVersion\Run"

if not exist "%SOURCE_EXE%" (
    echo [ERROR] ScreenTimeTracker_Rust.exe not found in dist\
    echo         Running build_rust.bat first...
    call "%~dp0build_rust.bat" --from-script
    if errorlevel 1 (
        echo Installation stopped because the dashboard build failed.
        pause
        exit /b 1
    )
)

echo [1/5] Closing any running instances...
taskkill /f /im "%EXE_NAME%" >nul 2>&1
timeout /t 1 /nobreak >nul

echo [2/5] Creating install directory...
if not exist "%INSTALL_DIR%" mkdir "%INSTALL_DIR%"

echo [3/5] Installing the packaged Activity overview dashboard...
copy /y "%SOURCE_EXE%" "%INSTALL_DIR%\%EXE_NAME%" >nul
if %errorlevel% neq 0 (
    echo [ERROR] Failed to copy executable.
    pause
    exit /b 1
)

echo [4/5] Creating Start Menu and Desktop shortcuts...
powershell -NoProfile -Command ^
    "$ErrorActionPreference = 'Stop'; $ws = New-Object -ComObject WScript.Shell;" ^
    "foreach ($folder in 'Programs','DesktopDirectory') { $path = Join-Path ([Environment]::GetFolderPath($folder)) 'Screen Time Tracker.lnk';" ^
    "$link = $ws.CreateShortcut($path); $link.TargetPath = Join-Path $env:INSTALL_DIR $env:EXE_NAME; $link.WorkingDirectory = $env:INSTALL_DIR;" ^
    "$link.Description = 'Open the Activity overview dashboard'; $link.IconLocation = $link.TargetPath + ',0'; $link.Save() }"
if errorlevel 1 goto setup_failed

echo [5/5] Registering Windows auto-start...
reg add "%STARTUP_REG%" /v "%APP_NAME%" /t REG_SZ /d "\"%INSTALL_DIR%\%EXE_NAME%\" --minimized" /f >nul 2>&1
if errorlevel 1 goto setup_failed

echo.
echo ======================================================
echo   Installation Complete!
echo   App registered in Windows Start Menu and Desktop.
echo ======================================================
echo.
start "" "%INSTALL_DIR%\%EXE_NAME%"
exit /b %errorlevel%

:setup_failed
echo Could not finish setting up shortcuts or Windows startup.
pause
exit /b 1
