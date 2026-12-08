#![windows_subsystem = "windows"]

mod database;
mod server;
mod smart_detect;
mod startup;
mod tracker;
mod tray;

use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use chrono::Local;

use database::Database;
use server::start_server;
use tracker::{start_tracker, TrackerState};
use tray::{open_dashboard, run_tray};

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

fn main() {
    std::panic::set_hook(Box::new(|info| {
        log_debug(&format!("FATAL PANIC: {}", info));
    }));

    log_debug("=== App Starting ===");

    let args: Vec<String> = env::args().collect();
    let is_minimized = args.iter().any(|a| a == "--minimized");
    log_debug(&format!("Args: {:?}, is_minimized: {}", args, is_minimized));

    // Check if an instance is already running
    if TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], PORT)),
        Duration::from_millis(300),
    ).is_ok() {
        log_debug("Existing instance detected on port 49222.");
        if !is_minimized {
            log_debug("Triggering dashboard launch for existing instance...");
            open_dashboard(PORT);
        }
        return;
    }

    let db = match Database::new() {
        Ok(db) => {
            log_debug("Database initialized OK");
            Arc::new(db)
        }
        Err(e) => {
            log_debug(&format!("FATAL: DB init failed: {}", e));
            return;
        }
    };

    let state = Arc::new(Mutex::new(TrackerState::default()));

    log_debug("Starting tracker thread...");
    start_tracker(db.clone(), state.clone());

    log_debug("Starting embedded HTTP server...");
    start_server(db.clone(), state.clone(), PORT);

    if !is_minimized {
        log_debug("Opening dashboard...");
        std::thread::sleep(std::time::Duration::from_millis(150));
        open_dashboard(PORT);
    }

    log_debug("Entering run_tray on main thread...");
    run_tray(PORT, state);

    log_debug("run_tray exited! Main terminating.");
}
