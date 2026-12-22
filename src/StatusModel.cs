using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;
using System.Web.Script.Serialization;

namespace TailscalePeerTray
{
    public enum BackendKind
    {
        Running,
        Inactive,
        Error
    }

    public enum PeerKind
    {
        Direct,
        RelayDerp,
        RelayPeer,
        Pending,
        Offline
    }

    public enum TrayState
    {
        Direct,
        Relay,
        Mixed,
        NoOnlinePeers,
        Pending,
        Inactive,
        Error
    }

    public sealed class PeerInfo
    {
        public string Key { get; set; }
        public string HostName { get; set; }
        public string DNSName { get; set; }
        public string OS { get; set; }
        public string IP { get; set; }
        public PeerKind Kind { get; set; }
        public string RelayRegion { get; set; }
        public string RelayAddress { get; set; }
        public string Endpoint { get; set; }
        public long TxBytes { get; set; }
        public long RxBytes { get; set; }
        public bool Online { get; set; }
        public bool Active { get; set; }
        public DateTime LastSeenUtc { get; set; }
        public DateTime LastHandshakeUtc { get; set; }

        public string DisplayName
        {
            get
            {
                if (!string.IsNullOrWhiteSpace(HostName))
                    return HostName.Trim();
                if (!string.IsNullOrEmpty(DNSName))
                {
                    string dns = DNSName.TrimEnd('.');
                    int dot = dns.IndexOf('.');
                    if (dot > 0)
                        return dns.Substring(0, dot);
                    if (dns.Length > 0)
                        return dns;
                }
                if (!string.IsNullOrEmpty(IP))
                    return IP;
                return "(未知设备)";
            }
        }

        public bool IsRelay
        {
            get { return Kind == PeerKind.RelayDerp || Kind == PeerKind.RelayPeer; }
        }

        public string PeerRelayHost
        {
            get { return ExtractPeerRelayHost(RelayAddress); }
        }

        public string KindLabel
        {
            get { return FormatKindLabel(Kind, RelayRegion, RelayAddress); }
        }

        public string CompactKindLabel
        {
            get
            {
                switch (Kind)
                {
                    case PeerKind.Direct:
                        return "P2P";
                    case PeerKind.RelayDerp:
                        return string.IsNullOrEmpty(RelayRegion) ? "DERP" : "DERP " + RelayRegion;
                    case PeerKind.RelayPeer:
                        return "对等中继";
                    case PeerKind.Pending:
                        return "待连接";
                    default:
                        return "离线";
                }
            }
        }

        public static string FormatKindLabel(PeerKind kind, string relayRegion, string relayAddress)
        {
            switch (kind)
            {
                case PeerKind.Direct:
                    return "直连 (P2P)";
                case PeerKind.RelayDerp:
                    return string.IsNullOrEmpty(relayRegion) ? "中转 (DERP 中继)" : "中转 (DERP " + relayRegion + ")";
                case PeerKind.RelayPeer:
                    string host = ExtractPeerRelayHost(relayAddress);
                    return string.IsNullOrEmpty(host) ? "中转 (对等中继)" : "中转 (对等中继 " + host + ")";
                case PeerKind.Pending:
                    return "等待连接";
                default:
                    return "离线";
            }
        }

        public static string ExtractPeerRelayHost(string relayAddress)
        {
            if (string.IsNullOrEmpty(relayAddress))
                return "";
            string value = relayAddress.Trim();
            int vni = value.IndexOf(":vni:", StringComparison.OrdinalIgnoreCase);
            string hostPort = vni > 0 ? value.Substring(0, vni) : value;

            if (hostPort.StartsWith("["))
            {
                int close = hostPort.IndexOf(']');
                if (close > 0)
                    return hostPort.Substring(1, close - 1);
            }

            int firstColon = hostPort.IndexOf(':');
            int lastColon = hostPort.LastIndexOf(':');
            if (firstColon > 0 && firstColon == lastColon)
                return hostPort.Substring(0, firstColon);

            if (firstColon > 0)
            {
                // Format documented as ip:port:vni (without an explicit "vni:" marker).
                string first = hostPort.Substring(0, firstColon);
                string rest = hostPort.Substring(firstColon + 1);
                int secondColon = rest.IndexOf(':');
                if (secondColon > 0 && first.IndexOf('.') > 0)
                    return first;
            }

            return hostPort;
        }

