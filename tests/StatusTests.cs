using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using TailscalePeerTray;

internal static class StatusTests
{
    private static int passed;
    private static int failed;
    private static string fixtureDir;

    private static int Main(string[] args)
    {
        try { Console.OutputEncoding = Encoding.UTF8; } catch { }
        fixtureDir = args.Length > 0 ? args[0] : Path.Combine("tests", "fixtures");
        if (!Directory.Exists(fixtureDir))
        {
            Console.WriteLine("Fixture directory not found: " + fixtureDir);
            return 2;
        }

        TestSingleDirect();
        TestSingleDerp();
        TestSinglePeerRelay();
        TestMixed();
        TestNoPeers();
        TestOfflineOnly();
        TestInactive();
        TestPending();
        TestErrors();
        TestTooltipLimits();
        TestTransitions();
        TestHelpers();

        Console.WriteLine();
        Console.WriteLine(string.Format("Passed: {0}, Failed: {1}", passed, failed));
        return failed == 0 ? 0 : 1;
    }

    private static TailscaleSnapshot Load(string name)
    {
        string path = Path.Combine(fixtureDir, name);
        return StatusParser.Parse(File.ReadAllText(path, Encoding.UTF8));
    }

    private static PeerInfo Peer(TailscaleSnapshot s, string key)
    {
        return s.Peers.FirstOrDefault(p => p.Key == key);
    }

    private static void TestSingleDirect()
    {
        TailscaleSnapshot s = Load("single-direct.json");
        Check(s.Backend == BackendKind.Running, "direct: backend running");
        Check(s.State == TrayState.Direct, "direct: tray state Direct");
        Check(s.OnlineCount == 1 && s.DirectCount == 1 && s.RelayCount == 0, "direct: counts");
        Check(s.SelfIP == "100.64.0.1", "direct: self IP prefers IPv4");
        Check(s.MenuSummary == "在线 1 · 直连 1 · 中转 0", "direct: menu summary");
        PeerInfo p = Peer(s, "node-direct");
        Check(p != null && p.Kind == PeerKind.Direct, "direct: peer kind");
        Check(p != null && p.Endpoint == "203.0.113.10:41641", "direct: endpoint");
        Check(p != null && p.KindLabel == "直连 (P2P)" && p.CompactKindLabel == "P2P", "direct: labels");
        Check(p != null && p.BuildMenuTooltip().Contains("203.0.113.10:41641"), "direct: menu tooltip has endpoint");
        Check(s.BuildTooltip().StartsWith("Tailscale: 直连 (P2P)"), "direct: tooltip head");
        Check(s.BuildTooltip().Contains("phone-a P2P"), "direct: tooltip peer line");
    }

    private static void TestSingleDerp()
    {
        TailscaleSnapshot s = Load("single-derp.json");
        Check(s.State == TrayState.Relay, "derp: tray state Relay");
        Check(s.RelayDerpCount == 1 && s.RelayPeerCount == 0, "derp: relay counts");
        PeerInfo p = Peer(s, "node-relay");
        Check(p != null && p.Kind == PeerKind.RelayDerp, "derp: peer kind");
        Check(p != null && p.KindLabel == "中转 (DERP hkg)", "derp: kind label");
        Check(p != null && p.CompactKindLabel == "DERP hkg", "derp: compact label");
        Check(s.BuildTooltip().StartsWith("Tailscale: 中转"), "derp: tooltip head");
        Check(s.BuildTooltip().Contains("phone-b DERP hkg"), "derp: tooltip peer line");
        Check(s.MenuSummary == "在线 1 · 直连 0 · 中转 1", "derp: menu summary");
    }

    private static void TestSinglePeerRelay()
    {
        TailscaleSnapshot s = Load("single-peer-relay.json");
        Check(s.State == TrayState.Relay, "peer-relay: tray state Relay");
        Check(s.RelayPeerCount == 1 && s.RelayDerpCount == 0, "peer-relay: counts");
        PeerInfo p = Peer(s, "node-peer-relay");
        Check(p != null && p.Kind == PeerKind.RelayPeer, "peer-relay: peer kind");
        Check(p != null && p.PeerRelayHost == "100.64.0.9", "peer-relay: host extracted");
        Check(p != null && p.KindLabel == "中转 (对等中继 100.64.0.9)", "peer-relay: kind label");
        Check(s.BuildTooltip().Contains("relay-box 对等中继"), "peer-relay: tooltip");
    }

