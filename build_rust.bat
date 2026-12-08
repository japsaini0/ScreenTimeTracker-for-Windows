@echo off
setlocal
title Build Screen Time Tracker
set "PATH=%USERPROFILE%\.cargo\bin;%LOCALAPPDATA%\Microsoft\WinGet\Packages\BrechtSanders.WinLibs.POSIX.UCRT_Microsoft.Winget.Source_8wekyb3d8bbwe\mingw64\bin;%PATH%"
set "DIST=%~dp0dist"
set "EXE=%DIST%\ScreenTimeTracker_Rust.exe"
set "STAGED=%DIST%\ScreenTimeTracker_%RANDOM%_%RANDOM%.building"

echo Building Screen Time Tracker with the dark Activity overview dashboard...
cargo build --release --locked --manifest-path "%~dp0rust\Cargo.toml" --target-dir "%~dp0rust\target"
if errorlevel 1 goto failed
if not exist "%DIST%\" mkdir "%DIST%"
if not exist "%DIST%\" goto failed

copy /b /y "%~dp0rust\target\release\screentime-tracker.exe" "%STAGED%" >nul
if errorlevel 1 goto failed
move /y "%STAGED%" "%EXE%" >nul
if errorlevel 1 (
    echo Could not replace the packaged app. If it is running, choose Quit from its tray menu and rebuild.
    goto failed
)
echo Built "%EXE%"
echo Double-click run_rust.bat to open Activity overview.
exit /b 0

:failed
if exist "%STAGED%" del /q "%STAGED%"
echo Build failed.
if /i not "%~1"=="--from-script" pause
exit /b 1
