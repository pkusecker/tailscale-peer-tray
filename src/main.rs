#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Arc;

use tailscale_peer_tray::icon::GdiPlusSession;
use tailscale_peer_tray::tailscale::StatusFetcher;
use tailscale_peer_tray::tray::{run_tray_app, TrayOptions};
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS};
use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex};
use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, SetProcessDPIAware, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK};

struct LaunchOptions {
    status_file: Option<String>,
    tailscale_exe: Option<String>,
    interval_ms: u32,
    show_help: bool,
    menu_dump_path: Option<String>,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn show_message(title: &str, body: &str, icon: u32) {
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide(body).as_ptr(),
            wide(title).as_ptr(),
            MB_OK | icon,
        );
    }
}

fn parse_args(args: Vec<String>) -> Result<LaunchOptions, String> {
    let mut opts = LaunchOptions {
        status_file: None,
        tailscale_exe: None,
        interval_ms: 2000,
        show_help: false,
        menu_dump_path: None,
    };
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--help" | "-h" | "/?" => opts.show_help = true,
            "--status-file" => {
                i += 1;
                if i >= args.len() {
                    return Err("--status-file 需要一个 JSON 文件路径".into());
                }
                opts.status_file = Some(args[i].clone());
            }
            "--tailscale" => {
                i += 1;
                if i >= args.len() {
                    return Err("--tailscale 需要一个 tailscale.exe 路径".into());
                }
                opts.tailscale_exe = Some(args[i].clone());
            }
            "--dump-menu" => {
                i += 1;
                if i >= args.len() {
                    return Err("--dump-menu 需要一个 PNG 输出路径".into());
                }
                opts.menu_dump_path = Some(args[i].clone());
            }
            "--interval" => {
                i += 1;
                if i >= args.len() {
                    return Err("--interval 需要毫秒数".into());
                }
                let parsed: i64 = args[i]
                    .parse::<i64>()
                    .map_err(|_| "--interval 必须是整数（毫秒）".to_string())?;
                opts.interval_ms = parsed.clamp(500, 60000) as u32;
            }
            other => return Err(format!("未知参数：{}", other)),
        }
        i += 1;
    }
    Ok(opts)
}

fn absolute_path(s: &str) -> PathBuf {
    let p = PathBuf::from(s);
    if p.is_absolute() {
        p
    } else {
        match std::env::current_dir() {
            Ok(cwd) => cwd.join(p),
            Err(_) => p,
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts = match parse_args(args) {
        Ok(o) => o,
        Err(e) => {
            show_message(
                "Tailscale 托盘状态",
                &format!("{}\n\n{}", e, tailscale_peer_tray::tray::usage_text()),
                MB_ICONWARNING,
            );
            std::process::exit(2);
        }
    };

    if opts.show_help {
        show_message(
            "Tailscale 托盘状态",
            tailscale_peer_tray::tray::usage_text(),
            MB_ICONINFORMATION,
        );
        return;
    }

    unsafe {
        SetProcessDPIAware();
    }

    let _gdiplus = match GdiPlusSession::start() {
        Ok(s) => s,
        Err(e) => {
            show_message("Tailscale 托盘状态", &e, MB_ICONWARNING);
            std::process::exit(1);
        }
    };

    let resolved_status = opts.status_file.as_ref().map(|s| absolute_path(s));
    let is_test_mode = resolved_status.is_some();
    let dump_only = opts.menu_dump_path.is_some();
    let allow_autostart = dump_only || !is_test_mode;
    let menu_dump_path = opts.menu_dump_path.as_ref().map(|s| absolute_path(s));

    let fetcher = Arc::new(StatusFetcher::new(opts.tailscale_exe, resolved_status));

    let mutex_name = wide("Local\\TailscalePeerTray.SingleInstance");
    let mut mutex_handle = std::ptr::null_mut();
    if !is_test_mode && !dump_only {
        unsafe {
            mutex_handle = CreateMutexW(std::ptr::null(), 1, mutex_name.as_ptr());
            if get_last_error_safe() == ERROR_ALREADY_EXISTS {
                show_message(
                    "Tailscale 托盘状态",
                    "Tailscale 托盘状态已经在运行。\n\n请查看任务栏右下角的通知区域（图标可能在 ^ 折叠区里）。",
                    MB_ICONINFORMATION,
                );
                if !mutex_handle.is_null() {
                    CloseHandle(mutex_handle);
                }
                return;
            }
        }
    }

    let result = run_tray_app(
        fetcher,
        TrayOptions {
            interval_ms: opts.interval_ms,
            allow_autostart,
            menu_dump_path,
        },
    );

    unsafe {
        if !mutex_handle.is_null() {
            ReleaseMutex(mutex_handle);
            CloseHandle(mutex_handle);
        }
    }

    if let Err(e) = result {
        show_message("Tailscale 托盘状态", &format!("启动失败：{}", e), MB_ICONWARNING);
        std::process::exit(1);
    }
}

#[cfg(windows)]
unsafe fn get_last_error_safe() -> u32 {
    windows_sys::Win32::Foundation::GetLastError()
}
