use std::env;
use winreg::enums::*;
use winreg::RegKey;

const APP_NAME: &str = "ScreenTimeTracker";
const REG_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

pub fn is_startup_enabled() -> bool {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey(REG_PATH) {
        key.get_value::<String, _>(APP_NAME).is_ok()
    } else {
        false
    }
}

pub fn enable_startup() -> bool {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok((key, _)) = hkcu.create_subkey(REG_PATH) {
        if let Ok(exe_path) = env::current_exe() {
            let cmd = format!("\"{}\" --minimized", exe_path.to_string_lossy());
            return key.set_value(APP_NAME, &cmd).is_ok();
        }
    }
    false
}

pub fn disable_startup() -> bool {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey_with_flags(REG_PATH, KEY_WRITE) {
        let _ = key.delete_value(APP_NAME);
        return true;
    }
    false
}

pub fn toggle_startup() -> (bool, bool) {
    if is_startup_enabled() {
        let ok = disable_startup();
        (ok, false)
    } else {
        let ok = enable_startup();
        (ok, true)
    }
}
