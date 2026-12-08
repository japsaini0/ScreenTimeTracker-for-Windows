use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use chrono::Local;

use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
};

use crate::database::Database;
use crate::smart_detect::detect_app;

#[derive(Debug, Clone, Default)]
pub struct TrackerState {
    pub current_app: String,
    pub current_category: String,
    pub session_start_time: f64,
    pub today_base_total: f64,
    pub today_total: f64,
    pub is_idle: bool,
}

impl TrackerState {
    pub fn live_today_total(&self) -> f64 {
        if !self.is_idle && self.session_start_time > 0.0 {
            let now = now_secs();
            self.today_base_total + (now - self.session_start_time).max(0.0)
        } else {
            self.today_base_total
        }
    }
}

fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

fn get_idle_seconds() -> f64 {
    unsafe {
        let mut lii = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if GetLastInputInfo(&mut lii).as_bool() {
            let now_tick = GetTickCount();
            let elapsed_ms = now_tick.saturating_sub(lii.dwTime);
            (elapsed_ms as f64) / 1000.0
        } else {
            0.0
        }
    }
}

pub struct ActiveWindow {
    pub hwnd: HWND,
    pub process_name: String,
    pub title: String,
}

pub fn get_active_window(last_hwnd: HWND, last_process: &str) -> Option<ActiveWindow> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }

        // Window title
        let len = GetWindowTextLengthW(hwnd);
        if len == 0 {
            return None;
        }

        let mut title_buf = vec![0u16; (len + 1) as usize];
        let fetched = GetWindowTextW(hwnd, &mut title_buf);
        if fetched == 0 {
            return None;
        }
        let title = String::from_utf16_lossy(&title_buf[..fetched as usize]);

        // Process Name
        let process_name = if hwnd == last_hwnd && !last_process.is_empty() {
            last_process.to_string()
        } else {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 {
                return None;
            }

            let handle_res = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid);
            if let Ok(handle) = handle_res {
                let mut exe_buf = vec![0u16; 512];
                let mut size = 512u32;
                let pwstr = PWSTR(exe_buf.as_mut_ptr());
                let ok = QueryFullProcessImageNameW(handle, PROCESS_NAME_FORMAT(0), pwstr, &mut size);
                let _ = CloseHandle(handle);

                if ok.is_ok() && size > 0 {
                    let full_path = String::from_utf16_lossy(&exe_buf[..size as usize]);
                    full_path
                        .split('\\')
                        .last()
                        .unwrap_or("Unknown")
                        .to_string()
                } else {
                    "Unknown".to_string()
                }
            } else {
                "Unknown".to_string()
            }
        };

        Some(ActiveWindow {
            hwnd,
            process_name,
            title,
        })
    }
}

pub fn start_tracker(db: Arc<Database>, state: Arc<Mutex<TrackerState>>) {
    thread::spawn(move || {
        let mut current_session_id: Option<i64> = None;
        let mut current_display_name = String::new();
        let mut current_category = String::new();
        let mut current_date = Local::now().format("%Y-%m-%d").to_string();

        let mut last_hwnd = HWND(std::ptr::null_mut());
        let mut last_process = String::new();
        let mut last_summary_rebuild = Instant::now();

        // Initial sync and total
        let _ = db.rebuild_daily_summary(&current_date);
        {
            let initial_total = db.get_daily_total(&current_date);
            let mut s = state.lock().unwrap();
            s.today_base_total = initial_total;
            s.today_total = initial_total;
        }

        loop {
            // Check idle: > 120s of no input = user away from desk
            let idle_secs = get_idle_seconds();
            if idle_secs >= 120.0 {
                if let Some(sid) = current_session_id.take() {
                    let _ = db.end_session(sid);
                    let _ = db.rebuild_daily_summary(&current_date);
                    let new_total = db.get_daily_total(&current_date);

                    let mut s = state.lock().unwrap();
                    s.is_idle = true;
                    s.session_start_time = 0.0;
                    s.today_base_total = new_total;
                    s.today_total = new_total;
                    s.current_app = "Idle / Away".to_string();
                    s.current_category = "Other".to_string();
                }

                current_display_name.clear();
                current_category.clear();
                thread::sleep(Duration::from_secs(5));
                continue;
            }

            let today = Local::now().format("%Y-%m-%d").to_string();
            if today != current_date {
                if let Some(sid) = current_session_id.take() {
                    let _ = db.end_session(sid);
                    let _ = db.rebuild_daily_summary(&current_date);
                }
                current_date = today;
                current_display_name.clear();
                current_category.clear();
                let new_total = db.get_daily_total(&current_date);
                let mut s = state.lock().unwrap();
                s.session_start_time = 0.0;
                s.today_base_total = new_total;
                s.today_total = new_total;
            }

            if let Some(active) = get_active_window(last_hwnd, &last_process) {
                last_hwnd = active.hwnd;
                last_process = active.process_name.clone();

                // Skip our own windows if title contains screen time
                let title_lower = active.title.to_lowercase();
                if title_lower.contains("screen time") {
                    thread::sleep(Duration::from_secs(2));
                    continue;
                }

                let (display_name, category) = detect_app(&active.process_name, &active.title);

                if display_name != current_display_name {
                    // App changed: end previous session, start new session
                    if let Some(sid) = current_session_id.take() {
                        let _ = db.end_session(sid);
                    }

                    if let Ok(new_id) = db.start_session(
                        &active.process_name,
                        &display_name,
                        &active.title,
                        &category,
                    ) {
                        current_session_id = Some(new_id);
                        current_display_name = display_name.clone();
                        current_category = category.clone();

                        let base_total = db.get_daily_total_excluding(&current_date, Some(new_id));
                        let now = now_secs();
                        let mut s = state.lock().unwrap();
                        s.is_idle = false;
                        s.current_app = display_name;
                        s.current_category = category;
                        s.session_start_time = now;
                        s.today_base_total = base_total;
                        s.today_total = base_total;
                    }
                } else {
                    // Same app ongoing: update duration in DB
                    if let Some(sid) = current_session_id {
                        let _ = db.update_session_duration(sid);
                    }
                }
            } else {
                // No active foreground window (screen locked / desktop idle)
                if let Some(sid) = current_session_id.take() {
                    let _ = db.end_session(sid);
                    let _ = db.rebuild_daily_summary(&current_date);
                    let new_total = db.get_daily_total(&current_date);

                    let mut s = state.lock().unwrap();
                    s.session_start_time = 0.0;
                    s.today_base_total = new_total;
                    s.today_total = new_total;
                }
                current_display_name.clear();
                current_category.clear();
            }

            // Periodically rebuild summary every 60 seconds
            if last_summary_rebuild.elapsed() >= Duration::from_secs(60) {
                let _ = db.rebuild_daily_summary(&current_date);
                let base_total = db.get_daily_total_excluding(&current_date, current_session_id);
                let new_total = db.get_daily_total(&current_date);
                {
                    let mut s = state.lock().unwrap();
                    s.today_base_total = base_total;
                    s.today_total = new_total;
                }
                last_summary_rebuild = Instant::now();
            }

            thread::sleep(Duration::from_secs(2));
        }
    });
}
