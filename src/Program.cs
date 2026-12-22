using System;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;

[assembly: AssemblyTitle("Tailscale 托盘状态")]
[assembly: AssemblyDescription("在任务栏托盘显示 Tailscale 连接是直连 (P2P) 还是中转")]
[assembly: AssemblyProduct("TailscalePeerTray")]
[assembly: AssemblyVersion("1.0.0.0")]
[assembly: AssemblyFileVersion("1.0.0.0")]

namespace TailscalePeerTray
{
    internal sealed class LaunchOptions
    {
        public string StatusFile;
        public string TailscaleExe;
        public int IntervalMs = 2000;
        public bool ShowHelp;
        public string MenuDumpPath;
        public bool IsTestMode
        {
            get { return !string.IsNullOrEmpty(StatusFile); }
        }
    }

    internal static class Program
    {
        private const string MutexName = "Local\\TailscalePeerTray.SingleInstance";

        [DllImport("user32.dll")]
        private static extern bool SetProcessDPIAware();

        [STAThread]
        private static int Main(string[] args)
        {
            LaunchOptions options;
            string parseError;
            if (!TryParseArgs(args, out options, out parseError))
            {
                MessageBox.Show(parseError + "\n\n" + UsageText(), "Tailscale 托盘状态",
                    MessageBoxButtons.OK, MessageBoxIcon.Warning);
                return 2;
            }
            if (options.ShowHelp)
            {
                MessageBox.Show(UsageText(), "Tailscale 托盘状态",
                    MessageBoxButtons.OK, MessageBoxIcon.Information);
                return 0;
            }

            try { SetProcessDPIAware(); } catch { }
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            Application.SetUnhandledExceptionMode(UnhandledExceptionMode.CatchException);
            Application.ThreadException += delegate(object sender, ThreadExceptionEventArgs e)
            {
                MessageBox.Show("发生未处理的错误：\n" + e.Exception.Message, "Tailscale 托盘状态",
                    MessageBoxButtons.OK, MessageBoxIcon.Error);
            };

            string resolvedStatusFile = null;
            if (!string.IsNullOrEmpty(options.StatusFile))
            {
                try
                {
                    resolvedStatusFile = Path.GetFullPath(options.StatusFile);
                }
                catch
                {
                    resolvedStatusFile = options.StatusFile;
                }
            }

            bool dumpOnly = !string.IsNullOrEmpty(options.MenuDumpPath);
            bool allowAutoStart = dumpOnly || !options.IsTestMode;
            StatusFetcher fetcher = new StatusFetcher(options.TailscaleExe, resolvedStatusFile);

            if (options.IsTestMode || dumpOnly)
            {
                using (TrayApp testApp = new TrayApp(fetcher, options.IntervalMs, allowAutoStart, options.MenuDumpPath))
                {
                    testApp.Run();
                }
                return 0;
            }

            bool createdNew;
            using (Mutex mutex = new Mutex(true, MutexName, out createdNew))
            {
                if (!createdNew)
                {
                    MessageBox.Show(
                        "Tailscale 托盘状态已经在运行。\n\n请查看任务栏右下角的通知区域（图标可能在 ^ 折叠区里）。",
                        "Tailscale 托盘状态", MessageBoxButtons.OK, MessageBoxIcon.Information);
                    return 0;
                }

                using (TrayApp app = new TrayApp(fetcher, options.IntervalMs, allowAutoStart))
                {
                    app.Run();
                }
                try { mutex.ReleaseMutex(); } catch { }
            }
            return 0;
        }

        private static bool TryParseArgs(string[] args, out LaunchOptions options, out string error)
        {
            options = new LaunchOptions();
            error = "";
            if (args == null)
                return true;

            for (int i = 0; i < args.Length; i++)
            {
                string arg = args[i] ?? "";
                if (arg == "--help" || arg == "-h" || arg == "/?")
                {
                    options.ShowHelp = true;
                }
                else if (arg == "--status-file")
                {
                    if (i + 1 >= args.Length)
                    {
                        error = "--status-file 需要一个 JSON 文件路径";
                        return false;
                    }
                    options.StatusFile = args[++i];
                }
                else if (arg == "--tailscale")
                {
                    if (i + 1 >= args.Length)
                    {
                        error = "--tailscale 需要一个 tailscale.exe 路径";
                        return false;
                    }
                    options.TailscaleExe = args[++i];
                }
                else if (arg == "--dump-menu")
                {
                    if (i + 1 >= args.Length)
                    {
                        error = "--dump-menu 需要一个 PNG 输出路径";
                        return false;
                    }
                    options.MenuDumpPath = args[++i];
                }
                else if (arg == "--interval")
                {
                    if (i + 1 >= args.Length)
                    {
                        error = "--interval 需要毫秒数";
                        return false;
                    }
                    int interval;
                    if (!int.TryParse(args[++i], out interval))
                    {
                        error = "--interval 必须是整数（毫秒）";
                        return false;
                    }
                    if (interval < 500)
                        interval = 500;
                    if (interval > 60000)
                        interval = 60000;
                    options.IntervalMs = interval;
                }
                else
                {
                    error = "未知参数：" + arg;
                    return false;
                }
            }
            return true;
        }

        private static string UsageText()
        {
            return "用法：TailscalePeerTray.exe [选项]\n\n"
                + "  --interval <毫秒>      状态刷新间隔（默认 2000，最小 500）\n"
                + "  --tailscale <路径>     指定 tailscale.exe（默认自动查找）\n"
                + "  --status-file <路径>   读取指定的状态 JSON 文件（预览/测试用，不启用开机自启）\n"
                + "  --dump-menu <PNG路径>  把菜单离屏渲染为 PNG 后退出（测试用；可配合 --status-file）\n"
                + "  --help                 显示此帮助\n\n"
                + "运行后左键或右键点击托盘图标查看各设备的直连/中转状态。";
        }
    }
}
