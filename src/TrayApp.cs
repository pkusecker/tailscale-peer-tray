using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Reflection;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;
using Microsoft.Win32;

namespace TailscalePeerTray
{
    public sealed class TrayApp : IDisposable
    {
        private const string RunKeyPath = @"Software\Microsoft\Windows\CurrentVersion\Run";
        private const string RunValueName = "TailscalePeerTray";
        private const string SettingsKeyPath = @"Software\TailscalePeerTray";
        private const string NotificationsValueName = "Notifications";
        private const string AdminConsoleUrl = "https://login.tailscale.com/admin/machines";

        private readonly StatusFetcher fetcher;
        private readonly int pollIntervalMs;
        private readonly bool allowAutoStart;
        private string menuDumpPath;
        private readonly ApplicationContext context;
        private readonly Control uiInvoker;
        private readonly SynchronizationContext syncContext;
        private readonly NotifyIcon notifyIcon;
        private readonly ContextMenuStrip menu;
        private readonly System.Windows.Forms.Timer pollTimer;
        private readonly Font headerFont;
        private readonly Dictionary<TrayState, Icon> stateIcons;
        private readonly Dictionary<PeerKind, Bitmap> dotBitmaps;
        private bool notificationsEnabled;
        private bool fetching;
        private bool exiting;
        private bool disposed;
        private TailscaleSnapshot snapshot;
        private Dictionary<string, PeerWatchState> previousStates;
        private bool baselineValid;
        private DateTime lastSuccessUtc;

        public TrayApp(StatusFetcher fetcher, int pollIntervalMs, bool allowAutoStart)
            : this(fetcher, pollIntervalMs, allowAutoStart, null)
        {
        }

        public TrayApp(StatusFetcher fetcher, int pollIntervalMs, bool allowAutoStart, string menuDumpPath)
        {
            this.fetcher = fetcher;
            this.pollIntervalMs = Math.Max(500, pollIntervalMs);
            this.allowAutoStart = allowAutoStart;
            this.menuDumpPath = menuDumpPath;
            this.context = new ApplicationContext();

            this.uiInvoker = new Control();
            IntPtr unused = this.uiInvoker.Handle;
            this.syncContext = SynchronizationContext.Current ?? new WindowsFormsSynchronizationContext();

            this.notificationsEnabled = LoadNotificationsSetting();
            this.headerFont = new Font(SystemFonts.MenuFont, FontStyle.Bold);
            this.stateIcons = IconFactory.CreateStateIcons(SystemInformation.SmallIconSize);
            this.dotBitmaps = new Dictionary<PeerKind, Bitmap>();
            PeerKind[] dotKinds = new PeerKind[]
            {
                PeerKind.Direct, PeerKind.RelayDerp, PeerKind.RelayPeer, PeerKind.Pending, PeerKind.Offline
            };
            foreach (PeerKind kind in dotKinds)
                this.dotBitmaps[kind] = IconFactory.CreateDotBitmap(kind);

            this.menu = new ContextMenuStrip();
            this.menu.ShowImageMargin = true;
            this.menu.ShowCheckMargin = true;
            this.menu.ShowItemToolTips = true;
            this.menu.Opening += OnMenuOpening;

            this.notifyIcon = new NotifyIcon();
            this.notifyIcon.Icon = this.stateIcons[TrayState.NoOnlinePeers];
            this.notifyIcon.Text = "Tailscale: 正在读取状态…";
            this.notifyIcon.ContextMenuStrip = this.menu;
            this.notifyIcon.Visible = true;
            this.notifyIcon.MouseClick += OnNotifyIconMouseClick;

            this.pollTimer = new System.Windows.Forms.Timer();
            this.pollTimer.Interval = this.pollIntervalMs;
            this.pollTimer.Tick += delegate { BeginRefresh(); };
            this.pollTimer.Start();

            BeginRefresh();
        }

        public void Run()
        {
            Application.Run(context);
        }

        private void DumpMenuBitmap(string path)
        {
            menu.CreateControl();
            menu.PerformLayout();
            Size preferred = menu.GetPreferredSize(Size.Empty);
            menu.Size = preferred;
            menu.PerformLayout();
            string directory = Path.GetDirectoryName(Path.GetFullPath(path));
            if (!string.IsNullOrEmpty(directory))
                Directory.CreateDirectory(directory);
            using (Bitmap bitmap = new Bitmap(Math.Max(1, preferred.Width), Math.Max(1, preferred.Height)))
            {
                menu.DrawToBitmap(bitmap, new Rectangle(0, 0, bitmap.Width, bitmap.Height));
                bitmap.Save(path, System.Drawing.Imaging.ImageFormat.Png);
            }
        }

