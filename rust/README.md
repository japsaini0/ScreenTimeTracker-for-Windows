# Screen Time Tracker (Rust)

Windows screen time tracker written in Rust with a system tray icon, SQLite storage, and a local web dashboard.

## Features

- System tray icon with live tooltip, left-click dashboard launch, startup toggle, and quit option.
- Automatic desktop app and browser site categorization.
- Idle detection (pauses tracking after 2 minutes without input).
- Local dashboard (`http://127.0.0.1:49222`) with Daily, Weekly, and Lifetime views, averages, and expandable breakdowns.
- SQLite database stored at `%APPDATA%\ScreenTimeTracker\screentime.db`.

## Tech Stack

- Rust (`2021` edition)
- `windows` (`Shell_NotifyIconW`, `GetForegroundWindow`, `GetLastInputInfo`)
- `rusqlite` (bundled SQLite with WAL mode)
- `tiny_http` embedded server on `127.0.0.1:49222`

## Build & Run

- Run prebuilt binary: double-click `run_rust.bat` or `dist\ScreenTimeTracker_Rust.exe`.
- Build from source: run `build_rust.bat` or `cargo build --release` inside `rust\`.
