@echo off
setlocal
title Screen Time Tracker (Rust Edition) - Installer
echo.
echo  ======================================================
echo     Screen Time Tracker (Rust) - Installer           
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
    call "%~dp0build_rust.bat"
)

echo [1/5] Closing any running instances...
taskkill /f /im "%EXE_NAME%" >nul 2>&1
timeout /t 1 /nobreak >nul

echo [2/5] Creating install directory...
if not exist "%INSTALL_DIR%" mkdir "%INSTALL_DIR%"

echo [3/5] Installing Rust executable...
copy /y "%SOURCE_EXE%" "%INSTALL_DIR%\%EXE_NAME%" >nul
if %errorlevel% neq 0 (
    echo [ERROR] Failed to copy executable.
    pause
    exit /b 1
)

echo [4/5] Creating Start Menu and Desktop shortcuts...
powershell -NoProfile -Command ^
    "$ws = New-Object -ComObject WScript.Shell; " ^
    "$s1 = $ws.CreateShortcut('%APPDATA%\Microsoft\Windows\Start Menu\Programs\Screen Time Tracker.lnk'); " ^
    "$s1.TargetPath = '%INSTALL_DIR%\%EXE_NAME%'; $s1.WorkingDirectory = '%INSTALL_DIR%'; $s1.IconLocation = '%INSTALL_DIR%\%EXE_NAME%,0'; $s1.Save(); " ^
    "$s2 = $ws.CreateShortcut('%USERPROFILE%\Desktop\Screen Time Tracker.lnk'); " ^
    "$s2.TargetPath = '%INSTALL_DIR%\%EXE_NAME%'; $s2.WorkingDirectory = '%INSTALL_DIR%'; $s2.IconLocation = '%INSTALL_DIR%\%EXE_NAME%,0'; $s2.Save();"

echo [5/5] Registering Windows auto-start...
reg add "%STARTUP_REG%" /v "%APP_NAME%" /t REG_SZ /d "\"%INSTALL_DIR%\%EXE_NAME%\" --minimized" /f >nul 2>&1

echo.
echo ======================================================
echo   Installation Complete!
echo   App registered in Windows Start Menu and Desktop.
echo ======================================================
echo.
start "" "%INSTALL_DIR%\%EXE_NAME%"