        private void OnNotifyIconMouseClick(object sender, MouseEventArgs e)
        {
            if (e.Button == MouseButtons.Left)
                ShowTrayMenu();
        }

        private void ShowTrayMenu()
        {
            if (menu.Visible)
                return;
            try
            {
                MethodInfo showContextMenu = typeof(NotifyIcon).GetMethod(
                    "ShowContextMenu", BindingFlags.Instance | BindingFlags.NonPublic);
                if (showContextMenu != null)
                {
                    showContextMenu.Invoke(notifyIcon, null);
                    return;
                }
            }
            catch
            {
            }
            menu.Show(Cursor.Position);
        }

        private void OnMenuOpening(object sender, CancelEventArgs e)
        {
            try
            {
                BuildMenu();
            }
            catch (Exception ex)
            {
                try
                {
                    ClearMenuItems();
                    ToolStripMenuItem failed = new ToolStripMenuItem("菜单生成失败：" + ex.Message);
                    failed.Enabled = false;
                    menu.Items.Add(failed);
                    ToolStripMenuItem exitItem = new ToolStripMenuItem("退出");
                    exitItem.Click += delegate { ExitApp(); };
                    menu.Items.Add(exitItem);
                }
                catch
                {
                }
            }
        }

        private void BeginRefresh()
        {
            if (fetching || exiting || disposed)
                return;
            fetching = true;
            StatusFetcher localFetcher = fetcher;
            SynchronizationContext localContext = syncContext;

            try
            {
                Task.Factory.StartNew(delegate
                {
                    TailscaleSnapshot result;
                    try
                    {
                        result = localFetcher.Fetch();
                    }
                    catch (Exception ex)
                    {
                        result = TailscaleSnapshot.Error("刷新失败：" + ex.Message);
                    }
                    try
                    {
                        localContext.Post(delegate
                        {
                            if (exiting || disposed)
                                return;
                            try
                            {
                                ApplySnapshot(result);
                            }
                            catch
                            {
                            }
                            finally
                            {
                                fetching = false;
                            }
                        }, null);
                    }
                    catch
                    {
                        fetching = false;
                    }
                }, CancellationToken.None, TaskCreationOptions.None, TaskScheduler.Default);
            }
            catch
            {
                fetching = false;
            }
        }

        private void ApplySnapshot(TailscaleSnapshot next)
        {
            if (next == null)
                next = TailscaleSnapshot.Error("未获取到状态");

            DateTime now = DateTime.UtcNow;
            double maxGapSeconds = Math.Max(30.0, (pollIntervalMs / 1000.0) * 4.0);
            bool canCompare = baselineValid
                && next.Backend == BackendKind.Running
                && (now - lastSuccessUtc).TotalSeconds <= maxGapSeconds;
            List<PeerTransition> transitions = new List<PeerTransition>();

            if (next.Backend == BackendKind.Running)
            {
                if (canCompare && notificationsEnabled && previousStates != null)
                    transitions = TransitionAnalyzer.Compare(previousStates, next.Peers);
                previousStates = TransitionAnalyzer.Capture(next.Peers);
                baselineValid = true;
                lastSuccessUtc = now;
            }
            else
            {
                baselineValid = false;
                previousStates = null;
                lastSuccessUtc = DateTime.MinValue;
            }

            snapshot = next;
            UpdateTrayVisuals();

            if (!string.IsNullOrEmpty(menuDumpPath))
            {
                string dumpPath = menuDumpPath;
                menuDumpPath = null;
                try
                {
                    BuildMenu();
                    DumpMenuBitmap(dumpPath);
                }
                catch
                {
                }
                ExitApp();
                return;
            }

            if (notificationsEnabled && transitions.Count > 0)
            {
                if (transitions.Count == 1)
                {
                    PeerTransition t = transitions[0];
                    ShowBalloon(t.Title, t.Message, t.Warning ? ToolTipIcon.Warning : ToolTipIcon.Info);
                }
                else
                {
                    bool warning = false;
                    List<string> lines = new List<string>();
                    foreach (PeerTransition t in transitions)
                    {
                        if (t.Warning)
                            warning = true;
                        if (lines.Count < 3)
                            lines.Add(t.Message);
                    }
                    if (transitions.Count > lines.Count)
                        lines.Add("另有 " + (transitions.Count - lines.Count) + " 条变化");
                    ShowBalloon(transitions.Count + " 条连接发生变化",
                        string.Join("\n", lines.ToArray()),
                        warning ? ToolTipIcon.Warning : ToolTipIcon.Info);
                }
            }
        }

