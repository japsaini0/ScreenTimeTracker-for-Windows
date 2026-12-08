use std::process::Command;
use std::ptr::null_mut;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{GetLastError, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW, GetCursorPos,
    FindWindowW, GetMessageW, InsertMenuW, LoadIconW, MessageBoxW, PostMessageW, PostQuitMessage,
    RegisterClassW, RegisterWindowMessageW, MB_ICONWARNING, MB_OK,
    SetForegroundWindow, TrackPopupMenu, TranslateMessage, HICON, HMENU, IDI_APPLICATION,
    MF_BYPOSITION, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, WINDOW_EX_STYLE, WM_COMMAND, WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP,
    WM_RBUTTONUP, WM_USER, WNDCLASSW, WS_OVERLAPPED,
};

use crate::log_debug;
use crate::startup::{is_startup_enabled, toggle_startup};
use crate::tracker::TrackerState;

const WM_TRAYICON: u32 = WM_USER + 100;
const ID_OPEN: usize = 1001;
const ID_STARTUP: usize = 1002;
const ID_QUIT: usize = 1003;

pub fn quit_previous_tracker() -> bool {
    unsafe {
        FindWindowW(w!("ScreenTimeTrackerTrayClass"), w!("ScreenTimeTrackerHidden"))
            .and_then(|hwnd| PostMessageW(hwnd, WM_COMMAND, WPARAM(ID_QUIT), LPARAM(0)))
            .is_ok()
    }
}

pub fn show_launch_error(message: &str) {
    log_debug(message);
    let wide: Vec<u16> = message.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let _ = MessageBoxW(None, PCWSTR(wide.as_ptr()), w!("Screen Time Tracker"), MB_OK | MB_ICONWARNING);
    }
}

pub fn open_dashboard(port: u16) {
    let url = format!("http://127.0.0.1:{}", port);
    let edge_paths = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ];

    let mut launched = false;
    for path in edge_paths {
        if std::path::Path::new(path).exists() {
            if Command::new(path)
                .arg(format!("--app={}", url))
                .arg("--window-size=1180,860")
                .spawn()
                .is_ok()
            {
                launched = true;
                break;
            }
        }
    }

    if !launched {
        let _ = Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", &url])
            .spawn();
    }
}

static mut GLOBAL_PORT: u16 = 49222;
static mut GLOBAL_WM_TASKBAR_CREATED: u32 = 0;
static mut GLOBAL_HWND: usize = 0;
static mut GLOBAL_ICON: usize = 0;