        public string BuildMenuTooltip()
        {
            StringBuilder sb = new StringBuilder();
            string title = string.IsNullOrEmpty(IP) ? DisplayName : IP;
            if (!string.IsNullOrEmpty(OS))
                title += " · " + OS;
            sb.AppendLine(title);
            if (!Online)
            {
                string lastSeen = FormatRelativeTime(LastSeenUtc);
                sb.AppendLine(lastSeen.Length > 0 ? "离线 · 最后在线 " + lastSeen : "离线");
            }
            else
            {
                switch (Kind)
                {
                    case PeerKind.Direct:
                        sb.AppendLine("当前路径：直连 (P2P)");
                        if (!string.IsNullOrEmpty(Endpoint))
                            sb.AppendLine("对端地址：" + Endpoint);
                        break;
                    case PeerKind.RelayDerp:
                        sb.AppendLine("当前路径：中转（DERP 中继" + (string.IsNullOrEmpty(RelayRegion) ? "" : "，区域 " + RelayRegion) + "）");
                        break;
                    case PeerKind.RelayPeer:
                        sb.AppendLine("当前路径：中转（对等中继" + (string.IsNullOrEmpty(RelayAddress) ? "" : " " + RelayAddress) + "）");
                        break;
                    default:
                        sb.AppendLine("当前路径：尚未建立连接（在线但暂无流量）");
                        break;
                }
                if (TxBytes > 0 || RxBytes > 0)
                    sb.AppendLine("流量：发送 " + FormatBytes(TxBytes) + " / 接收 " + FormatBytes(RxBytes));
            }
            sb.Append("点击复制 Tailscale IP");
            return sb.ToString();
        }

        public static string FormatBytes(long bytes)
        {
            if (bytes < 0)
                bytes = 0;
            double value = bytes;
            string[] units = { "B", "KB", "MB", "GB", "TB" };
            int unit = 0;
            while (value >= 1024.0 && unit < units.Length - 1)
            {
                value /= 1024.0;
                unit++;
            }
            if (unit == 0)
                return bytes.ToString(CultureInfo.InvariantCulture) + " B";
            return value.ToString("0.##", CultureInfo.InvariantCulture) + " " + units[unit];
        }

        public static string FormatRelativeTime(DateTime utc)
        {
            if (utc.Year <= 1)
                return "";
            TimeSpan elapsed = DateTime.UtcNow - utc.ToUniversalTime();
            if (elapsed.TotalSeconds < 60)
                return "刚刚";
            if (elapsed.TotalMinutes < 60)
                return ((int)elapsed.TotalMinutes).ToString(CultureInfo.InvariantCulture) + " 分钟前";
            if (elapsed.TotalHours < 24)
                return ((int)elapsed.TotalHours).ToString(CultureInfo.InvariantCulture) + " 小时前";
            return ((int)elapsed.TotalDays).ToString(CultureInfo.InvariantCulture) + " 天前";
        }
    }

    public sealed class TailscaleSnapshot
    {
        public BackendKind Backend { get; set; }
        public string BackendState { get; set; }
        public string ErrorMessage { get; set; }
        public string SelfName { get; set; }
        public string SelfIP { get; set; }
        public string TailnetName { get; set; }
        public List<PeerInfo> Peers { get; set; }
        public int OnlineCount { get; set; }
        public int DirectCount { get; set; }
        public int RelayDerpCount { get; set; }
        public int RelayPeerCount { get; set; }
        public int PendingCount { get; set; }
        public int OfflineCount { get; set; }
        public TrayState State { get; set; }

        public int RelayCount
        {
            get { return RelayDerpCount + RelayPeerCount; }
        }

        public static TailscaleSnapshot Error(string message)
        {
            return new TailscaleSnapshot
            {
                Backend = BackendKind.Error,
                BackendState = "Error",
                ErrorMessage = string.IsNullOrEmpty(message) ? "未知错误" : message,
                Peers = new List<PeerInfo>(),
                State = TrayState.Error
            };
        }

        public string BackendLabel
        {
            get
            {
                switch (BackendState ?? "")
                {
                    case "Running":
                        return "已连接";
                    case "Stopped":
                        return "已断开";
                    case "NeedsLogin":
                        return "需要登录";
                    case "Starting":
                        return "正在启动";
                    case "NoState":
                        return "未初始化";
                    default:
                        return string.IsNullOrEmpty(BackendState) ? "状态未知" : BackendState;
                }
            }
        }

