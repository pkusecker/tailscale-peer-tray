use chrono::Utc;
use std::fs;
use std::path::PathBuf;
use tailscale_peer_tray::model::*;

fn fixture(name: &str) -> TailscaleSnapshot {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    let text = fs::read_to_string(path).unwrap();
    parse_status(&text).unwrap()
}

fn peer<'a>(s: &'a TailscaleSnapshot, key: &str) -> &'a PeerInfo {
    s.peers.iter().find(|p| p.key == key).unwrap()
}

#[test]
fn single_direct() {
    let s = fixture("single-direct.json");
    assert_eq!(s.backend, BackendKind::Running);
    assert_eq!(s.state, TrayState::Direct);
    assert_eq!((s.online_count, s.direct_count, s.relay_count()), (1, 1, 0));
    assert_eq!(s.self_ip, "100.64.0.1");
    assert_eq!(s.menu_summary(), "在线 1 · 直连 1 · 中转 0");
    let p = peer(&s, "node-direct");
    assert_eq!(p.kind, PeerKind::Direct);
    assert_eq!(p.endpoint, "203.0.113.10:41641");
    assert_eq!(p.kind_label(), "直连 (P2P)");
    assert_eq!(p.compact_kind_label(), "P2P");
    assert!(p.build_menu_tooltip(Utc::now()).contains("203.0.113.10:41641"));
    assert!(s.build_tooltip().starts_with("Tailscale: 直连 (P2P)"));
    assert!(s.build_tooltip().contains("phone-a P2P"));
}

#[test]
fn single_derp() {
    let s = fixture("single-derp.json");
    assert_eq!(s.state, TrayState::Relay);
    assert_eq!((s.relay_derp_count, s.relay_peer_count), (1, 0));
    let p = peer(&s, "node-relay");
    assert_eq!(p.kind, PeerKind::RelayDerp);
    assert_eq!(p.kind_label(), "中转 (DERP hkg)");
    assert_eq!(p.compact_kind_label(), "DERP hkg");
    assert!(s.build_tooltip().starts_with("Tailscale: 中转"));
    assert!(s.build_tooltip().contains("phone-b DERP hkg"));
    assert_eq!(s.menu_summary(), "在线 1 · 直连 0 · 中转 1");
}

#[test]
fn single_peer_relay() {
    let s = fixture("single-peer-relay.json");
    assert_eq!(s.state, TrayState::Relay);
    assert_eq!((s.relay_peer_count, s.relay_derp_count), (1, 0));
    let p = peer(&s, "node-peer-relay");
    assert_eq!(p.kind, PeerKind::RelayPeer);
    assert_eq!(p.peer_relay_host(), "100.64.0.9");
    assert_eq!(p.kind_label(), "中转 (对等中继 100.64.0.9)");
    assert!(s.build_tooltip().contains("relay-box 对等中继"));
}

#[test]
fn mixed() {
    let s = fixture("mixed.json");
    assert_eq!(s.state, TrayState::Mixed);
    assert_eq!(s.online_count, 6);
    assert_eq!(s.direct_count, 2);
    assert_eq!(s.relay_derp_count, 2);
    assert_eq!(s.relay_peer_count, 1);
    assert_eq!(s.pending_count, 1);
    assert_eq!(s.offline_count, 1);
    assert_eq!(s.relay_count(), 3);
    assert_eq!(peer(&s, "relay-phone").kind, PeerKind::RelayDerp);
    assert_eq!(peer(&s, "direct-nas").kind, PeerKind::Direct);
    assert_eq!(peer(&s, "relay-peer-node").kind, PeerKind::RelayPeer);
    assert_eq!(peer(&s, "pending-box").kind, PeerKind::Pending);
    assert_eq!(peer(&s, "idle-direct").kind, PeerKind::Direct);
    assert_eq!(peer(&s, "idle-derp").kind, PeerKind::RelayDerp);
    assert_eq!(peer(&s, "offline-phone").kind, PeerKind::Offline);
    assert_eq!(s.menu_summary(), "在线 6 · 直连 2 · 中转 3 · 待连接 1");

    let online = s.get_ordered_peers(false);
    assert_eq!(online.len(), 6);
    assert!(online.iter().all(|p| p.online));
    assert!(online[0].is_relay() && online[1].is_relay() && online[2].is_relay());
    assert_eq!(online[3].kind, PeerKind::Direct);
    assert_eq!(online[4].kind, PeerKind::Direct);
    assert_eq!(online[5].kind, PeerKind::Pending);

    let all = s.get_ordered_peers(true);
    assert_eq!(all.len(), 7);
    assert_eq!(all[6].kind, PeerKind::Offline);

    let tip = s.build_tooltip();
    assert!(tip.starts_with("Tailscale: 直连 2 · 中转 3"));
    assert!(utf16_len(&tip) <= 63);
}

