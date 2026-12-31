use chrono::{DateTime, Datelike, Utc};
use serde_json::{Map, Value};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendKind {
    Running,
    Inactive,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PeerKind {
    Direct,
    RelayDerp,
    RelayPeer,
    Pending,
    Offline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrayState {
    Direct,
    Relay,
    Mixed,
    NoOnlinePeers,
    Pending,
    Inactive,
    Error,
}

#[derive(Debug, Clone)]
pub struct PeerInfo {
    pub key: String,
    pub host_name: String,
    pub dns_name: String,
    pub os: String,
    pub ip: String,
    pub kind: PeerKind,
    pub relay_region: String,
    pub relay_address: String,
    pub endpoint: String,
    pub tx_bytes: i64,
    pub rx_bytes: i64,
    pub online: bool,
    pub active: bool,
    pub last_seen_utc: Option<DateTime<Utc>>,
    pub last_handshake_utc: Option<DateTime<Utc>>,
}

impl Default for PeerInfo {
    fn default() -> Self {
        Self {
            key: String::new(),
            host_name: String::new(),
            dns_name: String::new(),
            os: String::new(),
            ip: String::new(),
            kind: PeerKind::Offline,
            relay_region: String::new(),
            relay_address: String::new(),
            endpoint: String::new(),
            tx_bytes: 0,
            rx_bytes: 0,
            online: false,
            active: false,
            last_seen_utc: None,
            last_handshake_utc: None,
        }
    }
}

impl PeerInfo {
    pub fn display_name(&self) -> String {
        if !self.host_name.trim().is_empty() {
            return self.host_name.trim().to_string();
        }
        if !self.dns_name.is_empty() {
            let dns = self.dns_name.trim_end_matches('.');
            if let Some(dot) = dns.find('.') {
                if dot > 0 {
                    return dns[..dot].to_string();
                }
            }
            if !dns.is_empty() {
                return dns.to_string();
            }
        }
        if !self.ip.is_empty() {
            return self.ip.clone();
        }
        "(未知设备)".to_string()
    }

    pub fn is_relay(&self) -> bool {
        matches!(self.kind, PeerKind::RelayDerp | PeerKind::RelayPeer)
    }

    pub fn peer_relay_host(&self) -> String {
        extract_peer_relay_host(&self.relay_address)
    }

    pub fn kind_label(&self) -> String {
        format_kind_label(self.kind, &self.relay_region, &self.relay_address)
    }

    pub fn compact_kind_label(&self) -> String {
        match self.kind {
            PeerKind::Direct => "P2P".into(),
            PeerKind::RelayDerp => {
                if self.relay_region.is_empty() {
                    "DERP".into()
                } else {
                    format!("DERP {}", self.relay_region)
                }
            }
            PeerKind::RelayPeer => "对等中继".into(),
            PeerKind::Pending => "待连接".into(),
            PeerKind::Offline => "离线".into(),
        }
    }

    pub fn build_menu_tooltip(&self, now: DateTime<Utc>) -> String {
        let mut lines = Vec::new();
        let title = if self.ip.is_empty() {
            self.display_name()
        } else {
            self.ip.clone()
        };
        lines.push(if self.os.is_empty() {
            title
        } else {
            format!("{} · {}", title, self.os)
        });
        if !self.online {
            let last_seen = format_relative_time(self.last_seen_utc, now);
            lines.push(if last_seen.is_empty() {
                "离线".into()
            } else {
                format!("离线 · 最后在线 {}", last_seen)
            });
        } else {
            match self.kind {
                PeerKind::Direct => {
                    lines.push("当前路径：直连 (P2P)".into());
                    if !self.endpoint.is_empty() {
                        lines.push(format!("对端地址：{}", self.endpoint));
                    }
                }
                PeerKind::RelayDerp => {
                    let region = if self.relay_region.is_empty() {
                        String::new()
                    } else {
                        format!("，区域 {}", self.relay_region)
                    };
                    lines.push(format!("当前路径：中转（DERP 中继{}）", region));
                }
                PeerKind::RelayPeer => {
                    let addr = if self.relay_address.is_empty() {
                        String::new()
                    } else {
                        format!(" {}", self.relay_address)
                    };
                    lines.push(format!("当前路径：中转（对等中继{}）", addr));
                }
                _ => lines.push("当前路径：尚未建立连接（在线但暂无流量）".into()),
            }
            if self.tx_bytes > 0 || self.rx_bytes > 0 {
                lines.push(format!(
                    "流量：发送 {} / 接收 {}",
                    format_bytes(self.tx_bytes),
                    format_bytes(self.rx_bytes)
                ));
            }
        }
        lines.push("点击复制 Tailscale IP".into());
        lines.join("\r\n")
    }
}

pub fn format_kind_label(kind: PeerKind, relay_region: &str, relay_address: &str) -> String {
    match kind {
        PeerKind::Direct => "直连 (P2P)".into(),
        PeerKind::RelayDerp => {
            if relay_region.is_empty() {
                "中转 (DERP 中继)".into()
            } else {
                format!("中转 (DERP {})", relay_region)
            }
        }
        PeerKind::RelayPeer => {
            let host = extract_peer_relay_host(relay_address);
            if host.is_empty() {
                "中转 (对等中继)".into()
            } else {
                format!("中转 (对等中继 {})", host)
            }
        }
        PeerKind::Pending => "等待连接".into(),
        PeerKind::Offline => "离线".into(),
    }
}

pub fn extract_peer_relay_host(relay_address: &str) -> String {
    if relay_address.is_empty() {
        return String::new();
    }
    let value = relay_address.trim();
    let lower = value.to_lowercase();
    let host_port = match lower.find(":vni:") {
        Some(idx) if idx > 0 => &value[..idx],
        _ => value,
    };

    if host_port.starts_with('[') {
        if let Some(close) = host_port.find(']') {
            if close > 0 {
                return host_port[1..close].to_string();
            }
        }
    }

    let first_colon = host_port.find(':');
    let last_colon = host_port.rfind(':');
    if let (Some(fc), Some(lc)) = (first_colon, last_colon) {
        if fc > 0 && fc == lc {
            return host_port[..fc].to_string();
        }
        if fc > 0 {
            let first = &host_port[..fc];
            let rest = &host_port[fc + 1..];
            if let Some(second_rel) = rest.find(':') {
                if second_rel > 0 && first.contains('.') {
                    return first.to_string();
                }
            }
        }
    }
    host_port.to_string()
}

pub fn format_bytes(bytes: i64) -> String {
    let bytes = bytes.max(0);
    let mut value = bytes as f64;
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut unit = 0usize;
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        return format!("{} B", bytes);
    }
    let mut s = format!("{:.2}", value);
    while s.contains('.') && s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    format!("{} {}", s, units[unit])
}

pub fn format_relative_time(utc: Option<DateTime<Utc>>, now: DateTime<Utc>) -> String {
    let Some(t) = utc else {
        return String::new();
    };
    if t.year() <= 1 {
        return String::new();
    }
    let secs = (now - t).num_seconds();
    if secs < 60 {
        return "刚刚".into();
    }
    let mins = secs / 60;
    if mins < 60 {
        return format!("{} 分钟前", mins);
    }
    let hours = mins / 60;
    if hours < 24 {
        return format!("{} 小时前", hours);
    }
    format!("{} 天前", hours / 24)
}

#[derive(Debug, Clone)]
pub struct TailscaleSnapshot {
    pub backend: BackendKind,
    pub backend_state: String,
    pub error_message: String,
    pub self_name: String,
    pub self_ip: String,
    pub tailnet_name: String,
    pub peers: Vec<PeerInfo>,
    pub online_count: i32,
    pub direct_count: i32,
    pub relay_derp_count: i32,
    pub relay_peer_count: i32,
    pub pending_count: i32,
    pub offline_count: i32,
    pub state: TrayState,
}

impl Default for TailscaleSnapshot {
    fn default() -> Self {
        Self {
            backend: BackendKind::Running,
            backend_state: String::new(),
            error_message: String::new(),
            self_name: String::new(),
            self_ip: String::new(),
            tailnet_name: String::new(),
            peers: Vec::new(),
            online_count: 0,
            direct_count: 0,
            relay_derp_count: 0,
            relay_peer_count: 0,
            pending_count: 0,
            offline_count: 0,
            state: TrayState::NoOnlinePeers,
        }
    }
}

impl TailscaleSnapshot {
    pub fn error(message: &str) -> Self {
        Self {
            backend: BackendKind::Error,
            backend_state: "Error".into(),
            error_message: if message.is_empty() {
                "未知错误".into()
            } else {
                message.into()
            },
            state: TrayState::Error,
            ..Default::default()
        }
    }

    pub fn relay_count(&self) -> i32 {
        self.relay_derp_count + self.relay_peer_count
    }

    pub fn backend_label(&self) -> String {
        match self.backend_state.as_str() {
            "Running" => "已连接".into(),
            "Stopped" => "已断开".into(),
            "NeedsLogin" => "需要登录".into(),
            "Starting" => "正在启动".into(),
            "NoState" => "未初始化".into(),
            other => {
                if other.is_empty() {
                    "状态未知".into()
                } else {
                    other.into()
                }
            }
        }
    }

    pub fn menu_summary(&self) -> String {
        if self.backend == BackendKind::Error {
            return "无法读取 Tailscale 状态".into();
        }
        if self.backend == BackendKind::Inactive {
            let backend_text = if self.backend_state.is_empty() {
                "未知"
            } else {
                &self.backend_state
            };
            let label = self.backend_label();
            if !self.backend_state.is_empty() && self.backend_state != label {
                return format!("后端状态：{}（{}）", backend_text, label);
            }
            return format!("后端状态：{}", label);
        }
        if self.online_count == 0 {
            let mut s = "当前没有在线设备".to_string();
            if self.offline_count > 0 {
                s += &format!(" · 离线 {} 台", self.offline_count);
            }
            return s;
        }
        let mut summary = format!(
            "在线 {} · 直连 {} · 中转 {}",
            self.online_count,
            self.direct_count,
            self.relay_count()
        );
        if self.pending_count > 0 {
            summary += &format!(" · 待连接 {}", self.pending_count);
        }
        summary
    }

    pub fn recalculate(&mut self) {
        if self.backend == BackendKind::Error {
            self.state = TrayState::Error;
            return;
        }
        self.online_count = 0;
        self.direct_count = 0;
        self.relay_derp_count = 0;
        self.relay_peer_count = 0;
        self.pending_count = 0;
        self.offline_count = 0;

        for p in &self.peers {
            match p.kind {
                PeerKind::Direct => {
                    self.direct_count += 1;
                    self.online_count += 1;
                }
                PeerKind::RelayDerp => {
                    self.relay_derp_count += 1;
                    self.online_count += 1;
                }
                PeerKind::RelayPeer => {
                    self.relay_peer_count += 1;
                    self.online_count += 1;
                }
                PeerKind::Pending => {
                    self.pending_count += 1;
                    self.online_count += 1;
                }
                PeerKind::Offline => self.offline_count += 1,
            }
        }

        self.state = if self.backend != BackendKind::Running {
            TrayState::Inactive
        } else if self.direct_count == 0 && self.relay_count() == 0 && self.pending_count == 0 {
            TrayState::NoOnlinePeers
        } else if self.direct_count > 0 && self.relay_count() > 0 {
            TrayState::Mixed
        } else if self.relay_count() > 0 {
            TrayState::Relay
        } else if self.direct_count > 0 {
            TrayState::Direct
        } else {
            TrayState::Pending
        };
    }

    pub fn get_ordered_peers(&self, include_offline: bool) -> Vec<&PeerInfo> {
        let mut list: Vec<&PeerInfo> = self
            .peers
            .iter()
            .filter(|p| p.online || include_offline)
            .collect();
        list.sort_by(|a, b| {
            kind_rank(a.kind)
                .cmp(&kind_rank(b.kind))
                .then_with(|| {
                    a.display_name()
                        .to_lowercase()
                        .cmp(&b.display_name().to_lowercase())
                })
                .then_with(|| a.ip.cmp(&b.ip))
        });
        list
    }

    pub fn build_tooltip(&self) -> String {
        const MAX: usize = 63;
        if self.backend == BackendKind::Error {
            return clip("Tailscale: 状态不可用 · 点击查看", MAX);
        }
        if self.backend == BackendKind::Inactive {
            let mut inactive = format!("Tailscale: {}", self.backend_label());
            let label = self.backend_label();
            if !self.backend_state.is_empty() && self.backend_state != label {
                inactive += &format!("（{}）", self.backend_state);
            }
            return clip(&inactive, MAX);
        }

        let head = match self.state {
            TrayState::Direct => format!("Tailscale: 直连 (P2P) · 在线 {}", self.online_count),
            TrayState::Relay => format!("Tailscale: 中转 · 在线 {}", self.online_count),
            TrayState::Mixed => {
                format!("Tailscale: 直连 {} · 中转 {}", self.direct_count, self.relay_count())
            }
            TrayState::Pending => format!("Tailscale: 等待连接 · 在线 {}", self.online_count),
            _ => "Tailscale: 已连接 · 无在线设备".to_string(),
        };

        let online = self.get_ordered_peers(false);
        if online.is_empty() {
            if self.offline_count > 0 {
                let candidate = format!("{}\n离线 {} 台", head, self.offline_count);
                if utf16_len(&candidate) <= MAX {
                    return candidate;
                }
            }
            return clip(&head, MAX);
        }

        let entries: Vec<String> = online
            .iter()
            .map(|p| format!("{} {}", shorten(&p.display_name(), 12), p.compact_kind_label()))
            .collect();

        for count in (1..=entries.len()).rev() {
            let joined = entries[..count].join(", ");
            let remaining = entries.len() - count;
            let more = if remaining > 0 {
                format!(", +{}", remaining)
            } else {
                String::new()
            };
            let candidate = format!("{}\n{}{}", head, joined, more);
            if utf16_len(&candidate) <= MAX {
                return candidate;
            }
        }

        let more = format!("{}\n+{} 台", head, entries.len());
        if utf16_len(&more) <= MAX {
            return more;
        }
        clip(&head, MAX)
    }
}

fn kind_rank(kind: PeerKind) -> i32 {
    match kind {
        PeerKind::RelayDerp => 0,
        PeerKind::RelayPeer => 1,
        PeerKind::Direct => 2,
        PeerKind::Pending => 3,
        PeerKind::Offline => 4,
    }
}

pub fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

fn take_utf16(s: &str, max_units: usize) -> String {
    let mut out = String::new();
    let mut used = 0usize;
    for ch in s.chars() {
        let w = ch.len_utf16();
        if used + w > max_units {
            break;
        }
        out.push(ch);
        used += w;
    }
    out
}

fn shorten(text: &str, max_len: usize) -> String {
    if text.is_empty() || utf16_len(text) <= max_len {
        return text.to_string();
    }
    format!("{}…", take_utf16(text, max_len - 1))
}

fn clip(text: &str, max_len: usize) -> String {
    if text.is_empty() || utf16_len(text) <= max_len {
        return text.to_string();
    }
    format!("{}…", take_utf16(text, max_len - 1))
}

#[derive(Debug, Clone)]
pub struct PeerWatchState {
    pub kind: PeerKind,
    pub relay_region: String,
    pub relay_address: String,
    pub endpoint: String,
}

#[derive(Debug, Clone)]
pub struct PeerTransition {
    pub peer_key: String,
    pub peer_name: String,
    pub old_kind: PeerKind,
    pub new_kind: PeerKind,
    pub title: String,
    pub message: String,
    pub warning: bool,
}

pub fn capture_states(peers: &[PeerInfo]) -> HashMap<String, PeerWatchState> {
    let mut map = HashMap::new();
    for peer in peers {
        if !peer.online {
            continue;
        }
        let key = if peer.key.is_empty() {
            peer.display_name()
        } else {
            peer.key.clone()
        };
        map.insert(
            key,
            PeerWatchState {
                kind: peer.kind,
                relay_region: peer.relay_region.clone(),
                relay_address: peer.relay_address.clone(),
                endpoint: peer.endpoint.clone(),
            },
        );
    }
    map
}

pub fn compare_states(
    previous: Option<&HashMap<String, PeerWatchState>>,
    current: &[PeerInfo],
) -> Vec<PeerTransition> {
    let mut out = Vec::new();
    let Some(prev) = previous else {
        return out;
    };
    for peer in current {
        if !peer.online {
            continue;
        }
        let key = if peer.key.is_empty() {
            peer.display_name()
        } else {
            peer.key.clone()
        };
        let Some(old) = prev.get(&key) else {
            continue;
        };

        let old_direct = old.kind == PeerKind::Direct;
        let old_relay = matches!(old.kind, PeerKind::RelayDerp | PeerKind::RelayPeer);
        let old_pending = old.kind == PeerKind::Pending;
        let new_direct = peer.kind == PeerKind::Direct;
        let new_relay = matches!(peer.kind, PeerKind::RelayDerp | PeerKind::RelayPeer);
        let name = peer.display_name();
        let label = peer.kind_label();

        let found: Option<(&str, String, bool)> = if old_direct && new_relay {
            Some(("连接变为中转", format!("{} 已从直连 (P2P) 回退为{}", name, label), true))
        } else if old_relay && new_direct {
            Some(("连接变为直连", format!("{} 已切换为直连 (P2P)", name), false))
        } else if old_pending && new_direct {
            Some(("已建立直连", format!("{} 已建立直连 (P2P)", name), false))
        } else if old_pending && new_relay {
            Some(("已建立中转连接", format!("{} 已建立连接，但当前为{}", name, label), true))
        } else if old_relay && new_relay && relay_path_changed(old, peer) {
            Some(("中转路径变化", format!("{} 的中转路径变为{}", name, label), false))
        } else {
            None
        };

        if let Some((title, message, warning)) = found {
            out.push(PeerTransition {
                peer_key: key,
                peer_name: name,
                old_kind: old.kind,
                new_kind: peer.kind,
                title: title.into(),
                message,
                warning,
            });
        }
    }
    out
}

fn relay_path_changed(old: &PeerWatchState, peer: &PeerInfo) -> bool {
    old.kind != peer.kind
        || !old.relay_region.eq_ignore_ascii_case(&peer.relay_region)
        || !old.relay_address.eq_ignore_ascii_case(&peer.relay_address)
}

fn get_dict<'a>(map: &'a Map<String, Value>, key: &str) -> Option<&'a Map<String, Value>> {
    map.get(key).and_then(Value::as_object)
}

