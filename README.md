# SOT (Screen Time Tracker)

A lightweight Windows screen time tracker written in Rust with a system tray controller, SQLite persistence, and a local web dashboard.

## Open the dashboard on Windows

Double-click **run_rust.bat** in this folder. The charcoal **Activity overview** screen has a copper ring beside the screen time counter and Daily, Weekly, and Lifetime tabs. The launcher uses `dist\ScreenTimeTracker_Rust.exe`. You can also open that executable directly.

Opening the new executable reuses a running Activity overview dashboard. If it finds the previous Rust dashboard, it asks that tracker to quit through its tray window and starts the new copy using the same screen time database.

To update your **Desktop shortcut, Start Menu shortcut, and Windows startup copy**, run **install.bat** from this folder. To package changes you make to `rust/src/ui.html`, `ui.css`, or `ui.js`, run **build_rust.bat**.

## Features

- Active foreground window and browser tab detection (categorizes desktop apps and websites).
- Idle detection that pauses tracking after 2 minutes of keyboard/mouse inactivity.
- System tray icon with live tooltip, dashboard launcher, Windows startup toggle, and quit menu.
- Local web dashboard (`http://127.0.0.1:49222`) with:
  - Daily, Weekly, and Lifetime views
  - Always-visible summary strip for Lifetime Total, All-Time Daily Average, and 7-Day Daily Average
  - 7-day and 12-week bar charts with daily-average reference lines
  - Expandable per-app session details and weekly day-by-day breakdowns
- Local SQLite storage (`%APPDATA%\ScreenTimeTracker\screentime.db`) using WAL mode.

## Project Structure

- `rust/` - Main Rust application (`rusqlite`, `tiny_http`, `windows`, `chrono`, `regex`)
- `build_rust.bat` - Builds the release executable into `dist\ScreenTimeTracker_Rust.exe`
- `install.bat` - Installs to `%LOCALAPPDATA%\ScreenTimeTracker`, creates shortcuts, and configures auto-start
- `run_rust.bat` - Launches `dist\ScreenTimeTracker_Rust.exe`
- `uninstall.bat` - Removes installed files, shortcuts, and startup registration (with an option to keep data)
- `python-version/` - Older Python/PySide6 prototype (not required for the Rust app; kept for reference)

## Build from Source

Requires Rust (`cargo` / `rustc`) on Windows (with MinGW-w64 `gcc`/`windres` or MSVC toolchain):

```bat
build_rust.bat
```

Or manually:

```bat
cd rust
cargo build --release
```

The release executable is written to `rust\target\release\screentime-tracker.exe` (and copied to `dist\ScreenTimeTracker_Rust.exe` by `build_rust.bat`).

## Install

Run `install.bat` after building, or download the prebuilt `ScreenTimeTracker_Rust.exe` from the repository Releases page.
