use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use chrono::Local;

use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, UIA_DocumentControlTypeId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
};

use crate::database::Database;
use crate::smart_detect::{
    detect_app, is_browser, is_private_avatar_label, is_private_browsing_title,
};

#[derive(Debug, Clone, Default)]
pub struct TrackerState {
    pub current_app: String,
    pub current_category: String,
    pub current_session_id: Option<i64>,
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

enum UiaProbe {
    Private,
    Normal,
    Unknown,
}

struct PrivateWindowDetector {
    uia: Option<IUIAutomation>,
    last_hwnd: isize,
    last_is_private: bool,
}

impl PrivateWindowDetector {
    fn new() -> Self {
        let uia = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()
        };
        Self {
            uia,
            last_hwnd: 0,
            last_is_private: false,
        }
    }

    fn is_private(&mut self, hwnd: HWND, process_name: &str, title: &str) -> bool {
        if !is_browser(process_name) {
            self.last_hwnd = 0;
            self.last_is_private = false;
            return false;
        }

        let hwnd_val = hwnd.0 as isize;
        if is_private_browsing_title(process_name, title) {
            self.last_hwnd = hwnd_val;
            self.last_is_private = true;
            return true;
        }

        let probe = match &self.uia {
            Some(uia) => probe_browser_uia(uia, hwnd, process_name),
            None => UiaProbe::Unknown,
        };

        match probe {
            UiaProbe::Private => {
                self.last_hwnd = hwnd_val;
                self.last_is_private = true;
                true
            }
            UiaProbe::Normal => {
                self.last_hwnd = hwnd_val;
                self.last_is_private = false;
                false
            }
            UiaProbe::Unknown => {
                // Keep the last known state on the same window (e.g., fullscreen hides the toolbar).
                if hwnd_val == self.last_hwnd {
                    self.last_is_private
                } else {
                    self.last_hwnd = hwnd_val;
                    self.last_is_private = false;
                    false
                }
            }
        }
    }
}

fn probe_browser_uia(uia: &IUIAutomation, hwnd: HWND, process_name: &str) -> UiaProbe {
    const MAX_VISITED: usize = 400;
    const MAX_DEPTH: usize = 10;

    unsafe {
        let Ok(root) = uia.ElementFromHandle(hwnd) else {
            return UiaProbe::Unknown;
        };

        if let Ok(root_name) = root.CurrentName() {
            if is_private_browsing_title(process_name, &root_name.to_string()) {
                return UiaProbe::Private;
            }
        }

        let Ok(walker) = uia.RawViewWalker() else {
            return UiaProbe::Unknown;
        };

        let mut queue: VecDeque<(IUIAutomationElement, usize)> = VecDeque::new();
        queue.push_back((root, 0));
        let mut visited = 0usize;

        while let Some((el, depth)) = queue.pop_front() {
            if visited >= MAX_VISITED {
                break;
            }
            visited += 1;

            // Never descend into web page DOM content to keep checks fast and avoid false positives.
            if let Ok(ctrl_type) = el.CurrentControlType() {
                if ctrl_type == UIA_DocumentControlTypeId {
                    continue;
                }
            }

            if let Ok(class_name) = el.CurrentClassName() {
                let cls = class_name.to_string();
                if cls.ends_with("BrowserRootView") {
                    if let Ok(name) = el.CurrentName() {
                        if is_private_browsing_title(process_name, &name.to_string()) {
                            return UiaProbe::Private;
                        }
                    }
                }
                if cls.ends_with("AvatarToolbarButton") {
                    let label = el
                        .CurrentName()
                        .map(|n| n.to_string())
                        .unwrap_or_default();
                    return if is_private_avatar_label(&label) {
                        UiaProbe::Private
                    } else {
                        UiaProbe::Normal
                    };
                }
            }

            if depth >= MAX_DEPTH {
                continue;
            }

            let mut child_opt = walker.GetFirstChildElement(&el).ok();
            while let Some(child) = child_opt {
                let next = walker.GetNextSiblingElement(&child).ok();
                queue.push_back((child, depth + 1));
                child_opt = next;
            }
        }

        UiaProbe::Unknown
    }
}