fn value_to_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => {
            if *b {
                "True".into()
            } else {
                "False".into()
            }
        }
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

fn get_string(dict: &Map<String, Value>, key: &str) -> String {
    dict.get(key).map(value_to_string).unwrap_or_default()
}

fn get_bool(dict: &Map<String, Value>, key: &str) -> bool {
    match dict.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s.trim().eq_ignore_ascii_case("true"),
        _ => false,
    }
}

fn get_i64(dict: &Map<String, Value>, key: &str) -> i64 {
    match dict.get(key) {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|v| v as i64)).unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse::<i64>().unwrap_or(0),
        _ => 0,
    }
}

fn parse_date(s: &str) -> Option<DateTime<Utc>> {
    if s.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.with_timezone(&Utc));
    }
    chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f")
        .ok()
        .map(|n| n.and_utc())
}

fn get_date(dict: &Map<String, Value>, key: &str) -> Option<DateTime<Utc>> {
    parse_date(&get_string(dict, key))
}

fn first_string(dict: &Map<String, Value>, key: &str) -> String {
    let Some(Value::Array(arr)) = dict.get(key) else {
        return String::new();
    };
    let mut fallback = String::new();
    for item in arr {
        let text = value_to_string(item);
        if text.is_empty() {
            continue;
        }
        if fallback.is_empty() {
            fallback = text.clone();
        }
        if !text.contains(':') {
            return text;
        }
    }
    fallback
}

