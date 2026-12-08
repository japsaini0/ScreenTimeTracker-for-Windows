#![windows_subsystem = "windows"]

mod database;
mod server;
mod smart_detect;
mod startup;
mod tracker;
mod tray;

use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use chrono::Local;

use database::Database;
use server::start_server;
use tracker::{start_tracker, TrackerState};
use tray::{open_dashboard, quit_previous_tracker, run_tray, show_launch_error};

const PORT: u16 = 49222;

fn get_log_path() -> PathBuf {
    let local_app_data = env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    let dir = local_app_data.join("ScreenTimeTracker");
    let _ = fs::create_dir_all(&dir);
    dir.join("debug.log")
}

pub fn log_debug(msg: &str) {
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(get_log_path())
    {
        let _ = writeln!(f, "[{}] {}", Local::now().format("%H:%M:%S%.3f"), msg);
    }
}

#[derive(Debug, PartialEq)]
enum Dashboard {
    Current,
    Legacy,
    Unknown,
}

fn identify_dashboard(page: &str) -> Dashboard {
    if !page.contains("<title>Screen Time Tracker</title>")
        || !page.contains("id=\"total-time-display\"")
    {
        return Dashboard::Unknown;
    }
    if page.contains("id=\"orbit\"") && page.contains("Activity overview") {
        Dashboard::Current
    } else if page.contains("id=\"startup-btn\"") && page.contains("class=\"brand-icon\"") {
        Dashboard::Legacy
    } else {
        Dashboard::Unknown
    }
}

fn running_dashboard(addr: &SocketAddr) -> io::Result<Dashboard> {
    let timeout = Duration::from_secs(2);
    let mut stream = TcpStream::connect_timeout(addr, timeout)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    write!(stream, "GET / HTTP/1.0\r\nHost: {}\r\nConnection: close\r\n\r\n", addr)?;
    let mut response = String::new();
    stream.take(256 * 1024).read_to_string(&mut response)?;
    let Some((headers, page)) = response.split_once("\r\n\r\n") else {
        return Ok(Dashboard::Unknown);
    };
    if headers.lines().next().and_then(|line| line.split_whitespace().nth(1)) != Some("200") {
        return Ok(Dashboard::Unknown);
    }
    Ok(identify_dashboard(page))
}

fn port_may_be_busy(error: &io::Error) -> bool {
    // An exclusive Windows listener can also cause WSAEACCES on a second bind.
    error.kind() == io::ErrorKind::AddrInUse || error.raw_os_error() == Some(10013)
}

fn dashboard_listener(minimized: bool) -> io::Result<Option<TcpListener>> {
    let addr = SocketAddr::from(([127, 0, 0, 1], PORT));
    match TcpListener::bind(addr) {
        Ok(listener) => return Ok(Some(listener)),
        Err(error) if !port_may_be_busy(&error) => return Err(error),
        Err(_) if minimized => return Ok(None),
        Err(_) => {}
    }
    match running_dashboard(&addr)? {
        Dashboard::Current => {
            open_dashboard(PORT);
            Ok(None)
        }
        Dashboard::Legacy => {
            if quit_previous_tracker() {
                for _ in 0..50 {
                    std::thread::sleep(Duration::from_millis(100));
                    match TcpListener::bind(addr) {
                        Ok(listener) => return Ok(Some(listener)),
                        Err(error) if port_may_be_busy(&error) => continue,
                        Err(error) => return Err(error),
                    }
                }
                if running_dashboard(&addr).ok() == Some(Dashboard::Current) {
                    open_dashboard(PORT);
                    return Ok(None);
                }
            }
            Err(io::Error::other("Quit the previous tracker from its system tray menu, then reopen this executable."))
        }
        Dashboard::Unknown => Err(io::Error::other("Port 49222 is in use by an unrecognized application.")),
    }
}

fn main() {
    std::panic::set_hook(Box::new(|info| {
        log_debug(&format!("FATAL PANIC: {}", info));
    }));

    log_debug("=== App Starting ===");

    let args: Vec<String> = env::args().collect();
    let is_minimized = args.iter().any(|a| a == "--minimized");
    log_debug(&format!("Args: {:?}, is_minimized: {}", args, is_minimized));

    if let Err(error) = launch(is_minimized) {
        if is_minimized {
            log_debug(&error.to_string());
        } else {
            show_launch_error(&format!("Could not open the dashboard.\n\n{}", error));
        }
    }
}

fn launch(is_minimized: bool) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Reserve the port before starting a collector so only one copy records sessions.
    let Some(listener) = dashboard_listener(is_minimized)? else {
        return Ok(());
    };
    let server = tiny_http::Server::from_listener(listener, None)?;

    let db = match Database::new() {
        Ok(db) => {
            log_debug("Database initialized OK");
            Arc::new(db)
        }
        Err(e) => {
            log_debug(&format!("FATAL: DB init failed: {}", e));
            return Err(e.into());
        }
    };

    let state = Arc::new(Mutex::new(TrackerState::default()));

    log_debug("Starting tracker thread...");
    start_tracker(db.clone(), state.clone());

    log_debug("Starting embedded HTTP server...");
    start_server(db.clone(), state.clone(), server);

    if !is_minimized {
        log_debug("Opening dashboard...");
        std::thread::sleep(std::time::Duration::from_millis(150));
        open_dashboard(PORT);
    }

    log_debug("Entering run_tray on main thread...");
    run_tray(PORT, state);

    log_debug("run_tray exited! Main terminating.");
    Ok(())
}

#[cfg(test)]
mod launch_tests {
    use super::*;

    #[test]
    fn distinguishes_current_legacy_and_unrelated_pages() {
        assert_eq!(identify_dashboard(include_str!("ui.html")), Dashboard::Current);
        let legacy = r#"<title>Screen Time Tracker</title><div class="brand-icon"></div>
            <button id="startup-btn"></button><div id="total-time-display"></div>"#;
        assert_eq!(identify_dashboard(legacy), Dashboard::Legacy);
        assert_eq!(identify_dashboard("<title>Activity overview</title>"), Dashboard::Unknown);
    }
}