        public string MenuSummary
        {
            get
            {
                if (Backend == BackendKind.Error)
                    return "无法读取 Tailscale 状态";
                if (Backend == BackendKind.Inactive)
                {
                    string backendText = string.IsNullOrEmpty(BackendState) ? "未知" : BackendState;
                    if (!string.IsNullOrEmpty(BackendState) && BackendState != BackendLabel)
                        return "后端状态：" + backendText + "（" + BackendLabel + "）";
                    return "后端状态：" + BackendLabel;
                }
                if (OnlineCount == 0)
                {
                    string s = "当前没有在线设备";
                    if (OfflineCount > 0)
                        s += " · 离线 " + OfflineCount + " 台";
                    return s;
                }
                string summary = "在线 " + OnlineCount + " · 直连 " + DirectCount + " · 中转 " + RelayCount;
                if (PendingCount > 0)
                    summary += " · 待连接 " + PendingCount;
                return summary;
            }
        }

        public void Recalculate()
        {
            if (Backend == BackendKind.Error)
            {
                State = TrayState.Error;
                return;
            }

            OnlineCount = 0;
            DirectCount = 0;
            RelayDerpCount = 0;
            RelayPeerCount = 0;
            PendingCount = 0;
            OfflineCount = 0;

            if (Peers != null)
            {
                foreach (PeerInfo peer in Peers)
                {
                    switch (peer.Kind)
                    {
                        case PeerKind.Direct:
                            DirectCount++;
                            OnlineCount++;
                            break;
                        case PeerKind.RelayDerp:
                            RelayDerpCount++;
                            OnlineCount++;
                            break;
                        case PeerKind.RelayPeer:
                            RelayPeerCount++;
                            OnlineCount++;
                            break;
                        case PeerKind.Pending:
                            PendingCount++;
                            OnlineCount++;
                            break;
                        default:
                            OfflineCount++;
                            break;
                    }
                }
            }

            if (Backend != BackendKind.Running)
                State = TrayState.Inactive;
            else if (DirectCount == 0 && RelayCount == 0 && PendingCount == 0)
                State = TrayState.NoOnlinePeers;
            else if (DirectCount > 0 && RelayCount > 0)
                State = TrayState.Mixed;
            else if (RelayCount > 0)
                State = TrayState.Relay;
            else if (DirectCount > 0)
                State = TrayState.Direct;
            else
                State = TrayState.Pending;
        }

        public List<PeerInfo> GetOrderedPeers(bool includeOffline)
        {
            List<PeerInfo> list = new List<PeerInfo>();
            if (Peers != null)
            {
                foreach (PeerInfo p in Peers)
                {
                    if (p.Online || includeOffline)
                        list.Add(p);
                }
            }
            list.Sort(delegate(PeerInfo a, PeerInfo b)
            {
                int ra = KindRank(a.Kind);
                int rb = KindRank(b.Kind);
                if (ra != rb)
                    return ra.CompareTo(rb);
                int byName = string.Compare(a.DisplayName, b.DisplayName, StringComparison.OrdinalIgnoreCase);
                if (byName != 0)
                    return byName;
                return string.Compare(a.IP ?? "", b.IP ?? "", StringComparison.Ordinal);
            });
            return list;
        }

        private static int KindRank(PeerKind kind)
        {
            switch (kind)
            {
                case PeerKind.RelayDerp:
                    return 0;
                case PeerKind.RelayPeer:
                    return 1;
                case PeerKind.Direct:
                    return 2;
                case PeerKind.Pending:
                    return 3;
                default:
                    return 4;
            }
        }