#[test]
fn no_peers_and_offline_only() {
    let s = fixture("no-peers.json");
    assert_eq!(s.state, TrayState::NoOnlinePeers);
    assert_eq!((s.online_count, s.offline_count), (0, 0));
    assert_eq!(s.menu_summary(), "当前没有在线设备");
    assert_eq!(s.build_tooltip(), "Tailscale: 已连接 · 无在线设备");

    let off = fixture("offline-only.json");
    assert_eq!(off.state, TrayState::NoOnlinePeers);
    assert_eq!(off.relay_count(), 0);
    assert_eq!(off.offline_count, 2);
    assert_eq!(off.menu_summary(), "当前没有在线设备 · 离线 2 台");
    assert!(off.build_tooltip().contains("离线 2 台"));
}

#[test]
fn inactive_states() {
    let stopped = fixture("stopped.json");
    assert_eq!(stopped.backend, BackendKind::Inactive);
    assert_eq!(stopped.state, TrayState::Inactive);
    assert_eq!(stopped.backend_label(), "已断开");
    assert!(stopped.menu_summary().contains("已断开"));
    assert!(stopped.build_tooltip().contains("已断开"));

    let login = fixture("needs-login.json");
    assert_eq!(login.state, TrayState::Inactive);
    assert_eq!(login.backend_label(), "需要登录");
    assert!(login.build_tooltip().contains("需要登录"));
}

#[test]
fn pending_states() {
    let p = fixture("pending-only.json");
    assert_eq!(p.state, TrayState::Pending);
    assert_eq!((p.online_count, p.pending_count), (1, 1));
    assert_eq!(p.menu_summary(), "在线 1 · 直连 0 · 中转 0 · 待连接 1");
    assert!(p.build_tooltip().starts_with("Tailscale: 等待连接"));

    let dp = fixture("direct-plus-pending.json");
    assert_eq!(dp.state, TrayState::Direct);
    assert_eq!((dp.direct_count, dp.pending_count), (1, 1));
    assert!(dp.build_tooltip().starts_with("Tailscale: 直连 (P2P) · 在线 2"));
}

#[test]
fn errors() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let malformed = fs::read_to_string(dir.join("malformed.json")).unwrap();
    assert!(parse_status(&malformed).is_err());
    assert!(parse_status("").is_err());
    assert!(parse_status("{\"Peer\":{}}").is_err());

    let err = TailscaleSnapshot::error("未找到 tailscale.exe");
    assert_eq!(err.backend, BackendKind::Error);
    assert_eq!(err.state, TrayState::Error);
    assert!(err.build_tooltip().contains("状态不可用"));
    assert!(err.menu_summary().contains("无法读取"));
}

#[test]
fn tooltip_limits() {
    for file in [
        "single-direct.json",
        "single-derp.json",
        "single-peer-relay.json",
        "mixed.json",
        "no-peers.json",
        "offline-only.json",
        "stopped.json",
        "needs-login.json",
        "pending-only.json",
        "direct-plus-pending.json",
    ] {
        let tip = fixture(file).build_tooltip();
        assert!(utf16_len(&tip) > 0 && utf16_len(&tip) <= 63, "{}", file);
    }

    let mut many = TailscaleSnapshot::default();
    many.backend = BackendKind::Running;
    many.backend_state = "Running".into();
    for i in 0..20 {
        many.peers.push(PeerInfo {
            key: format!("p{}", i),
            host_name: format!("very-long-device-name-number-{}", i),
            ip: format!("100.64.0.{}", i + 1),
            online: true,
            kind: if i % 2 == 0 { PeerKind::RelayDerp } else { PeerKind::Direct },
            relay_region: "hkg".into(),
            ..Default::default()
        });
    }
    many.recalculate();
    let tip = many.build_tooltip();
    assert!(utf16_len(&tip) <= 63);
    assert!(tip.contains('+'));
    assert_eq!(many.get_ordered_peers(false).len(), 20);
}