        private void UpdateTrayVisuals()
        {
            TailscaleSnapshot snap = snapshot;
            if (snap == null)
                return;

            Icon icon;
            if (stateIcons.TryGetValue(snap.State, out icon))
                notifyIcon.Icon = icon;

            string text = snap.BuildTooltip();
            if (string.IsNullOrEmpty(text))
                text = "Tailscale";
            if (text.Length > 63)
                text = text.Substring(0, 63);
            notifyIcon.Text = text;
        }

        private void ClearMenuItems()
        {
            while (menu.Items.Count > 0)
            {
                ToolStripItem item = menu.Items[0];
                menu.Items.RemoveAt(0);
                DisposeMenuItem(item);
            }
        }

        private static void DisposeMenuItem(ToolStripItem item)
        {
            if (item == null)
                return;
            ToolStripMenuItem menuItem = item as ToolStripMenuItem;
            if (menuItem != null)
            {
                while (menuItem.DropDownItems.Count > 0)
                {
                    ToolStripItem child = menuItem.DropDownItems[0];
                    menuItem.DropDownItems.RemoveAt(0);
                    DisposeMenuItem(child);
                }
            }
            Image image = item.Image;
            if (image != null)
            {
                item.Image = null;
                image.Dispose();
            }
            item.Dispose();
        }

        private Bitmap CloneDot(PeerKind kind)
        {
            Bitmap source;
            if (dotBitmaps.TryGetValue(kind, out source))
                return new Bitmap(source);
            return null;
        }

