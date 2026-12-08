@echo off
setlocal
title Open Screen Time Tracker
set "EXE=%~dp0dist\ScreenTimeTracker_Rust.exe"
if not exist "%EXE%" (
    echo Building the dashboard for the first launch...
    call "%~dp0build_rust.bat" --from-script
    if errorlevel 1 goto failed
)
echo Opening Activity overview...
start "" "%EXE%"
if not errorlevel 1 exit /b 0
:failed
echo Could not launch "%EXE%".
pause
exit /b 1