pub fn parse_status(json: &str) -> Result<TailscaleSnapshot, String> {
    let clean = json.trim().trim_start_matches('\u{FEFF}').trim();
    if clean.is_empty() {
        return Err("Tailscale 返回了空状态".into());
    }
    let root_val: Value =
        serde_json::from_str(clean).map_err(|e| format!("无法解析 Tailscale 状态 JSON：{}", e))?;
    let root = root_val
        .as_object()
        .ok_or_else(|| "Tailscale 状态不是 JSON 对象".to_string())?;

    let backend_state = get_string(root, "BackendState");
    if backend_state.is_empty() {
        return Err("Tailscale 状态缺少 BackendState".into());
    }

    let backend = if backend_state.eq_ignore_ascii_case("Running") {
        BackendKind::Running
    } else {
        BackendKind::Inactive
    };

    let mut snap = TailscaleSnapshot {
        backend,
        backend_state,
        ..Default::default()
    };

    if let Some(self_d) = get_dict(root, "Self") {
        snap.self_name = get_string(self_d, "HostName");
        snap.self_ip = first_string(self_d, "TailscaleIPs");
    }
    if let Some(tailnet) = get_dict(root, "CurrentTailnet") {
        snap.tailnet_name = get_string(tailnet, "Name");
    }

    if let Some(peers_obj) = get_dict(root, "Peer") {
        for (key, val) in peers_obj {
            let Some(pd) = val.as_object() else {
                continue;
            };
            let online = get_bool(pd, "Online");
            let active = get_bool(pd, "Active");
            let cur_addr = get_string(pd, "CurAddr");
            let relay = get_string(pd, "Relay");
            let peer_relay = get_string(pd, "PeerRelay");
            let tx = get_i64(pd, "TxBytes");
            let rx = get_i64(pd, "RxBytes");
            let last_seen = get_date(pd, "LastSeen");
            let last_handshake = get_date(pd, "LastHandshake");
            let any_traffic = tx != 0 || rx != 0;
            let has_handshake = last_handshake.map(|d| d.year() > 1).unwrap_or(false);

            let kind = if !online {
                PeerKind::Offline
            } else if !cur_addr.is_empty() {
                PeerKind::Direct
            } else if !peer_relay.is_empty() {
                PeerKind::RelayPeer
            } else if !relay.is_empty() && (active || any_traffic || has_handshake) {
                PeerKind::RelayDerp
            } else {
                PeerKind::Pending
            };

            snap.peers.push(PeerInfo {
                key: key.clone(),
                host_name: get_string(pd, "HostName"),
                dns_name: get_string(pd, "DNSName"),
                os: get_string(pd, "OS"),
                ip: first_string(pd, "TailscaleIPs"),
                kind,
                relay_region: relay,
                relay_address: peer_relay,
                endpoint: cur_addr,
                tx_bytes: tx,
                rx_bytes: rx,
                online,
                active,
                last_seen_utc: last_seen,
                last_handshake_utc: last_handshake,
            });
        }
    }

    snap.recalculate();
    Ok(snap)
}