        private void BuildMenu()
        {
            ClearMenuItems();
            TailscaleSnapshot snap = snapshot;

            string headerText;
            if (snap == null)
                headerText = "Tailscale · 正在读取状态…";
            else if (snap.Backend == BackendKind.Error)
                headerText = "Tailscale · 状态不可用";
            else if (snap.Backend == BackendKind.Inactive)
                headerText = "Tailscale · " + snap.BackendLabel;
            else
                headerText = "Tailscale · 已连接";

            ToolStripMenuItem header = new ToolStripMenuItem(headerText);
            header.Font = headerFont;
            header.Enabled = false;
            menu.Items.Add(header);

            if (snap == null)
            {
                ToolStripMenuItem loading = new ToolStripMenuItem("正在读取…");
                loading.Enabled = false;
                menu.Items.Add(loading);
            }
            else if (snap.Backend == BackendKind.Error)
            {
                ToolStripMenuItem errorItem = new ToolStripMenuItem(TrimForMenu(snap.ErrorMessage, 50));
                errorItem.Enabled = false;
                errorItem.ToolTipText = snap.ErrorMessage;
                menu.Items.Add(errorItem);
            }
            else
            {
                ToolStripMenuItem summary = new ToolStripMenuItem(snap.MenuSummary);
                summary.Enabled = false;
                menu.Items.Add(summary);
                if (!string.IsNullOrEmpty(snap.SelfIP))
                {
                    string selfName = string.IsNullOrEmpty(snap.SelfName) ? "本机" : snap.SelfName;
                    ToolStripMenuItem selfItem = new ToolStripMenuItem(string.Format("本机：{0} · {1}", selfName, snap.SelfIP));
                    selfItem.Enabled = false;
                    string selfTip = "本机 Tailscale 名称：" + selfName + "\n本机 Tailscale IP：" + snap.SelfIP;
                    if (!string.IsNullOrEmpty(snap.TailnetName))
                        selfTip += "\nTailnet：" + snap.TailnetName;
                    selfItem.ToolTipText = selfTip;
                    menu.Items.Add(selfItem);
                }
            }

            menu.Items.Add(new ToolStripSeparator());

            if (snap != null && snap.Backend == BackendKind.Running)
            {
                List<PeerInfo> online = snap.GetOrderedPeers(false);
                if (online.Count == 0)
                {
                    ToolStripMenuItem none = new ToolStripMenuItem("没有在线设备");
                    none.Enabled = false;
                    menu.Items.Add(none);
                }
                else
                {
                    foreach (PeerInfo peer in online)
                    {
                        PeerInfo localPeer = peer;
                        ToolStripMenuItem item = new ToolStripMenuItem(
                            string.Format("{0}  ·  {1}", localPeer.DisplayName, localPeer.KindLabel));
                        item.Image = CloneDot(localPeer.Kind);
                        item.ToolTipText = localPeer.BuildMenuTooltip();
                        item.Click += delegate { CopyPeerIP(localPeer); };
                        menu.Items.Add(item);
                    }
                }

                List<PeerInfo> offline = new List<PeerInfo>();
                if (snap.Peers != null)
                {
                    foreach (PeerInfo p in snap.Peers)
                    {
                        if (!p.Online)
                            offline.Add(p);
                    }
                }
                if (offline.Count > 0)
                {
                    offline.Sort(delegate(PeerInfo a, PeerInfo b)
                    {
                        return string.Compare(a.DisplayName, b.DisplayName, StringComparison.OrdinalIgnoreCase);
                    });
                    ToolStripMenuItem offlineRoot = new ToolStripMenuItem(string.Format("离线设备 ({0})", offline.Count));
                    offlineRoot.Image = CloneDot(PeerKind.Offline);
                    offlineRoot.ToolTipText = "展开查看离线设备；点击设备可复制其 Tailscale IP";
                    foreach (PeerInfo p in offline)
                    {
                        PeerInfo localPeer = p;
                        string label = string.Format("{0}  ·  离线", localPeer.DisplayName);
                        string relative = PeerInfo.FormatRelativeTime(localPeer.LastSeenUtc);
                        if (relative.Length > 0)
                            label += "（" + relative + "）";
                        ToolStripMenuItem sub = new ToolStripMenuItem(label);
                        sub.Image = CloneDot(PeerKind.Offline);
                        sub.ToolTipText = localPeer.BuildMenuTooltip();
                        sub.Click += delegate { CopyPeerIP(localPeer); };
                        offlineRoot.DropDownItems.Add(sub);
                    }
                    menu.Items.Add(offlineRoot);
                }
                menu.Items.Add(new ToolStripSeparator());
            }
            else if (snap != null && snap.Backend == BackendKind.Error)
            {
                ToolStripMenuItem hint = new ToolStripMenuItem("请确认 Tailscale 已安装并正在运行");
                hint.Enabled = false;
                menu.Items.Add(hint);
                menu.Items.Add(new ToolStripSeparator());
            }

            ToolStripMenuItem refresh = new ToolStripMenuItem("立即刷新");
            refresh.Click += delegate { BeginRefresh(); };
            menu.Items.Add(refresh);

            if (snap != null && !string.IsNullOrEmpty(snap.SelfIP))
            {
                string selfIP = snap.SelfIP;
                ToolStripMenuItem copySelf = new ToolStripMenuItem("复制本机 IP（" + selfIP + "）");
                copySelf.Click += delegate { CopyText(selfIP, "已复制本机 Tailscale IP：" + selfIP); };
                menu.Items.Add(copySelf);
            }

            ToolStripMenuItem admin = new ToolStripMenuItem("打开 Tailscale 管理台");
            admin.Click += delegate { OpenAdminConsole(); };
            menu.Items.Add(admin);

            menu.Items.Add(new ToolStripSeparator());

            if (allowAutoStart)
            {
                ToolStripMenuItem startup = new ToolStripMenuItem("开机自动启动");
                startup.Checked = IsAutoStartEnabled();
                startup.ToolTipText = "登录 Windows 后自动启动此托盘程序";
                startup.Click += delegate { ToggleAutoStart(startup); };
                menu.Items.Add(startup);
            }

            ToolStripMenuItem notifyItem = new ToolStripMenuItem("连接变化通知");
            notifyItem.Checked = notificationsEnabled;
            notifyItem.ToolTipText = "在线设备在直连与中转之间切换时弹出气泡提醒";
            notifyItem.Click += delegate { ToggleNotifications(notifyItem); };
            menu.Items.Add(notifyItem);

            menu.Items.Add(new ToolStripSeparator());

            ToolStripMenuItem exitItem = new ToolStripMenuItem("退出");
            exitItem.Click += delegate { ExitApp(); };
            menu.Items.Add(exitItem);
        }

        private static string TrimForMenu(string text, int maxLength)
        {
            if (string.IsNullOrEmpty(text))
                return "";
            string oneLine = text.Replace("\r", " ").Replace("\n", " ").Trim();
            if (oneLine.Length <= maxLength)
                return oneLine;
            return oneLine.Substring(0, maxLength - 1) + "…";
        }

        private void CopyPeerIP(PeerInfo peer)
        {
            if (peer == null || string.IsNullOrEmpty(peer.IP))
            {
                ShowBalloon("无法复制", "该设备没有可用的 Tailscale IP", ToolTipIcon.Warning);
                return;
            }
            CopyText(peer.IP, "已复制 " + peer.DisplayName + " 的 Tailscale IP：" + peer.IP);
        }

        private void CopyText(string text, string successMessage)
        {
            try
            {
                Clipboard.SetDataObject(text, true, 3, 80);
                ShowBalloon("已复制", successMessage, ToolTipIcon.Info);
            }
            catch (Exception ex)
            {
                ShowBalloon("复制失败", ex.Message, ToolTipIcon.Error);
            }
        }

