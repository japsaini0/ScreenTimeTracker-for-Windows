# SOT (Screen Time Tracker)

A lightweight Windows screen time tracker built with Python and PySide6, using SQLite for local persistence.

## Features

- Tracks active foreground applications and browser tabs with automatic categorization.
- Idle detection pauses tracking after keyboard/mouse inactivity.
- System tray app with a dark-mode daily and weekly usage dashboard.
- Local SQLite storage (`%APPDATA%\ScreenTimeTracker\screentime.db`).

## Build & Install

- Build executable: `build.bat` (outputs `dist\ScreenTimeTracker.exe`)
- Install with shortcuts and startup entry: `install.bat`
- Uninstall: `uninstall.bat`
