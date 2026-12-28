# Screen Time Tracker (Rust)

Windows screen time tracker written in Rust with a system tray icon, SQLite storage, and a local web dashboard.

## Features

- System tray icon with live tooltip, left-click dashboard launch, startup toggle, and quit option.
- Automatic desktop app and browser site categorization.
- Incognito / private browsing exclusion via browser-chrome title checks and Windows UI Automation (`RawViewWalker` checking `BrowserRootView` accessible names and `*AvatarToolbarButton` labels) without reading web page DOM content. Pauses tracking cleanly when a private window is active.
- Idle detection (pauses tracking after 2 minutes without input).
- Local dashboard (`http://127.0.0.1:49222`) with Daily, Weekly, and Lifetime views, averages, expandable breakdowns (up to 50 sessions per app in Daily view), and confirmation-gated deletion:
  - Per-app deletion in Daily, Weekly, and Lifetime views
  - Per-session deletion inside expanded Daily drawers
  - **Delete range** dialog with presets (`Last 15m`, `Last 30m`, `Last 1h`, `Selected day`), custom date-time pickers, a browser-only filter, and live preview counts
  - Deletes rebuild `daily_summary`, sync live totals, and run `VACUUM` + WAL truncate; delete endpoints enforce same-origin and JSON checks
- SQLite database stored at `%APPDATA%\ScreenTimeTracker\screentime.db`.

## Tech Stack

- Rust (`2021` edition)
- `windows` (`Shell_NotifyIconW`, `GetForegroundWindow`, `GetLastInputInfo`, `IUIAutomation`)
- `rusqlite` (bundled SQLite with WAL mode)
- `tiny_http` embedded server on `127.0.0.1:49222`

## Build & Run

- Run prebuilt binary: double-click `run_rust.bat` or `dist\ScreenTimeTracker_Rust.exe`.
- Run tests: `cargo test --locked` inside `rust\` (plus `cargo test --locked -- --ignored --nocapture` for live Chrome/Edge/Brave UIA verification).
- Build from source: run `build_rust.bat` or `cargo build --release --locked` inside `rust\`.