        public string BuildTooltip()
        {
            const int maxLength = 63;
            if (Backend == BackendKind.Error)
                return Clip("Tailscale: 状态不可用 · 点击查看", maxLength);
            if (Backend == BackendKind.Inactive)
            {
                string inactive = "Tailscale: " + BackendLabel;
                if (!string.IsNullOrEmpty(BackendState) && BackendState != BackendLabel)
                    inactive += "（" + BackendState + "）";
                return Clip(inactive, maxLength);
            }

            string head;
            switch (State)
            {
                case TrayState.Direct:
                    head = "Tailscale: 直连 (P2P) · 在线 " + OnlineCount;
                    break;
                case TrayState.Relay:
                    head = "Tailscale: 中转 · 在线 " + OnlineCount;
                    break;
                case TrayState.Mixed:
                    head = "Tailscale: 直连 " + DirectCount + " · 中转 " + RelayCount;
                    break;
                case TrayState.Pending:
                    head = "Tailscale: 等待连接 · 在线 " + OnlineCount;
                    break;
                default:
                    head = "Tailscale: 已连接 · 无在线设备";
                    break;
            }

            List<PeerInfo> online = GetOrderedPeers(false);
            if (online.Count == 0)
            {
                if (OfflineCount > 0)
                {
                    string candidate = head + "\n离线 " + OfflineCount + " 台";
                    if (candidate.Length <= maxLength)
                        return candidate;
                }
                return Clip(head, maxLength);
            }

            List<string> entries = new List<string>();
            foreach (PeerInfo peer in online)
                entries.Add(Shorten(peer.DisplayName, 12) + " " + peer.CompactKindLabel);

            for (int count = entries.Count; count >= 1; count--)
            {
                string joined = string.Join(", ", entries.Take(count).ToArray());
                int remaining = entries.Count - count;
                string candidate = head + "\n" + joined + (remaining > 0 ? ", +" + remaining : "");
                if (candidate.Length <= maxLength)
                    return candidate;
            }

            string more = head + "\n+" + entries.Count + " 台";
            if (more.Length <= maxLength)
                return more;
            return Clip(head, maxLength);
        }

        private static string Shorten(string text, int maxLength)
        {
            if (string.IsNullOrEmpty(text) || text.Length <= maxLength)
                return text ?? "";
            return text.Substring(0, maxLength - 1) + "…";
        }

        private static string Clip(string text, int maxLength)
        {
            if (string.IsNullOrEmpty(text))
                return "";
            if (text.Length <= maxLength)
                return text;
            return text.Substring(0, maxLength - 1) + "…";
        }
    }

    public sealed class PeerWatchState
    {
        public PeerKind Kind { get; set; }
        public string RelayRegion { get; set; }
        public string RelayAddress { get; set; }
        public string Endpoint { get; set; }
    }

    public sealed class PeerTransition
    {
        public string PeerKey { get; set; }
        public string PeerName { get; set; }
        public PeerKind OldKind { get; set; }
        public PeerKind NewKind { get; set; }
        public string Title { get; set; }
        public string Message { get; set; }
        public bool Warning { get; set; }
    }

    public static class TransitionAnalyzer
    {
        public static Dictionary<string, PeerWatchState> Capture(IEnumerable<PeerInfo> peers)
        {
            Dictionary<string, PeerWatchState> map = new Dictionary<string, PeerWatchState>();
            if (peers == null)
                return map;
            foreach (PeerInfo peer in peers)
            {
                if (!peer.Online)
                    continue;
                map[peer.Key ?? peer.DisplayName] = new PeerWatchState
                {
                    Kind = peer.Kind,
                    RelayRegion = peer.RelayRegion ?? "",
                    RelayAddress = peer.RelayAddress ?? "",
                    Endpoint = peer.Endpoint ?? ""
                };
            }
            return map;
        }