        private void OpenAdminConsole()
        {
            try
            {
                ProcessStartInfo info = new ProcessStartInfo(AdminConsoleUrl);
                info.UseShellExecute = true;
                Process.Start(info);
            }
            catch (Exception ex)
            {
                ShowBalloon("无法打开浏览器", ex.Message, ToolTipIcon.Error);
            }
        }

        private void ToggleAutoStart(ToolStripMenuItem item)
        {
            bool target = !item.Checked;
            try
            {
                SetAutoStart(target);
                item.Checked = target;
                ShowBalloon("开机自启", target ? "已开启开机自动启动" : "已关闭开机自动启动", ToolTipIcon.Info);
            }
            catch (Exception ex)
            {
                ShowBalloon("开机自启设置失败", ex.Message, ToolTipIcon.Error);
            }
        }

        private void ToggleNotifications(ToolStripMenuItem item)
        {
            bool target = !item.Checked;
            notificationsEnabled = target;
            item.Checked = target;
            try
            {
                SaveNotificationsSetting(target);
            }
            catch
            {
            }
        }

        private void ShowBalloon(string title, string text, ToolTipIcon icon)
        {
            if (exiting || disposed || notifyIcon == null || !notifyIcon.Visible)
                return;
            try
            {
                notifyIcon.ShowBalloonTip(4000, title, text ?? "", icon);
            }
            catch
            {
            }
        }

        private void ExitApp()
        {
            if (exiting)
                return;
            exiting = true;
            try { pollTimer.Stop(); } catch { }
            try { menu.Close(); } catch { }
            try { notifyIcon.Visible = false; } catch { }
            try { context.ExitThread(); } catch { }
        }

        private static bool LoadNotificationsSetting()
        {
            try
            {
                using (RegistryKey key = Registry.CurrentUser.OpenSubKey(SettingsKeyPath, false))
                {
                    if (key == null)
                        return true;
                    object value = key.GetValue(NotificationsValueName);
                    if (value is int)
                        return (int)value != 0;
                    if (value is long)
                        return (long)value != 0;
                    return true;
                }
            }
            catch
            {
                return true;
            }
        }

        private static void SaveNotificationsSetting(bool enabled)
        {
            using (RegistryKey key = Registry.CurrentUser.CreateSubKey(SettingsKeyPath))
            {
                if (key != null)
                    key.SetValue(NotificationsValueName, enabled ? 1 : 0, RegistryValueKind.DWord);
            }
        }

        private static string CurrentExeCommand()
        {
            return "\"" + Application.ExecutablePath + "\"";
        }

        private static bool IsAutoStartEnabled()
        {
            try
            {
                using (RegistryKey key = Registry.CurrentUser.OpenSubKey(RunKeyPath, false))
                {
                    if (key == null)
                        return false;
                    string value = key.GetValue(RunValueName) as string;
                    if (string.IsNullOrEmpty(value))
                        return false;
                    return string.Equals(value.Trim(), CurrentExeCommand(), StringComparison.OrdinalIgnoreCase);
                }
            }
            catch
            {
                return false;
            }
        }

        private static void SetAutoStart(bool enabled)
        {
            using (RegistryKey key = Registry.CurrentUser.OpenSubKey(RunKeyPath, true))
            {
                if (key == null)
                    throw new InvalidOperationException("无法打开当前用户的开机启动注册表项");
                if (enabled)
                    key.SetValue(RunValueName, CurrentExeCommand(), RegistryValueKind.String);
                else if (key.GetValue(RunValueName) != null)
                    key.DeleteValue(RunValueName, false);
            }
        }

        public void Dispose()
        {
            if (disposed)
                return;
            disposed = true;
            exiting = true;
            try { pollTimer.Stop(); } catch { }
            try { pollTimer.Dispose(); } catch { }
            try { notifyIcon.Visible = false; } catch { }
            try { menu.Close(); } catch { }
            try { ClearMenuItems(); } catch { }
            try { notifyIcon.Dispose(); } catch { }
            try { menu.Dispose(); } catch { }
            try { headerFont.Dispose(); } catch { }
            try { uiInvoker.Dispose(); } catch { }
            if (stateIcons != null)
            {
                foreach (Icon icon in stateIcons.Values)
                {
                    try { icon.Dispose(); } catch { }
                }
            }
            if (dotBitmaps != null)
            {
                foreach (Bitmap bitmap in dotBitmaps.Values)
                {
                    try { bitmap.Dispose(); } catch { }
                }
            }
        }
    }
}
