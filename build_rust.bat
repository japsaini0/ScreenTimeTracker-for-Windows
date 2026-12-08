@echo off
echo ========================================================
echo   Screen Time Tracker (Rust) - Build Script
echo ========================================================
echo.

set "PATH=%USERPROFILE%\.cargo\bin;%LOCALAPPDATA%\Microsoft\WinGet\Packages\BrechtSanders.WinLibs.POSIX.UCRT_Microsoft.Winget.Source_8wekyb3d8bbwe\mingw64\bin;%PATH%"

cd /d "%~dp0\rust"

echo Building optimized release binary...
cargo build --release

if %errorlevel% neq 0 (
    echo.
    echo ERROR: Build failed.
    pause
    exit /b 1
)

echo.
echo Copying binary to dist...
if not exist "%~dp0\dist" mkdir "%~dp0\dist"
copy /y "%~dp0\rust\target\release\screentime-tracker.exe" "%~dp0\dist\ScreenTimeTracker_Rust.exe"

echo.
echo ========================================================
echo   Build Successful!
echo   Executable: dist\ScreenTimeTracker_Rust.exe
echo ========================================================
echo.
pause