pub fn run_tray(port: u16, state: Arc<Mutex<TrackerState>>) {
    unsafe {
        GLOBAL_PORT = port;
        GLOBAL_WM_TASKBAR_CREATED = RegisterWindowMessageW(w!("TaskbarCreated"));

        let hinstance = GetModuleHandleW(None).unwrap_or_default();
        let class_name = w!("ScreenTimeTrackerTrayClass");

        let wc = WNDCLASSW {
            hInstance: hinstance.into(),
            lpfnWndProc: Some(wnd_proc),
            lpszClassName: class_name,
            ..Default::default()
        };

        let atom = RegisterClassW(&wc);
        log_debug(&format!("RegisterClassW atom: {}", atom));

        let hwnd_res = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            w!("ScreenTimeTrackerHidden"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            HWND(null_mut()),
            HMENU(null_mut()),
            hinstance,
            None,
        );

        let hwnd = match hwnd_res {
            Ok(h) if !h.0.is_null() => {
                log_debug(&format!("CreateWindowExW success: {:?}", h.0));
                h
            }
            res => {
                log_debug(&format!("CreateWindowExW failed: {:?}", res));
                loop {
                    thread::sleep(Duration::from_secs(3600));
                }
            }
        };

        let icon = match LoadIconW(hinstance, PCWSTR(1 as *const u16)) {
            Ok(i) if !i.0.is_null() => {
                log_debug(&format!("Loaded embedded app icon handle: {:?}", i.0));
                i
            }
            err => {
                log_debug(&format!("Embedded icon load fallback ({:?}), using IDI_APPLICATION", err));
                LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
            }
        };

        GLOBAL_HWND = hwnd.0 as usize;
        GLOBAL_ICON = icon.0 as usize;

        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 100,
            uFlags: NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAYICON,
            szTip: [0u16; 128],
            ..Default::default()
        };

        if !icon.0.is_null() {
            nid.uFlags |= NIF_ICON;
            nid.hIcon = icon;
        }

        let tip = "Screen Time Tracker";
        for (i, c) in tip.encode_utf16().enumerate().take(127) {
            nid.szTip[i] = c;
        }

        let added = Shell_NotifyIconW(NIM_ADD, &nid);
        let err = GetLastError();
        log_debug(&format!(
            "Shell_NotifyIconW NIM_ADD result: {:?}, last_error: {:?}",
            added.as_bool(),
            err
        ));

        // Background thread to maintain tray icon and update tooltip
        let state_clone = state.clone();
        let hwnd_raw = hwnd.0 as usize;
        let icon_raw = icon.0 as usize;

        thread::spawn(move || {
            let h = HWND(hwnd_raw as *mut core::ffi::c_void);
            let mut icon_added = added.as_bool();
            loop {
                thread::sleep(Duration::from_secs(if icon_added { 10 } else { 2 }));
                let (total, app) = {
                    let s = state_clone.lock().unwrap();
                    (s.live_today_total(), s.current_app.clone())
                };

                let hours = (total / 3600.0) as u32;
                let mins = ((total % 3600.0) / 60.0) as u32;
                let tip_text = format!("Screen Time: {}h {}m\nCurrently: {}", hours, mins, app);

                let mut update_nid = NOTIFYICONDATAW {
                    cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: h,
                    uID: 100,
                    uFlags: NIF_TIP | NIF_MESSAGE,
                    uCallbackMessage: WM_TRAYICON,
                    szTip: [0u16; 128],
                    ..Default::default()
                };

                if icon_raw != 0 {
                    update_nid.uFlags |= NIF_ICON;
                    update_nid.hIcon = HICON(icon_raw as *mut core::ffi::c_void);
                }

                for (i, c) in tip_text.encode_utf16().enumerate().take(127) {
                    update_nid.szTip[i] = c;
                }

                if !icon_added {
                    let res = Shell_NotifyIconW(NIM_ADD, &update_nid);
                    if res.as_bool() {
                        icon_added = true;
                        log_debug("Tray icon registered successfully on retry!");
                    }
                } else {
                    let _ = Shell_NotifyIconW(NIM_MODIFY, &update_nid);
                }
            }
        });

        log_debug("Starting GetMessageW loop...");
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND(null_mut()), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        log_debug("GetMessageW loop ended! Deleting tray icon...");
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAYICON => {
            let event = lparam.0 as u32;
            if event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK {
                log_debug("Tray clicked: Open dashboard");
                open_dashboard(GLOBAL_PORT);
            } else if event == WM_RBUTTONUP {
                log_debug("Tray clicked: Right click menu");
                show_tray_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wparam.0 as usize;
            log_debug(&format!("WM_COMMAND id: {}", id));
            match id {
                ID_OPEN => {
                    open_dashboard(GLOBAL_PORT);
                }
                ID_STARTUP => {
                    toggle_startup();
                }
                ID_QUIT => {
                    log_debug("Quit selected from tray menu");
                    PostQuitMessage(0);
                    std::process::exit(0);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            log_debug("WM_DESTROY received in wnd_proc!");
            PostQuitMessage(0);
            LRESULT(0)
        }
        m if m != 0 && m == GLOBAL_WM_TASKBAR_CREATED => {
            log_debug("TaskbarCreated received! Re-adding tray icon...");
            if GLOBAL_HWND != 0 {
                let h = HWND(GLOBAL_HWND as *mut core::ffi::c_void);
                let mut nid = NOTIFYICONDATAW {
                    cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: h,
                    uID: 100,
                    uFlags: NIF_MESSAGE | NIF_TIP,
                    uCallbackMessage: WM_TRAYICON,
                    szTip: [0u16; 128],
                    ..Default::default()
                };
                if GLOBAL_ICON != 0 {
                    nid.uFlags |= NIF_ICON;
                    nid.hIcon = HICON(GLOBAL_ICON as *mut core::ffi::c_void);
                }
                let tip = "Screen Time Tracker";
                for (i, c) in tip.encode_utf16().enumerate().take(127) {
                    nid.szTip[i] = c;
                }
                let _ = Shell_NotifyIconW(NIM_ADD, &nid);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn show_tray_menu(hwnd: HWND) {
    let menu = match CreatePopupMenu() {
        Ok(m) => m,
        Err(_) => return,
    };

    let mut cursor = POINT::default();
    let _ = GetCursorPos(&mut cursor);

    let _ = InsertMenuW(
        menu,
        0,
        MF_BYPOSITION | MF_STRING,
        ID_OPEN,
        w!("Open Screen Time"),
    );

    let is_on = is_startup_enabled();
    let startup_flags = if is_on {
        MF_BYPOSITION | MF_STRING | MF_CHECKED
    } else {
        MF_BYPOSITION | MF_STRING | MF_UNCHECKED
    };
    let startup_text = if is_on {
        w!("Start with Windows (ON)")
    } else {
        w!("Start with Windows (OFF)")
    };

    let _ = InsertMenuW(menu, 1, startup_flags, ID_STARTUP, startup_text);
    let _ = InsertMenuW(menu, 2, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR(null_mut()));
    let _ = InsertMenuW(menu, 3, MF_BYPOSITION | MF_STRING, ID_QUIT, w!("Quit"));

    let _ = SetForegroundWindow(hwnd);
    let _ = TrackPopupMenu(
        menu,
        TPM_BOTTOMALIGN | TPM_LEFTALIGN,
        cursor.x,
        cursor.y,
        0,
        hwnd,
        None,
    );
    let _ = DestroyMenu(menu);
}
