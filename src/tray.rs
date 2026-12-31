use crate::icon::{dump_menu_png, TrayIcons};
use crate::menu::{build_menu_spec, MenuAction, MenuItemSpec, ADMIN_CONSOLE_URL};
use crate::model::{
    capture_states, compare_states, BackendKind, PeerWatchState, TailscaleSnapshot,
};
use crate::registry;
use crate::tailscale::StatusFetcher;
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
const WM_SNAPSHOT_READY: u32 = WM_APP + 2;
const TIMER_POLL: usize = 1;
const FIRST_MENU_ID: u32 = 1000;
const IDI_APP_ICON: usize = 32512;

pub struct TrayOptions {
    pub interval_ms: u32,
    pub allow_autostart: bool,
    pub menu_dump_path: Option<PathBuf>,
}

struct AppState {
    hwnd: HWND,
    fetcher: Arc<StatusFetcher>,
    interval_ms: u32,
    allow_autostart: bool,
    menu_dump_path: Option<PathBuf>,
    icons: TrayIcons,
    tooltip_hwnd: HWND,
    notify_added: BOOL,
    cleaned: bool,
    exiting: bool,
    fetching: bool,
    notifications_enabled: bool,
    snapshot: Option<TailscaleSnapshot>,
    previous_states: Option<HashMap<String, PeerWatchState>>,
    baseline_valid: bool,
    last_success_utc: Option<DateTime<Utc>>,
    current_menu: HMENU,
    actions: HashMap<u32, MenuAction>,
    item_tooltips: HashMap<u32, String>,
    item_positions: HashMap<u32, (isize, u32)>,
    tooltip_added: bool,
    last_tooltip_id: u32,
    tooltip_text_buf: Vec<u16>,
}