pub fn start_tracker(db: Arc<Database>, state: Arc<Mutex<TrackerState>>) {
    thread::spawn(move || {
        let mut current_session_id: Option<i64> = None;
        let mut current_display_name = String::new();
        let mut current_category = String::new();
        let mut current_date = Local::now().format("%Y-%m-%d").to_string();
        let mut private_detector = PrivateWindowDetector::new();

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
                    s.current_session_id = None;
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
                s.current_session_id = None;
                s.session_start_time = 0.0;
                s.today_base_total = new_total;
                s.today_total = new_total;
            }

            if let Some(active) = get_active_window(last_hwnd, &last_process) {
                last_hwnd = active.hwnd;
                last_process = active.process_name.clone();

                // Skip incognito/private browser windows without recording title, site, or time.
                if private_detector.is_private(active.hwnd, &active.process_name, &active.title) {
                    if let Some(sid) = current_session_id.take() {
                        let _ = db.end_session(sid);
                        let _ = db.rebuild_daily_summary(&current_date);
                        let new_total = db.get_daily_total(&current_date);

                        let mut s = state.lock().unwrap();
                        s.is_idle = true;
                        s.current_session_id = None;
                        s.session_start_time = 0.0;
                        s.today_base_total = new_total;
                        s.today_total = new_total;
                        s.current_app = "Tracking paused".to_string();
                        s.current_category = "Other".to_string();
                    } else {
                        let mut s = state.lock().unwrap();
                        if !s.is_idle || s.session_start_time != 0.0 || s.current_session_id.is_some() {
                            s.is_idle = true;
                            s.current_session_id = None;
                            s.session_start_time = 0.0;
                            s.current_app = "Tracking paused".to_string();
                            s.current_category = "Other".to_string();
                        }
                    }
                    current_display_name.clear();
                    current_category.clear();
                    thread::sleep(Duration::from_secs(2));
                    continue;
                }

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
                        s.current_session_id = Some(new_id);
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
                    s.current_session_id = None;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::process::Command;
    use windows::Win32::Foundation::{BOOL, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, IsWindowVisible};

    struct EnumCtx {
        target_pids: Vec<u32>,
        found: Vec<HWND>,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let ctx = &mut *(lparam.0 as *mut EnumCtx);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if !ctx.target_pids.contains(&pid) {
            return BOOL(1);
        }
        let mut cls = [0u16; 128];
        let len = GetClassNameW(hwnd, &mut cls);
        if len > 0 && String::from_utf16_lossy(&cls[..len as usize]) == "Chrome_WidgetWin_1" {
            let tlen = GetWindowTextLengthW(hwnd);
            if tlen > 0 {
                ctx.found.push(hwnd);
            }
        }
        BOOL(1)
    }

    fn detect_in_temp_browser(
        detector: &mut PrivateWindowDetector,
        exe: &str,
        proc_name: &str,
        extra_args: &[&str],
    ) -> bool {
        let dir_name = format!(
            "sot_rust_probe_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let profile_dir: PathBuf = std::env::temp_dir().join(dir_name);
        std::fs::create_dir_all(&profile_dir).unwrap();

        let mut cmd = Command::new(exe);
        cmd.arg(format!("--user-data-dir={}", profile_dir.display()))
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .args(extra_args);
        let child = cmd.spawn().expect("failed to launch browser");
        let root_pid = child.id();

        let mut detected = None;
        for _ in 0..20 {
            thread::sleep(Duration::from_millis(500));
            let ps = format!(
                "Get-CimInstance Win32_Process | Where-Object {{ $_.CommandLine -like '*{}*' -or $_.ProcessId -eq {} }} | Select-Object -ExpandProperty ProcessId",
                profile_dir.file_name().unwrap().to_string_lossy(),
                root_pid
            );
            let out = Command::new("powershell")
                .args(["-NoProfile", "-Command", &ps])
                .output()
                .unwrap();
            let pids: Vec<u32> = String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter_map(|l| l.trim().parse().ok())
                .collect();
            let mut ctx = EnumCtx {
                target_pids: pids,
                found: Vec::new(),
            };
            unsafe {
                let _ = EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut _ as isize));
            }
            if let Some(&hwnd) = ctx.found.first() {
                let len = unsafe { GetWindowTextLengthW(hwnd) };
                let mut buf = vec![0u16; (len + 1) as usize];
                let got = unsafe { GetWindowTextW(hwnd, &mut buf) };
                let title = String::from_utf16_lossy(&buf[..got as usize]);
                if title.contains("TestSite") || title.contains("Incognito") || title.contains("about:blank") {
                    let t0 = Instant::now();
                    let res = detector.is_private(hwnd, proc_name, &title);
                    println!("[{}] title='{}' -> is_private={} ({:?})", proc_name, title, res, t0.elapsed());
                    detected = Some(res);
                    break;
                }
            }
        }

        let kill_ps = format!(
            "Get-CimInstance Win32_Process | Where-Object {{ $_.CommandLine -like '*{}*' -or $_.ProcessId -eq {} }} | ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }}",
            profile_dir.file_name().unwrap().to_string_lossy(),
            root_pid
        );
        let _ = Command::new("powershell")
            .args(["-NoProfile", "-Command", &kill_ps])
            .output();
        thread::sleep(Duration::from_millis(400));
        let _ = std::fs::remove_dir_all(&profile_dir);

        detected.expect("did not find browser window")
    }

    #[test]
    #[ignore = "launches temporary Chrome/Edge/Brave windows to verify live UIA detection"]
    fn verifies_live_browser_incognito_detection() {
        let mut detector = PrivateWindowDetector::new();
        assert!(detector.uia.is_some(), "IUIAutomation failed to initialize");

        let chrome = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
        let edge = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
        let brave = r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe";

        // Normal Chrome with decoy title + button named "Incognito" must NOT be flagged.
        assert!(!detect_in_temp_browser(
            &mut detector,
            chrome,
            "chrome.exe",
            &["--new-window", "data:text/html,<title>Incognito</title><button>Incognito</button>"]
        ));
        // Incognito Chrome with ordinary page title MUST be flagged via UIA AvatarToolbarButton.
        assert!(detect_in_temp_browser(
            &mut detector,
            chrome,
            "chrome.exe",
            &["--incognito", "--new-window", "data:text/html,<title>TestSite</title>ok"]
        ));
        // Normal Edge vs InPrivate Edge
        assert!(!detect_in_temp_browser(
            &mut detector,
            edge,
            "msedge.exe",
            &["--new-window", "data:text/html,<title>TestSite</title>ok"]
        ));
        assert!(detect_in_temp_browser(
            &mut detector,
            edge,
            "msedge.exe",
            &["--inprivate", "--new-window", "data:text/html,<title>TestSite</title>ok"]
        ));
        // Normal Brave vs Private Brave
        assert!(!detect_in_temp_browser(
            &mut detector,
            brave,
            "brave.exe",
            &["--new-window", "data:text/html,<title>TestSite</title>ok"]
        ));
        assert!(detect_in_temp_browser(
            &mut detector,
            brave,
            "brave.exe",
            &["--incognito", "--new-window", "data:text/html,<title>TestSite</title>ok"]
        ));
    }
}