    private static void TestMixed()
    {
        TailscaleSnapshot s = Load("mixed.json");
        Check(s.State == TrayState.Mixed, "mixed: tray state Mixed");
        Check(s.OnlineCount == 6, "mixed: online count");
        Check(s.DirectCount == 2, "mixed: direct count (includes idle direct)");
        Check(s.RelayDerpCount == 2, "mixed: derp count (includes idle derp with traffic)");
        Check(s.RelayPeerCount == 1, "mixed: peer relay count");
        Check(s.PendingCount == 1, "mixed: pending count");
        Check(s.OfflineCount == 1, "mixed: offline count");
        Check(s.RelayCount == 3, "mixed: relay count");
        Check(Peer(s, "relay-phone").Kind == PeerKind.RelayDerp, "mixed: relay-phone kind");
        Check(Peer(s, "direct-nas").Kind == PeerKind.Direct, "mixed: direct-nas kind");
        Check(Peer(s, "relay-peer-node").Kind == PeerKind.RelayPeer, "mixed: relay-peer-node kind");
        Check(Peer(s, "pending-box").Kind == PeerKind.Pending, "mixed: pending-box kind");
        Check(Peer(s, "idle-direct").Kind == PeerKind.Direct, "mixed: idle-direct kind");
        Check(Peer(s, "idle-derp").Kind == PeerKind.RelayDerp, "mixed: idle-derp kind");
        Check(Peer(s, "offline-phone").Kind == PeerKind.Offline, "mixed: offline-phone kind");
        Check(s.MenuSummary == "在线 6 · 直连 2 · 中转 3 · 待连接 1", "mixed: menu summary");

        List<PeerInfo> online = s.GetOrderedPeers(false);
        Check(online.Count == 6, "mixed: ordered online count");
        Check(online.All(p => p.Online), "mixed: online list excludes offline");
        Check(online[0].IsRelay && online[1].IsRelay && online[2].IsRelay, "mixed: relays sorted first");
        Check(online[3].Kind == PeerKind.Direct && online[4].Kind == PeerKind.Direct, "mixed: direct after relays");
        Check(online[5].Kind == PeerKind.Pending, "mixed: pending last");

        List<PeerInfo> all = s.GetOrderedPeers(true);
        Check(all.Count == 7 && all[6].Kind == PeerKind.Offline, "mixed: offline last when included");

        string tip = s.BuildTooltip();
        Check(tip.StartsWith("Tailscale: 直连 2 · 中转 3"), "mixed: tooltip head");
        Check(tip.Length <= 63, "mixed: tooltip fits 63 chars");
    }

    private static void TestNoPeers()
    {
        TailscaleSnapshot s = Load("no-peers.json");
        Check(s.State == TrayState.NoOnlinePeers, "no-peers: state");
        Check(s.OnlineCount == 0 && s.OfflineCount == 0, "no-peers: counts");
        Check(s.MenuSummary == "当前没有在线设备", "no-peers: menu summary");
        Check(s.BuildTooltip() == "Tailscale: 已连接 · 无在线设备", "no-peers: tooltip");
    }

    private static void TestOfflineOnly()
    {
        TailscaleSnapshot s = Load("offline-only.json");
        Check(s.State == TrayState.NoOnlinePeers, "offline-only: state");
        Check(s.RelayCount == 0, "offline-only: offline Relay field not counted as active relay");
        Check(s.OfflineCount == 2, "offline-only: offline count");
        Check(s.MenuSummary == "当前没有在线设备 · 离线 2 台", "offline-only: menu summary");
        Check(s.BuildTooltip().Contains("离线 2 台"), "offline-only: tooltip mentions offline");
    }

    private static void TestInactive()
    {
        TailscaleSnapshot stopped = Load("stopped.json");
        Check(stopped.Backend == BackendKind.Inactive, "stopped: backend inactive");
        Check(stopped.State == TrayState.Inactive, "stopped: tray state inactive");
        Check(stopped.BackendLabel == "已断开", "stopped: label");
        Check(stopped.MenuSummary.Contains("已断开"), "stopped: menu summary");
        Check(stopped.BuildTooltip().Contains("已断开"), "stopped: tooltip");

        TailscaleSnapshot needsLogin = Load("needs-login.json");
        Check(needsLogin.State == TrayState.Inactive, "needs-login: state inactive");
        Check(needsLogin.BackendLabel == "需要登录", "needs-login: label");
        Check(needsLogin.BuildTooltip().Contains("需要登录"), "needs-login: tooltip");
    }