#[test]
fn transitions() {
    let mut p = PeerInfo {
        key: "p1".into(),
        host_name: "phone".into(),
        ip: "100.64.0.10".into(),
        online: true,
        kind: PeerKind::Direct,
        endpoint: "203.0.113.10:41641".into(),
        relay_region: "hkg".into(),
        ..Default::default()
    };

    let prev = capture_states(&[p.clone()]);
    p.kind = PeerKind::RelayDerp;
    p.endpoint = "".into();
    let tr = compare_states(Some(&prev), &[p.clone()]);
    assert_eq!(tr.len(), 1);
    assert!(tr[0].warning && tr[0].title == "连接变为中转" && tr[0].message.contains("回退"));

    let prev = capture_states(&[p.clone()]);
    p.kind = PeerKind::Direct;
    p.endpoint = "203.0.113.10:41641".into();
    let tr = compare_states(Some(&prev), &[p.clone()]);
    assert_eq!(tr.len(), 1);
    assert!(!tr[0].warning && tr[0].title == "连接变为直连");

    let prev = capture_states(&[p.clone()]);
    p.kind = PeerKind::RelayDerp;
    p.relay_region = "hkg".into();
    let tr = compare_states(Some(&prev), &[p.clone()]);
    assert_eq!(tr.len(), 1);
    assert!(tr[0].warning);

    let prev = capture_states(&[p.clone()]);
    p.relay_region = "tok".into();
    let tr = compare_states(Some(&prev), &[p.clone()]);
    assert_eq!(tr.len(), 1);
    assert_eq!(tr[0].title, "中转路径变化");
    assert!(tr[0].message.contains("DERP tok"));

    let prev = capture_states(&[p.clone()]);
    p.kind = PeerKind::RelayPeer;
    p.relay_address = "100.64.0.9:40000:vni:619".into();
    let tr = compare_states(Some(&prev), &[p.clone()]);
    assert_eq!(tr.len(), 1);
    assert_eq!(tr[0].title, "中转路径变化");

    let prev = capture_states(&[p.clone()]);
    p.relay_address = "100.64.0.10:40000:vni:620".into();
    let tr = compare_states(Some(&prev), &[p.clone()]);
    assert_eq!(tr.len(), 1);
    assert_eq!(tr[0].title, "中转路径变化");

    p.kind = PeerKind::Pending;
    p.relay_address = "".into();
    let prev = capture_states(&[p.clone()]);
    p.kind = PeerKind::Direct;
    p.endpoint = "203.0.113.10:41641".into();
    let tr = compare_states(Some(&prev), &[p.clone()]);
    assert_eq!(tr.len(), 1);
    assert!(!tr[0].warning && tr[0].title == "已建立直连");

    p.kind = PeerKind::Pending;
    p.endpoint = "".into();
    let prev = capture_states(&[p.clone()]);
    p.kind = PeerKind::RelayDerp;
    p.relay_region = "hkg".into();
    let tr = compare_states(Some(&prev), &[p.clone()]);
    assert_eq!(tr.len(), 1);
    assert!(tr[0].warning && tr[0].title == "已建立中转连接");

    p.kind = PeerKind::Direct;
    p.endpoint = "203.0.113.10:41641".into();
    let prev = capture_states(&[p.clone()]);
    p.kind = PeerKind::Pending;
    assert_eq!(compare_states(Some(&prev), &[p.clone()]).len(), 0);

    p.kind = PeerKind::Offline;
    p.online = false;
    let prev = capture_states(&[p.clone()]);
    p.kind = PeerKind::Direct;
    p.online = true;
    assert_eq!(compare_states(Some(&prev), &[p.clone()]).len(), 0);

    let empty = capture_states(&[]);
    assert_eq!(compare_states(Some(&empty), &[p.clone()]).len(), 0);
    assert_eq!(compare_states(None, &[p.clone()]).len(), 0);
}

#[test]
fn helpers() {
    assert_eq!(extract_peer_relay_host("100.64.0.9:40000:vni:619"), "100.64.0.9");
    assert_eq!(extract_peer_relay_host("100.64.0.9:40000:619"), "100.64.0.9");
    assert_eq!(
        extract_peer_relay_host("[fd7a:115c:a1e0::1]:40000:vni:2"),
        "fd7a:115c:a1e0::1"
    );
    assert_eq!(extract_peer_relay_host(""), "");
    assert_eq!(format_bytes(0), "0 B");
    assert_eq!(format_bytes(1023), "1023 B");
    assert_eq!(format_bytes(1024), "1 KB");
    assert_eq!(format_bytes(1536), "1.5 KB");
    assert_eq!(format_bytes(1048576), "1 MB");
}
