use crate::model::{format_relative_time, BackendKind, PeerKind, TailscaleSnapshot};
use chrono::{DateTime, Utc};

pub const ADMIN_CONSOLE_URL: &str = "https://login.tailscale.com/admin/machines";

#[derive(Debug, Clone)]
pub enum MenuAction {
    None,
    Refresh,
    CopyText { text: String, success: String },
    CopyPeer { ip: String, name: String },
    OpenAdmin,
    ToggleAutoStart,
    ToggleNotifications,
    Exit,
}

#[derive(Debug, Clone)]
pub struct MenuItemSpec {
    pub label: String,
    pub enabled: bool,
    pub checked: bool,
    pub dot: Option<PeerKind>,
    pub separator: bool,
    pub bold: bool,
    pub tooltip: Option<String>,
    pub action: MenuAction,
    pub children: Vec<MenuItemSpec>,
}

impl MenuItemSpec {
    fn label(text: impl Into<String>) -> Self {
        Self {
            label: text.into(),
            enabled: false,
            checked: false,
            dot: None,
            separator: false,
            bold: false,
            tooltip: None,
            action: MenuAction::None,
            children: Vec::new(),
        }
    }

    fn action(label: impl Into<String>, action: MenuAction) -> Self {
        Self {
            enabled: true,
            label: label.into(),
            action,
            ..Self::label("")
        }
    }

    fn sep() -> Self {
        Self {
            separator: true,
            ..Self::label("")
        }
    }
}

pub fn build_menu_spec(
    snapshot: Option<&TailscaleSnapshot>,
    allow_autostart: bool,
    notifications_enabled: bool,
    autostart_checked: bool,
    now: DateTime<Utc>,
) -> Vec<MenuItemSpec> {
    let mut items = Vec::new();

    let header_text = match snapshot {
        None => "Tailscale · 正在读取状态…".to_string(),
        Some(s) if s.backend == BackendKind::Error => "Tailscale · 状态不可用".to_string(),
        Some(s) if s.backend == BackendKind::Inactive => {
            format!("Tailscale · {}", s.backend_label())
        }
        Some(_) => "Tailscale · 已连接".to_string(),
    };
    let mut header = MenuItemSpec::label(header_text);
    header.bold = true;
    items.push(header);

    match snapshot {
        None => items.push(MenuItemSpec::label("正在读取…")),
        Some(snap) if snap.backend == BackendKind::Error => {
            let mut err = MenuItemSpec::label(trim_for_menu(&snap.error_message, 50));
            err.tooltip = Some(snap.error_message.clone());
            items.push(err);
        }
        Some(snap) => {
            items.push(MenuItemSpec::label(snap.menu_summary()));
            if !snap.self_ip.is_empty() {
                let self_name = if snap.self_name.is_empty() {
                    "本机"
                } else {
                    &snap.self_name
                };
                let mut self_item =
                    MenuItemSpec::label(format!("本机：{} · {}", self_name, snap.self_ip));
                let mut tip = format!("本机 Tailscale 名称：{}\n本机 Tailscale IP：{}", self_name, snap.self_ip);
                if !snap.tailnet_name.is_empty() {
                    tip += &format!("\nTailnet：{}", snap.tailnet_name);
                }
                self_item.tooltip = Some(tip);
                items.push(self_item);
            }
        }
    }

    items.push(MenuItemSpec::sep());

    if let Some(snap) = snapshot {
        if snap.backend == BackendKind::Running {
            let online = snap.get_ordered_peers(false);
            if online.is_empty() {
                items.push(MenuItemSpec::label("没有在线设备"));
            } else {
                for peer in online {
                    let mut item = MenuItemSpec::action(
                        format!("{}  ·  {}", peer.display_name(), peer.kind_label()),
                        MenuAction::CopyPeer {
                            ip: peer.ip.clone(),
                            name: peer.display_name(),
                        },
                    );
                    item.dot = Some(peer.kind);
                    item.tooltip = Some(peer.build_menu_tooltip(now));
                    items.push(item);
                }
            }

            let mut offline: Vec<_> = snap.peers.iter().filter(|p| !p.online).collect();
            if !offline.is_empty() {
                offline.sort_by_key(|p| p.display_name().to_lowercase());
                let mut root = MenuItemSpec {
                    label: format!("离线设备 ({})", offline.len()),
                    enabled: true,
                    dot: Some(PeerKind::Offline),
                    tooltip: Some("展开查看离线设备；点击设备可复制其 Tailscale IP".into()),
                    ..MenuItemSpec::label("")
                };
                for p in offline {
                    let relative = format_relative_time(p.last_seen_utc, now);
                    let label = if relative.is_empty() {
                        format!("{}  ·  离线", p.display_name())
                    } else {
                        format!("{}  ·  离线（{}）", p.display_name(), relative)
                    };
                    let mut sub = MenuItemSpec::action(
                        label,
                        MenuAction::CopyPeer {
                            ip: p.ip.clone(),
                            name: p.display_name(),
                        },
                    );
                    sub.dot = Some(PeerKind::Offline);
                    sub.tooltip = Some(p.build_menu_tooltip(now));
                    root.children.push(sub);
                }
                items.push(root);
            }
            items.push(MenuItemSpec::sep());
        } else if snap.backend == BackendKind::Error {
            items.push(MenuItemSpec::label("请确认 Tailscale 已安装并正在运行"));
            items.push(MenuItemSpec::sep());
        }
    }

    items.push(MenuItemSpec::action("立即刷新", MenuAction::Refresh));

    if let Some(snap) = snapshot {
        if !snap.self_ip.is_empty() {
            let ip = snap.self_ip.clone();
            items.push(MenuItemSpec::action(
                format!("复制本机 IP（{}）", ip),
                MenuAction::CopyText {
                    text: ip.clone(),
                    success: format!("已复制本机 Tailscale IP：{}", ip),
                },
            ));
        }
    }

    items.push(MenuItemSpec::action(
        "打开 Tailscale 管理台",
        MenuAction::OpenAdmin,
    ));
    items.push(MenuItemSpec::sep());

    if allow_autostart {
        let mut startup = MenuItemSpec::action("开机自动启动", MenuAction::ToggleAutoStart);
        startup.checked = autostart_checked;
        startup.tooltip = Some("登录 Windows 后自动启动此托盘程序".into());
        items.push(startup);
    }

    let mut notify = MenuItemSpec::action("连接变化通知", MenuAction::ToggleNotifications);
    notify.checked = notifications_enabled;
    notify.tooltip = Some("在线设备在直连与中转之间切换时弹出气泡提醒".into());
    items.push(notify);

    items.push(MenuItemSpec::sep());
    items.push(MenuItemSpec::action("退出", MenuAction::Exit));
    items
}

pub fn trim_for_menu(text: &str, max_len: usize) -> String {
    let one_line: String = text
        .replace(['\r', '\n'], " ")
        .trim()
        .to_string();
    if one_line.chars().count() <= max_len {
        one_line
    } else {
        format!("{}…", one_line.chars().take(max_len - 1).collect::<String>())
    }
}