fn wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn fill_wide_fixed<const N: usize>(dst: &mut [u16; N], text: &str) {
    for slot in dst.iter_mut() {
        *slot = 0;
    }
    for (i, unit) in text.encode_utf16().take(N.saturating_sub(1)).enumerate() {
        dst[i] = unit;
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_TRAY_CALLBACK {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
        if !ptr.is_null() {
            let code = (lparam as u32) & 0xFFFF;
            if code == WM_LBUTTONUP || code == WM_RBUTTONUP || code == NIN_SELECT {
                (*ptr).show_menu();
            }
        }
        return 0;
    }

    if msg == WM_NCDESTROY {
        let ptr = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut AppState;
        if !ptr.is_null() {
            drop(Box::from_raw(ptr));
        }
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let app = &mut *ptr;

    match msg {
        WM_TIMER => {
            if wparam == TIMER_POLL {
                app.begin_refresh();
            }
            0
        }
        WM_SNAPSHOT_READY => {
            if lparam != 0 {
                let boxed = Box::from_raw(lparam as *mut TailscaleSnapshot);
                app.fetching = false;
                if !app.exiting {
                    app.apply_snapshot(*boxed);
                }
            }
            0
        }
        WM_MENUSELECT => {
            let id = (wparam & 0xFFFF) as u32;
            let flags = ((wparam >> 16) & 0xFFFF) as u32;
            if id == 0 || (flags & MF_POPUP) != 0 {
                app.hide_tooltip();
            } else {
                app.update_menu_tooltip(id, lparam as HMENU);
            }
            0
        }
        WM_CLOSE => {
            app.exit_app();
            0
        }
        WM_DESTROY => {
            app.cleanup();
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn run_tray_app(fetcher: Arc<StatusFetcher>, options: TrayOptions) -> Result<(), String> {
    unsafe {
        let _ = SetProcessDPIAware();
        let hinstance = GetModuleHandleW(std::ptr::null()) as HINSTANCE;
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_WIN95_CLASSES,
        };
        InitCommonControlsEx(&icc);

        let class_name = wide_nul("TailscalePeerTray.Window");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: LoadIconW(std::ptr::null_mut(), IDI_APP_ICON as *const u16),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        if RegisterClassW(&wc) == 0 {
            return Err("注册窗口类失败".into());
        }

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            wide_nul("Tailscale 托盘状态").as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return Err("创建主窗口失败".into());
        }

        let state = AppState::new(hwnd, hinstance, fetcher, options)?;
        let raw = Box::into_raw(Box::new(state));
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as isize);
        (*raw).initialize();

        let mut msg = std::mem::zeroed::<MSG>();
        loop {
            let ret = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
            if ret <= 0 {
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Ok(())
    }
}

impl AppState {
    unsafe fn new(
        hwnd: HWND,
        hinstance: HINSTANCE,
        fetcher: Arc<StatusFetcher>,
        options: TrayOptions,
    ) -> Result<Self, String> {
        let icon_size = GetSystemMetrics(SM_CXSMICON).max(16);
        let icons = TrayIcons::create(icon_size)?;
        let tt = CreateWindowExW(
            WS_EX_TOPMOST,
            TOOLTIPS_CLASSW,
            std::ptr::null(),
            WS_POPUP | TTS_NOPREFIX | TTS_ALWAYSTIP,
            0,
            0,
            0,
            0,
            hwnd,
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        );
        if !tt.is_null() {
            SendMessageW(tt, TTM_SETMAXTIPWIDTH, 0, 420);
        }
        Ok(Self {
            hwnd,
            fetcher,
            interval_ms: options.interval_ms.max(500),
            allow_autostart: options.allow_autostart,
            menu_dump_path: options.menu_dump_path,
            icons,
            tooltip_hwnd: tt,
            notify_added: 0,
            cleaned: false,
            exiting: false,
            fetching: false,
            notifications_enabled: registry::load_notifications_setting(),
            snapshot: None,
            previous_states: None,
            baseline_valid: false,
            last_success_utc: None,
            current_menu: std::ptr::null_mut(),
            actions: HashMap::new(),
            item_tooltips: HashMap::new(),
            item_positions: HashMap::new(),
            tooltip_added: false,
            last_tooltip_id: 0,
            tooltip_text_buf: Vec::new(),
        })
    }

    unsafe fn initialize(&mut self) {
        self.add_tray_icon();
        SetTimer(self.hwnd, TIMER_POLL, self.interval_ms, None);
        self.begin_refresh();
    }

    unsafe fn notify_data_base(&self) -> NOTIFYICONDATAW {
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = self.hwnd;
        data.uID = 1;
        data
    }

    unsafe fn add_tray_icon(&mut self) {
        let mut data = self.notify_data_base();
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = WM_TRAY_CALLBACK;
        data.hIcon = self
            .icons
            .state_icons
            .get(&crate::model::TrayState::NoOnlinePeers)
            .copied()
            .unwrap_or(std::ptr::null_mut());
        fill_wide_fixed(&mut data.szTip, "Tailscale: 正在读取状态…");
        if Shell_NotifyIconW(NIM_ADD, &data) != 0 {
            self.notify_added = 1;
        }
    }

    unsafe fn update_tray_visuals(&self) {
        if self.notify_added == 0 {
            return;
        }
        let Some(snap) = &self.snapshot else {
            return;
        };
        let mut data = self.notify_data_base();
        data.uFlags = NIF_ICON | NIF_TIP;
        data.hIcon = self
            .icons
            .state_icons
            .get(&snap.state)
            .copied()
            .unwrap_or(std::ptr::null_mut());
        let mut tip = snap.build_tooltip();
        if tip.is_empty() {
            tip = "Tailscale".into();
        }
        fill_wide_fixed(&mut data.szTip, &tip);
        Shell_NotifyIconW(NIM_MODIFY, &data);
    }

    unsafe fn show_balloon(&self, title: &str, text: &str, info_flags: u32) {
        if self.exiting || self.notify_added == 0 {
            return;
        }
        let mut data = self.notify_data_base();
        data.uFlags = NIF_INFO;
        fill_wide_fixed(&mut data.szInfoTitle, title);
        fill_wide_fixed(&mut data.szInfo, text);
        data.dwInfoFlags = info_flags | NIIF_NOSOUND;
        data.Anonymous.uTimeout = 4000;
        Shell_NotifyIconW(NIM_MODIFY, &data);
    }

    fn begin_refresh(&mut self) {
        if self.fetching || self.exiting || self.cleaned {
            return;
        }
        self.fetching = true;
        let fetcher = Arc::clone(&self.fetcher);
        let hwnd_val = self.hwnd as usize;
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| fetcher.fetch()))
                .unwrap_or_else(|_| TailscaleSnapshot::error("刷新失败：未知异常"));
            let hwnd = hwnd_val as HWND;
            unsafe {
                let ptr = Box::into_raw(Box::new(result)) as isize;
                if PostMessageW(hwnd, WM_SNAPSHOT_READY, 0, ptr) == 0 {
                    drop(Box::from_raw(ptr as *mut TailscaleSnapshot));
                }
            }
        });
    }

    unsafe fn apply_snapshot(&mut self, next: TailscaleSnapshot) {
        let now = Utc::now();
        let max_gap_seconds = 30.0f64.max((self.interval_ms as f64 / 1000.0) * 4.0);
        let can_compare = self.baseline_valid
            && next.backend == BackendKind::Running
            && match self.last_success_utc {
                Some(last) => (now - last).num_milliseconds() as f64 / 1000.0 <= max_gap_seconds,
                None => false,
            };

        let mut transitions = Vec::new();
        if next.backend == BackendKind::Running {
            if can_compare && self.notifications_enabled {
                transitions = compare_states(self.previous_states.as_ref(), &next.peers);
            }
            self.previous_states = Some(capture_states(&next.peers));
            self.baseline_valid = true;
            self.last_success_utc = Some(now);
        } else {
            self.baseline_valid = false;
            self.previous_states = None;
            self.last_success_utc = None;
        }

        self.snapshot = Some(next);
        self.update_tray_visuals();

        if let Some(dump_path) = self.menu_dump_path.take() {
            let items = build_menu_spec(
                self.snapshot.as_ref(),
                self.allow_autostart,
                self.notifications_enabled,
                registry::is_autostart_enabled(),
                now,
            );
            let _ = dump_menu_png(&items, &dump_path);
            self.exit_app();
            return;
        }

        if self.notifications_enabled && !transitions.is_empty() {
            if transitions.len() == 1 {
                let t = &transitions[0];
                self.show_balloon(
                    &t.title,
                    &t.message,
                    if t.warning { NIIF_WARNING } else { NIIF_INFO },
                );
            } else {
                let mut warning = false;
                let mut lines: Vec<String> = Vec::new();
                for t in &transitions {
                    if t.warning {
                        warning = true;
                    }
                    if lines.len() < 3 {
                        lines.push(t.message.clone());
                    }
                }
                if transitions.len() > lines.len() {
                    lines.push(format!("另有 {} 条变化", transitions.len() - lines.len()));
                }
                self.show_balloon(
                    &format!("{} 条连接发生变化", transitions.len()),
                    &lines.join("\n"),
                    if warning { NIIF_WARNING } else { NIIF_INFO },
                );
            }
        }
    }

    unsafe fn build_hmenu_tree(
        &mut self,
        hmenu: HMENU,
        items: &[MenuItemSpec],
        next_id: &mut u32,
    ) {
        for item in items {
            if item.separator {
                AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
                continue;
            }
            let text = wide_nul(&item.label);
            if !item.children.is_empty() {
                let sub = CreatePopupMenu();
                if sub.is_null() {
                    continue;
                }
                self.build_hmenu_tree(sub, &item.children, next_id);
                let flags = MF_POPUP | MF_STRING;
                AppendMenuW(hmenu, flags, sub as usize, text.as_ptr());
                continue;
            }

            let id = *next_id;
            *next_id += 1;
            let mut flags: MENU_ITEM_FLAGS = MF_STRING;
            if !item.enabled {
                flags |= MF_GRAYED;
            }
            if item.checked {
                flags |= MF_CHECKED;
            }
            AppendMenuW(hmenu, flags, id as usize, text.as_ptr());

            if let Some(dot_kind) = item.dot {
                if let Some(&hbm) = self.icons.dot_bitmaps.get(&dot_kind) {
                    if !hbm.is_null() {
                        let mut mii: MENUITEMINFOW = std::mem::zeroed();
                        mii.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
                        mii.fMask = MIIM_BITMAP;
                        mii.hbmpItem = hbm;
                        SetMenuItemInfoW(hmenu, id, 0, &mii);
                    }
                }
            }

            self.actions.insert(id, item.action.clone());
            if let Some(tip) = &item.tooltip {
                self.item_tooltips.insert(id, tip.clone());
            }
            let pos = GetMenuItemCount(hmenu) as u32 - 1;
            self.item_positions.insert(id, (hmenu as isize, pos));
        }
    }

    unsafe fn show_menu(&mut self) {
        if self.current_menu != std::ptr::null_mut() {
            DestroyMenu(self.current_menu);
            self.current_menu = std::ptr::null_mut();
        }
        self.actions.clear();
        self.item_tooltips.clear();
        self.item_positions.clear();

        let now = Utc::now();
        let autostart_checked = if self.allow_autostart {
            registry::is_autostart_enabled()
        } else {
            false
        };
        let spec = build_menu_spec(
            self.snapshot.as_ref(),
            self.allow_autostart,
            self.notifications_enabled,
            autostart_checked,
            now,
        );

        let hmenu = CreatePopupMenu();
        if hmenu.is_null() {
            return;
        }
        let mut next_id = FIRST_MENU_ID;
        self.build_hmenu_tree(hmenu, &spec, &mut next_id);
        self.current_menu = hmenu;

        let mut pt: POINT = std::mem::zeroed();
        GetCursorPos(&mut pt);
        SetForegroundWindow(self.hwnd);
        let cmd = TrackPopupMenu(
            hmenu,
            TPM_RETURNCMD | TPM_LEFTALIGN | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            self.hwnd,
            std::ptr::null(),
        );
        self.hide_tooltip();
        PostMessageW(self.hwnd, WM_NULL, 0, 0);

        if self.current_menu == hmenu && !self.exiting {
            DestroyMenu(hmenu);
            self.current_menu = std::ptr::null_mut();
        }

        if cmd != 0 {
            let id = cmd as u32;
            if let Some(action) = self.actions.get(&id).cloned() {
                self.handle_action(action);
            }
        }
    }

    unsafe fn update_menu_tooltip(&mut self, id: u32, _hmenu: HMENU) {
        if self.tooltip_hwnd.is_null() || id == 0 {
            self.hide_tooltip();
            return;
        }
        if self.last_tooltip_id == id && self.tooltip_added {
            return;
        }
        let (Some(text), Some(&(hmenu_raw, pos))) = (
            self.item_tooltips.get(&id),
            self.item_positions.get(&id),
        ) else {
            self.hide_tooltip();
            return;
        };
        let hmenu = hmenu_raw as HMENU;
        let mut rect: RECT = std::mem::zeroed();
        if GetMenuItemRect(self.hwnd, hmenu, pos, &mut rect) == 0 {
            self.hide_tooltip();
            return;
        }

        self.tooltip_text_buf = wide_nul(text);
        let mut ti: TTTOOLINFOW = std::mem::zeroed();
        ti.cbSize = std::mem::size_of::<TTTOOLINFOW>() as u32;
        ti.uFlags = TTF_TRACK | TTF_ABSOLUTE;
        ti.hwnd = self.hwnd;
        ti.uId = 1;
        ti.rect = rect;
        ti.lpszText = self.tooltip_text_buf.as_mut_ptr();

        let msg = if self.tooltip_added {
            TTM_SETTOOLINFOW
        } else {
            TTM_ADDTOOLW
        };
        let ok = SendMessageW(
            self.tooltip_hwnd,
            msg,
            0,
            &mut ti as *mut TTTOOLINFOW as isize,
        );
        if msg == TTM_ADDTOOLW && ok != 0 {
            self.tooltip_added = true;
        }
        self.last_tooltip_id = id;

        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let mut tx = rect.right + 8;
        let mut ty = rect.top;
        if tx > screen_w - 440 {
            tx = rect.left.max(0);
            ty = rect.bottom + 4;
        }
        let packed_pos = (((ty as u32) & 0xFFFF) << 16) | ((tx as u32) & 0xFFFF);
        SendMessageW(self.tooltip_hwnd, TTM_TRACKPOSITION, 0, packed_pos as isize);
        SendMessageW(
            self.tooltip_hwnd,
            TTM_TRACKACTIVATE,
            1,
            &mut ti as *mut TTTOOLINFOW as isize,
        );
    }

    unsafe fn hide_tooltip(&mut self) {
        if !self.tooltip_hwnd.is_null() && self.tooltip_added {
            SendMessageW(self.tooltip_hwnd, TTM_TRACKACTIVATE, 0, 0);
        }
        self.last_tooltip_id = 0;
    }

    unsafe fn handle_action(&mut self, action: MenuAction) {
        match action {
            MenuAction::None => {}
            MenuAction::Refresh => self.begin_refresh(),
            MenuAction::CopyText { text, success } => self.copy_text(&text, &success),
            MenuAction::CopyPeer { ip, name } => {
                if ip.is_empty() {
                    self.show_balloon("无法复制", "该设备没有可用的 Tailscale IP", NIIF_WARNING);
                } else {
                    self.copy_text(
                        &ip,
                        &format!("已复制 {} 的 Tailscale IP：{}", name, ip),
                    );
                }
            }
            MenuAction::OpenAdmin => {
                let url = wide_nul(ADMIN_CONSOLE_URL);
                let open = wide_nul("open");
                let r = ShellExecuteW(
                    self.hwnd,
                    open.as_ptr(),
                    url.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    SW_SHOWNORMAL,
                );
                if (r as isize) <= 32 {
                    self.show_balloon("无法打开浏览器", "ShellExecute 调用失败", NIIF_ERROR);
                }
            }
            MenuAction::ToggleAutoStart => {
                let target = !registry::is_autostart_enabled();
                match registry::set_autostart(target) {
                    Ok(()) => self.show_balloon(
                        "开机自启",
                        if target {
                            "已开启开机自动启动"
                        } else {
                            "已关闭开机自动启动"
                        },
                        NIIF_INFO,
                    ),
                    Err(e) => self.show_balloon("开机自启设置失败", &e, NIIF_ERROR),
                }
            }
            MenuAction::ToggleNotifications => {
                self.notifications_enabled = !self.notifications_enabled;
                let _ = registry::save_notifications_setting(self.notifications_enabled);
            }
            MenuAction::Exit => self.exit_app(),
        }
    }

    unsafe fn copy_text(&self, text: &str, success_message: &str) {
        let units = wide_nul(text);
        let bytes = (units.len() * 2) as usize;
        let mut ok = false;
        if OpenClipboard(self.hwnd) != 0 {
            if EmptyClipboard() != 0 {
                let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
                if !hmem.is_null() {
                    let ptr = GlobalLock(hmem) as *mut u16;
                    if !ptr.is_null() {
                        std::ptr::copy_nonoverlapping(units.as_ptr(), ptr, units.len());
                        GlobalUnlock(hmem);
                        if !SetClipboardData(13u32, hmem as _).is_null() {
                            ok = true;
                        }
                    }
                }
            }
            CloseClipboard();
        }
        if ok {
            self.show_balloon("已复制", success_message, NIIF_INFO);
        } else {
            self.show_balloon("复制失败", "无法写入 Windows 剪贴板", NIIF_ERROR);
        }
    }

    unsafe fn exit_app(&mut self) {
        if self.exiting {
            return;
        }
        self.exiting = true;
        self.cleanup();
        DestroyWindow(self.hwnd);
    }

    unsafe fn cleanup(&mut self) {
        if self.cleaned {
            return;
        }
        self.cleaned = true;
        KillTimer(self.hwnd, TIMER_POLL);
        self.hide_tooltip();
        if self.notify_added != 0 {
            let data = self.notify_data_base();
            Shell_NotifyIconW(NIM_DELETE, &data);
            self.notify_added = 0;
        }
        if !self.current_menu.is_null() {
            DestroyMenu(self.current_menu);
            self.current_menu = std::ptr::null_mut();
        }
        if !self.tooltip_hwnd.is_null() {
            DestroyWindow(self.tooltip_hwnd);
            self.tooltip_hwnd = std::ptr::null_mut();
        }
    }
}

pub fn usage_text() -> &'static str {
    "用法：TailscalePeerTray.exe [选项]\n\n\
     \x20 --interval <毫秒>      状态刷新间隔（默认 2000，最小 500）\n\
     \x20 --tailscale <路径>     指定 tailscale.exe（默认自动查找）\n\
     \x20 --status-file <路径>   读取指定的状态 JSON 文件（预览/测试用，不启用开机自启）\n\
     \x20 --dump-menu <PNG路径>  把菜单离屏渲染为 PNG 后退出（测试用；可配合 --status-file）\n\
     \x20 --help                 显示此帮助\n\n\
     运行后左键或右键点击托盘图标查看各设备的直连/中转状态。"
}