        public static List<PeerTransition> Compare(Dictionary<string, PeerWatchState> previous, IEnumerable<PeerInfo> currentPeers)
        {
            List<PeerTransition> transitions = new List<PeerTransition>();
            if (previous == null || currentPeers == null)
                return transitions;

            foreach (PeerInfo peer in currentPeers)
            {
                if (!peer.Online)
                    continue;
                string key = peer.Key ?? peer.DisplayName;
                PeerWatchState old;
                if (!previous.TryGetValue(key, out old))
                    continue;

                bool oldDirect = old.Kind == PeerKind.Direct;
                bool oldRelay = old.Kind == PeerKind.RelayDerp || old.Kind == PeerKind.RelayPeer;
                bool oldPending = old.Kind == PeerKind.Pending;
                bool newDirect = peer.Kind == PeerKind.Direct;
                bool newRelay = peer.Kind == PeerKind.RelayDerp || peer.Kind == PeerKind.RelayPeer;

                if (oldDirect && newRelay)
                {
                    transitions.Add(Make(peer,
                        "连接变为中转",
                        string.Format("{0} 已从直连 (P2P) 回退为{1}", peer.DisplayName, peer.KindLabel),
                        true, old.Kind, peer.Kind));
                }
                else if (oldRelay && newDirect)
                {
                    transitions.Add(Make(peer,
                        "连接变为直连",
                        string.Format("{0} 已切换为直连 (P2P)", peer.DisplayName),
                        false, old.Kind, peer.Kind));
                }
                else if (oldPending && newDirect)
                {
                    transitions.Add(Make(peer,
                        "已建立直连",
                        string.Format("{0} 已建立直连 (P2P)", peer.DisplayName),
                        false, old.Kind, peer.Kind));
                }
                else if (oldPending && newRelay)
                {
                    transitions.Add(Make(peer,
                        "已建立中转连接",
                        string.Format("{0} 已建立连接，但当前为{1}", peer.DisplayName, peer.KindLabel),
                        true, old.Kind, peer.Kind));
                }
                else if (oldRelay && newRelay && RelayPathChanged(old, peer))
                {
                    transitions.Add(Make(peer,
                        "中转路径变化",
                        string.Format("{0} 的中转路径变为{1}", peer.DisplayName, peer.KindLabel),
                        false, old.Kind, peer.Kind));
                }
            }
            return transitions;
        }

        private static bool RelayPathChanged(PeerWatchState old, PeerInfo peer)
        {
            if (old.Kind != peer.Kind)
                return true;
            if (!string.Equals(old.RelayRegion ?? "", peer.RelayRegion ?? "", StringComparison.OrdinalIgnoreCase))
                return true;
            if (!string.Equals(old.RelayAddress ?? "", peer.RelayAddress ?? "", StringComparison.OrdinalIgnoreCase))
                return true;
            return false;
        }

        private static PeerTransition Make(PeerInfo peer, string title, string message, bool warning, PeerKind oldKind, PeerKind newKind)
        {
            return new PeerTransition
            {
                PeerKey = peer.Key ?? peer.DisplayName,
                PeerName = peer.DisplayName,
                OldKind = oldKind,
                NewKind = newKind,
                Title = title,
                Message = message,
                Warning = warning
            };
        }
    }

