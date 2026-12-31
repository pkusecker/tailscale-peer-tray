use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::Foundation::ERROR_SUCCESS;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "TailscalePeerTray";
const SETTINGS_KEY: &str = r"Software\TailscalePeerTray";
const NOTIFICATIONS_VALUE: &str = "Notifications";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn current_exe_command() -> String {
    match std::env::current_exe() {
        Ok(p) => format!("\"{}\"", p.display()),
        Err(_) => String::new(),
    }
}

pub fn load_notifications_setting() -> bool {
    unsafe {
        let mut hkey = std::ptr::null_mut();
        let sub = wide(SETTINGS_KEY);
        let val = wide(NOTIFICATIONS_VALUE);
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_QUERY_VALUE, &mut hkey) != ERROR_SUCCESS {
            return true;
        }
        let mut kind = 0u32;
        let mut data = [0u8; 16];
        let mut len = data.len() as u32;
        let rc = RegQueryValueExW(
            hkey,
            val.as_ptr(),
            std::ptr::null(),
            &mut kind,
            data.as_mut_ptr(),
            &mut len,
        );
        RegCloseKey(hkey);
        if rc == ERROR_SUCCESS && kind == REG_DWORD && len >= 4 {
            let v = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
            return v != 0;
        }
        true
    }
}

pub fn save_notifications_setting(enabled: bool) -> Result<(), String> {
    unsafe {
        let mut hkey = std::ptr::null_mut();
        let sub = wide(SETTINGS_KEY);
        let val = wide(NOTIFICATIONS_VALUE);
        let rc = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            0,
            std::ptr::null(),
            0,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        );
        if rc != ERROR_SUCCESS {
            return Err(format!("无法打开注册表设置项（错误码 {}）", rc));
        }
        let data = (if enabled { 1u32 } else { 0u32 }).to_le_bytes();
        let rc2 = RegSetValueExW(hkey, val.as_ptr(), 0, REG_DWORD, data.as_ptr(), 4);
        RegCloseKey(hkey);
        if rc2 != ERROR_SUCCESS {
            return Err(format!("写入注册表失败（错误码 {}）", rc2));
        }
        Ok(())
    }
}

pub fn is_autostart_enabled() -> bool {
    unsafe {
        let mut hkey = std::ptr::null_mut();
        let sub = wide(RUN_KEY);
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_QUERY_VALUE, &mut hkey) != ERROR_SUCCESS {
            return false;
        }
        let val_name = wide(RUN_VALUE);
        let mut kind = 0u32;
        let mut buf = [0u8; 1024];
        let mut len = buf.len() as u32;
        let rc = RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            std::ptr::null(),
            &mut kind,
            buf.as_mut_ptr(),
            &mut len,
        );
        RegCloseKey(hkey);
        if rc != ERROR_SUCCESS || kind != REG_SZ || len < 2 {
            return false;
        }
        let u16_len = (len as usize) / 2;
        let units: Vec<u16> = buf[..u16_len * 2]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let text = String::from_utf16_lossy(&units);
        let trimmed = text.trim_end_matches('\0').trim();
        trimmed.eq_ignore_ascii_case(&current_exe_command())
    }
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    unsafe {
        let mut hkey = std::ptr::null_mut();
        let sub = wide(RUN_KEY);
        let rc = RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_SET_VALUE | KEY_QUERY_VALUE, &mut hkey);
        if rc != ERROR_SUCCESS {
            return Err("无法打开当前用户的开机启动注册表项".into());
        }
        let val_name = wide(RUN_VALUE);
        let result = if enabled {
            let cmd = wide(&current_exe_command());
            let rc2 = RegSetValueExW(
                hkey,
                val_name.as_ptr(),
                0,
                REG_SZ,
                cmd.as_ptr() as *const u8,
                (cmd.len() * 2) as u32,
            );
            if rc2 == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(format!("写入开机启动项失败（错误码 {}）", rc2))
            }
        } else {
            let rc2 = RegDeleteValueW(hkey, val_name.as_ptr());
            if rc2 == ERROR_SUCCESS || rc2 == 2 {
                Ok(())
            } else {
                Err(format!("删除开机启动项失败（错误码 {}）", rc2))
            }
        };
        RegCloseKey(hkey);
        result
    }
}
