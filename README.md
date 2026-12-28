# SOT (Screen Time Tracker)

A lightweight Windows screen time tracker written in Rust with a system tray controller, SQLite persistence, and a local web dashboard.

## Open the dashboard on Windows

Double-click **run_rust.bat** in this folder. The charcoal **Activity overview** screen has a copper ring beside the screen time counter and Daily, Weekly, and Lifetime tabs. The launcher uses `dist\ScreenTimeTracker_Rust.exe`. You can also open that executable directly.

Opening the new executable reuses a running Activity overview dashboard. If it finds the previous Rust dashboard, it asks that tracker to quit through its tray window and starts the new copy using the same screen time database.

To update your **Desktop shortcut, Start Menu shortcut, and Windows startup copy**, run **install.bat** from this folder. To package changes you make to `rust/src/ui.html`, `ui.css`, or `ui.js`, run **build_rust.bat**.

## Features

- Active foreground window and browser tab detection (categorizes desktop apps and websites).
- **Incognito / private browsing exclusion** across browsers (Chrome, Edge, Brave, Comet, Chromium, Firefox, Opera, Vivaldi, Arc, Safari, and Internet Explorer):
  - Checks both browser-chrome window titles (`New Incognito Tab`, `[InPrivate]`, `— Private Browsing`, `New Private Tab/Window`, `Private Window with Tor`, etc.) and Windows UI Automation (`RawViewWalker` inspecting `BrowserRootView` accessible names and `*AvatarToolbarButton` labels) without scanning web page DOM content.
  - Preserves the last known state on the same window handle (for example, during fullscreen video) and immediately pauses tracking when a private window is focused — ending any prior session without writing the private site, title, or duration to SQLite, the dashboard pill, or the tray tooltip.
- Idle detection that pauses tracking after 2 minutes of keyboard/mouse inactivity.
- System tray icon with live tooltip, dashboard launcher, Windows startup toggle, and quit menu.
- Local web dashboard (`http://127.0.0.1:49222`) with:
  - Daily, Weekly, and Lifetime views
  - Always-visible summary strip for Lifetime Total, All-Time Daily Average, and 7-Day Daily Average
  - 7-day and 12-week bar charts with daily-average reference lines
  - Expandable per-app session details (up to 50 sessions per app in Daily view) and weekly day-by-day breakdowns
  - Built-in deletion controls with confirmation dialogs:
    - Per-app delete button in Daily (selected day), Weekly (7-day window), and Lifetime (all history) views
    - Per-session delete button inside expanded Daily app drawers
    - **Delete range** dialog with presets (`Last 15m`, `Last 30m`, `Last 1h`, `Selected day`), custom `From` / `To` date-time pickers, a **Browser / website entries only** toggle, and a live preview count
    - Automatic `daily_summary` rebuilds, live total sync, and `VACUUM` + WAL truncate after deletion so removed titles do not linger in SQLite free pages
    - Cross-origin and non-JSON protection (`403`) on delete endpoints
- Local SQLite storage (`%APPDATA%\ScreenTimeTracker\screentime.db`) using WAL mode.

## Project Structure

- `rust/` - Main Rust application (`rusqlite`, `tiny_http`, `windows` with `Win32_UI_Accessibility` and `Win32_System_Com`, `chrono`, `regex`)
- `build_rust.bat` - Builds the release executable into `dist\ScreenTimeTracker_Rust.exe`
- `install.bat` - Installs to `%LOCALAPPDATA%\ScreenTimeTracker`, creates shortcuts, and configures auto-start
- `run_rust.bat` - Launches `dist\ScreenTimeTracker_Rust.exe`
- `uninstall.bat` - Removes installed files, shortcuts, and startup registration (with an option to keep data)
- `python-version/` - Older Python/PySide6 prototype (not required for the Rust app; kept for reference)

## Build & Test from Source

Requires Rust (`cargo` / `rustc`) on Windows (with MinGW-w64 `gcc`/`windres` or MSVC toolchain):

```bat
build_rust.bat
```

Or manually:

```bat
cd rust
cargo test --locked
cargo build --release --locked
```

An optional live browser UI Automation check (launches temporary isolated Chrome, Edge, and Brave windows) can be run with:

```bat
cargo test --locked -- --ignored --nocapture
```

The release executable is written to `rust\target\release\screentime-tracker.exe` (and copied to `dist\ScreenTimeTracker_Rust.exe` by `build_rust.bat`).

## Install

Run `install.bat` after building, or download the prebuilt `ScreenTimeTracker_Rust.exe` (or `ScreenTimeTracker_Rust-Windows-x64.zip` bundle) from the repository Releases page.