    private static void TestPending()
    {
        TailscaleSnapshot pendingOnly = Load("pending-only.json");
        Check(pendingOnly.State == TrayState.Pending, "pending-only: state Pending");
        Check(pendingOnly.OnlineCount == 1 && pendingOnly.PendingCount == 1, "pending-only: counts");
        Check(pendingOnly.MenuSummary == "在线 1 · 直连 0 · 中转 0 · 待连接 1", "pending-only: menu summary");
        Check(pendingOnly.BuildTooltip().StartsWith("Tailscale: 等待连接"), "pending-only: tooltip head");

        TailscaleSnapshot directAndPending = Load("direct-plus-pending.json");
        Check(directAndPending.State == TrayState.Direct, "direct+pending: direct wins over pending");
        Check(directAndPending.DirectCount == 1 && directAndPending.PendingCount == 1, "direct+pending: counts");
        Check(directAndPending.BuildTooltip().StartsWith("Tailscale: 直连 (P2P) · 在线 2"), "direct+pending: tooltip head");
    }

    private static void TestErrors()
    {
        bool threw = false;
        try { StatusParser.Parse(File.ReadAllText(Path.Combine(fixtureDir, "malformed.json"))); }
        catch (FormatException) { threw = true; }
        Check(threw, "errors: malformed JSON throws FormatException");

        threw = false;
        try { StatusParser.Parse(""); }
        catch (FormatException) { threw = true; }
        Check(threw, "errors: empty JSON throws FormatException");

        threw = false;
        try { StatusParser.Parse("{\"Peer\":{}}"); }
        catch (FormatException) { threw = true; }
        Check(threw, "errors: missing BackendState throws FormatException");

        TailscaleSnapshot err = TailscaleSnapshot.Error("未找到 tailscale.exe");
        Check(err.Backend == BackendKind.Error && err.State == TrayState.Error, "errors: error snapshot state");
        Check(err.BuildTooltip().Contains("状态不可用"), "errors: tooltip");
        Check(err.MenuSummary.Contains("无法读取"), "errors: menu summary");
    }

    private static void TestTooltipLimits()
    {
        string[] files = new string[]
        {
            "single-direct.json", "single-derp.json", "single-peer-relay.json", "mixed.json",
            "no-peers.json", "offline-only.json", "stopped.json", "needs-login.json",
            "pending-only.json", "direct-plus-pending.json"
        };
        foreach (string file in files)
        {
            string tip = Load(file).BuildTooltip();
            Check(tip.Length > 0 && tip.Length <= 63, "tooltip <= 63 chars: " + file);
        }

        TailscaleSnapshot many = new TailscaleSnapshot();
        many.Backend = BackendKind.Running;
        many.BackendState = "Running";
        many.Peers = new List<PeerInfo>();
        for (int i = 0; i < 20; i++)
        {
            many.Peers.Add(new PeerInfo
            {
                Key = "p" + i,
                HostName = "very-long-device-name-number-" + i,
                IP = "100.64.0." + (i + 1),
                Online = true,
                Kind = i % 2 == 0 ? PeerKind.RelayDerp : PeerKind.Direct,
                RelayRegion = "hkg"
            });
        }
        many.Recalculate();
        string manyTip = many.BuildTooltip();
        Check(manyTip.Length <= 63, "tooltip with many peers <= 63 chars");
        Check(manyTip.Contains("+"), "tooltip with many peers indicates hidden peers");
        Check(many.GetOrderedPeers(false).Count == 20, "many peers: online count");
    }