    public static class StatusParser
    {
        public static TailscaleSnapshot Parse(string json)
        {
            if (string.IsNullOrWhiteSpace(json))
                throw new FormatException("Tailscale 返回了空状态");
            string clean = json.Trim().TrimStart('\uFEFF');

            JavaScriptSerializer serializer = new JavaScriptSerializer();
            serializer.MaxJsonLength = 16 * 1024 * 1024;

            Dictionary<string, object> root;
            try
            {
                root = serializer.DeserializeObject(clean) as Dictionary<string, object>;
            }
            catch (Exception ex)
            {
                throw new FormatException("无法解析 Tailscale 状态 JSON：" + ex.Message, ex);
            }
            if (root == null)
                throw new FormatException("Tailscale 状态不是 JSON 对象");

            string backendState = GetString(root, "BackendState");
            if (string.IsNullOrEmpty(backendState))
                throw new FormatException("Tailscale 状态缺少 BackendState");

            TailscaleSnapshot snapshot = new TailscaleSnapshot();
            snapshot.BackendState = backendState;
            snapshot.ErrorMessage = "";
            snapshot.Backend = string.Equals(backendState, "Running", StringComparison.OrdinalIgnoreCase)
                ? BackendKind.Running
                : BackendKind.Inactive;
            snapshot.Peers = new List<PeerInfo>();

            Dictionary<string, object> self = GetDict(root, "Self");
            if (self != null)
            {
                snapshot.SelfName = GetString(self, "HostName");
                snapshot.SelfIP = FirstString(self, "TailscaleIPs");
            }
            Dictionary<string, object> tailnet = GetDict(root, "CurrentTailnet");
            if (tailnet != null)
                snapshot.TailnetName = GetString(tailnet, "Name");

            Dictionary<string, object> peers = GetDict(root, "Peer");
            if (peers != null)
            {
                foreach (KeyValuePair<string, object> entry in peers)
                {
                    Dictionary<string, object> pd = entry.Value as Dictionary<string, object>;
                    if (pd == null)
                        continue;

                    bool online = GetBool(pd, "Online");
                    bool active = GetBool(pd, "Active");
                    string curAddr = GetString(pd, "CurAddr");
                    string relay = GetString(pd, "Relay");
                    string peerRelay = GetString(pd, "PeerRelay");
                    long tx = GetLong(pd, "TxBytes");
                    long rx = GetLong(pd, "RxBytes");
                    DateTime lastSeen = GetDate(pd, "LastSeen");
                    DateTime lastHandshake = GetDate(pd, "LastHandshake");
                    bool anyTraffic = tx != 0 || rx != 0;
                    bool hasHandshake = lastHandshake.Year > 1;

                    PeerKind kind;
                    if (!online)
                        kind = PeerKind.Offline;
                    else if (!string.IsNullOrEmpty(curAddr))
                        kind = PeerKind.Direct;
                    else if (!string.IsNullOrEmpty(peerRelay))
                        kind = PeerKind.RelayPeer;
                    else if (!string.IsNullOrEmpty(relay) && (active || anyTraffic || hasHandshake))
                        kind = PeerKind.RelayDerp;
                    else
                        kind = PeerKind.Pending;

                    PeerInfo peer = new PeerInfo();
                    peer.Key = entry.Key;
                    peer.HostName = GetString(pd, "HostName");
                    peer.DNSName = GetString(pd, "DNSName");
                    peer.OS = GetString(pd, "OS");
                    peer.IP = FirstString(pd, "TailscaleIPs");
                    peer.Kind = kind;
                    peer.RelayRegion = relay;
                    peer.RelayAddress = peerRelay;
                    peer.Endpoint = curAddr;
                    peer.TxBytes = tx;
                    peer.RxBytes = rx;
                    peer.Online = online;
                    peer.Active = active;
                    peer.LastSeenUtc = lastSeen;
                    peer.LastHandshakeUtc = lastHandshake;
                    snapshot.Peers.Add(peer);
                }
            }

            snapshot.Recalculate();
            return snapshot;
        }

        private static Dictionary<string, object> GetDict(Dictionary<string, object> dict, string key)
        {
            object value;
            if (dict == null || !dict.TryGetValue(key, out value))
                return null;
            return value as Dictionary<string, object>;
        }

        private static string GetString(Dictionary<string, object> dict, string key)
        {
            object value;
            if (dict == null || !dict.TryGetValue(key, out value) || value == null)
                return "";
            return Convert.ToString(value, CultureInfo.InvariantCulture) ?? "";
        }

        private static bool GetBool(Dictionary<string, object> dict, string key)
        {
            object value;
            if (dict == null || !dict.TryGetValue(key, out value) || value == null)
                return false;
            if (value is bool)
                return (bool)value;
            bool parsed;
            return bool.TryParse(Convert.ToString(value, CultureInfo.InvariantCulture), out parsed) && parsed;
        }

        private static long GetLong(Dictionary<string, object> dict, string key)
        {
            object value;
            if (dict == null || !dict.TryGetValue(key, out value) || value == null)
                return 0;
            try
            {
                return Convert.ToInt64(value, CultureInfo.InvariantCulture);
            }
            catch
            {
                return 0;
            }
        }

        private static DateTime GetDate(Dictionary<string, object> dict, string key)
        {
            string value = GetString(dict, key);
            if (string.IsNullOrEmpty(value))
                return DateTime.MinValue;
            DateTime parsed;
            if (DateTime.TryParse(value, CultureInfo.InvariantCulture,
                DateTimeStyles.AssumeUniversal | DateTimeStyles.AdjustToUniversal, out parsed))
                return parsed;
            return DateTime.MinValue;
        }

        private static string FirstString(Dictionary<string, object> dict, string key)
        {
            object value;
            if (dict == null || !dict.TryGetValue(key, out value) || value == null)
                return "";
            object[] array = value as object[];
            if (array == null)
                return "";
            string fallback = "";
            foreach (object item in array)
            {
                string text = Convert.ToString(item, CultureInfo.InvariantCulture) ?? "";
                if (text.Length == 0)
                    continue;
                if (fallback.Length == 0)
                    fallback = text;
                if (text.IndexOf(':') < 0)
                    return text;
            }
            return fallback;
        }
    }
}