    private static void TestTransitions()
    {
        PeerInfo p = new PeerInfo
        {
            Key = "p1", HostName = "phone", IP = "100.64.0.10", Online = true,
            Kind = PeerKind.Direct, Endpoint = "203.0.113.10:41641", RelayRegion = "hkg"
        };
        Dictionary<string, PeerWatchState> prev = TransitionAnalyzer.Capture(new PeerInfo[] { p });

        p.Kind = PeerKind.RelayDerp;
        p.Endpoint = "";
        p.RelayRegion = "hkg";
        List<PeerTransition> tr = TransitionAnalyzer.Compare(prev, new PeerInfo[] { p });
        Check(tr.Count == 1 && tr[0].Warning && tr[0].Title == "连接变为中转", "transition: direct -> relay warning");
        Check(tr.Count == 1 && tr[0].Message.Contains("回退"), "transition: direct -> relay message");

        prev = TransitionAnalyzer.Capture(new PeerInfo[] { p });
        p.Kind = PeerKind.Direct;
        p.Endpoint = "203.0.113.10:41641";
        tr = TransitionAnalyzer.Compare(prev, new PeerInfo[] { p });
        Check(tr.Count == 1 && !tr[0].Warning && tr[0].Title == "连接变为直连", "transition: relay -> direct info");

        prev = TransitionAnalyzer.Capture(new PeerInfo[] { p });
        p.Kind = PeerKind.RelayDerp;
        p.RelayRegion = "hkg";
        tr = TransitionAnalyzer.Compare(prev, new PeerInfo[] { p });
        Check(tr.Count == 1 && tr[0].Warning, "transition: direct -> relay again");
        prev = TransitionAnalyzer.Capture(new PeerInfo[] { p });
        p.RelayRegion = "tok";
        tr = TransitionAnalyzer.Compare(prev, new PeerInfo[] { p });
        Check(tr.Count == 1 && tr[0].Title == "中转路径变化" && tr[0].Message.Contains("DERP tok"),
            "transition: DERP region change");

        prev = TransitionAnalyzer.Capture(new PeerInfo[] { p });
        p.Kind = PeerKind.RelayPeer;
        p.RelayAddress = "100.64.0.9:40000:vni:619";
        tr = TransitionAnalyzer.Compare(prev, new PeerInfo[] { p });
        Check(tr.Count == 1 && tr[0].Title == "中转路径变化", "transition: DERP -> peer relay");

        prev = TransitionAnalyzer.Capture(new PeerInfo[] { p });
        p.RelayAddress = "100.64.0.10:40000:vni:620";
        tr = TransitionAnalyzer.Compare(prev, new PeerInfo[] { p });
        Check(tr.Count == 1 && tr[0].Title == "中转路径变化", "transition: peer relay address change");

        p.Kind = PeerKind.Pending;
        p.RelayAddress = "";
        prev = TransitionAnalyzer.Capture(new PeerInfo[] { p });
        p.Kind = PeerKind.Direct;
        p.Endpoint = "203.0.113.10:41641";
        tr = TransitionAnalyzer.Compare(prev, new PeerInfo[] { p });
        Check(tr.Count == 1 && !tr[0].Warning && tr[0].Title == "已建立直连", "transition: pending -> direct");

        p.Kind = PeerKind.Pending;
        p.Endpoint = "";
        prev = TransitionAnalyzer.Capture(new PeerInfo[] { p });
        p.Kind = PeerKind.RelayDerp;
        p.RelayRegion = "hkg";
        tr = TransitionAnalyzer.Compare(prev, new PeerInfo[] { p });
        Check(tr.Count == 1 && tr[0].Warning && tr[0].Title == "已建立中转连接", "transition: pending -> relay");

        p.Kind = PeerKind.Direct;
        p.Endpoint = "203.0.113.10:41641";
        prev = TransitionAnalyzer.Capture(new PeerInfo[] { p });
        p.Kind = PeerKind.Pending;
        tr = TransitionAnalyzer.Compare(prev, new PeerInfo[] { p });
        Check(tr.Count == 0, "transition: direct -> pending is silent");

        p.Kind = PeerKind.Offline;
        p.Online = false;
        prev = TransitionAnalyzer.Capture(new PeerInfo[] { p });
        p.Kind = PeerKind.Direct;
        p.Online = true;
        tr = TransitionAnalyzer.Compare(prev, new PeerInfo[] { p });
        Check(tr.Count == 0, "transition: offline -> online is silent");

        prev = TransitionAnalyzer.Capture(new PeerInfo[0]);
        tr = TransitionAnalyzer.Compare(prev, new PeerInfo[] { p });
        Check(tr.Count == 0, "transition: newly seen peer is silent");

        tr = TransitionAnalyzer.Compare(null, new PeerInfo[] { p });
        Check(tr.Count == 0, "transition: null previous is silent");
    }

    private static void TestHelpers()
    {
        Check(PeerInfo.ExtractPeerRelayHost("100.64.0.9:40000:vni:619") == "100.64.0.9", "helper: peer relay host with vni marker");
        Check(PeerInfo.ExtractPeerRelayHost("100.64.0.9:40000:619") == "100.64.0.9", "helper: peer relay host without vni marker");
        Check(PeerInfo.ExtractPeerRelayHost("[fd7a:115c:a1e0::1]:40000:vni:2") == "fd7a:115c:a1e0::1", "helper: peer relay IPv6 host");
        Check(PeerInfo.ExtractPeerRelayHost("") == "", "helper: peer relay empty");

        Check(PeerInfo.FormatBytes(0) == "0 B", "helper: format 0 B");
        Check(PeerInfo.FormatBytes(1023) == "1023 B", "helper: format bytes");
        Check(PeerInfo.FormatBytes(1024) == "1 KB", "helper: format 1 KB");
        Check(PeerInfo.FormatBytes(1536) == "1.5 KB", "helper: format 1.5 KB");
        Check(PeerInfo.FormatBytes(1048576) == "1 MB", "helper: format 1 MB");
    }

    private static void Check(bool condition, string name)
    {
        if (condition)
        {
            passed++;
            Console.WriteLine("PASS  " + name);
        }
        else
        {
            failed++;
            Console.WriteLine("FAIL  " + name);
        }
    }
}
