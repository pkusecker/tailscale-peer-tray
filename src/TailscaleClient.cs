using System;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Threading.Tasks;

namespace TailscalePeerTray
{
    public sealed class StatusFetcher
    {
        private const int CliTimeoutMs = 4000;
        private readonly string explicitExePath;
        private readonly string statusFile;
        private string resolvedExePath;

        public StatusFetcher(string explicitExePath, string statusFile)
        {
            this.explicitExePath = explicitExePath;
            this.statusFile = statusFile;
            this.resolvedExePath = explicitExePath;
        }

        public static string FindTailscaleExe()
        {
            string env = Environment.GetEnvironmentVariable("TAILSCALE_EXE");
            if (!string.IsNullOrEmpty(env) && File.Exists(env))
                return env;

            string[] roots = new string[]
            {
                Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),
                Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86),
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData)
            };
            foreach (string root in roots)
            {
                if (string.IsNullOrEmpty(root))
                    continue;
                string candidate = Path.Combine(Path.Combine(root, "Tailscale"), "tailscale.exe");
                if (File.Exists(candidate))
                    return candidate;
            }

            string pathEnv = Environment.GetEnvironmentVariable("PATH") ?? "";
            foreach (string rawDir in pathEnv.Split(';'))
            {
                string dir = rawDir.Trim().Trim('"');
                if (dir.Length == 0)
                    continue;
                try
                {
                    string candidate = Path.Combine(dir, "tailscale.exe");
                    if (File.Exists(candidate))
                        return candidate;
                }
                catch
                {
                }
            }
            return null;
        }

        public TailscaleSnapshot Fetch()
        {
            if (!string.IsNullOrEmpty(statusFile))
            {
                try
                {
                    string json = File.ReadAllText(statusFile, Encoding.UTF8);
                    return StatusParser.Parse(json);
                }
                catch (Exception ex)
                {
                    return TailscaleSnapshot.Error("读取状态文件失败：" + ex.Message);
                }
            }
            return FetchFromCli();
        }

        private TailscaleSnapshot FetchFromCli()
        {
            if (string.IsNullOrEmpty(explicitExePath))
            {
                if (string.IsNullOrEmpty(resolvedExePath) || !File.Exists(resolvedExePath))
                    resolvedExePath = FindTailscaleExe();
            }
            if (string.IsNullOrEmpty(resolvedExePath) || !File.Exists(resolvedExePath))
                return TailscaleSnapshot.Error("未找到 tailscale.exe，请确认 Tailscale 已安装");

            ProcessStartInfo startInfo = new ProcessStartInfo();
            startInfo.FileName = resolvedExePath;
            startInfo.Arguments = "status --json";
            startInfo.UseShellExecute = false;
            startInfo.CreateNoWindow = true;
            startInfo.WindowStyle = ProcessWindowStyle.Hidden;
            startInfo.RedirectStandardOutput = true;
            startInfo.RedirectStandardError = true;
            startInfo.StandardOutputEncoding = Encoding.UTF8;
            startInfo.StandardErrorEncoding = Encoding.UTF8;

            try
            {
                using (Process process = new Process())
                {
                    process.StartInfo = startInfo;
                    process.Start();
                    Task<string> stdoutTask = process.StandardOutput.ReadToEndAsync();
                    Task<string> stderrTask = process.StandardError.ReadToEndAsync();

                    bool exited = process.WaitForExit(CliTimeoutMs);
                    if (!exited)
                    {
                        try { process.Kill(); } catch { }
                        try { process.WaitForExit(1000); } catch { }
                        return TailscaleSnapshot.Error("读取 Tailscale 状态超时");
                    }

                    string stdout = SafeRead(stdoutTask);
                    string stderr = SafeRead(stderrTask);
                    int exitCode = 0;
                    try { exitCode = process.ExitCode; } catch { }
                    stdout = (stdout ?? "").Trim().TrimStart('\uFEFF');

                    if (stdout.StartsWith("{", StringComparison.Ordinal))
                    {
                        try
                        {
                            return StatusParser.Parse(stdout);
                        }
                        catch (Exception ex)
                        {
                            return TailscaleSnapshot.Error("无法解析 Tailscale 状态：" + ex.Message);
                        }
                    }

                    string detail = FirstLine(stderr);
                    if (detail.Length == 0)
                        detail = FirstLine(stdout);
                    if (detail.Length == 0)
                        detail = "tailscale 退出码 " + exitCode;
                    return TailscaleSnapshot.Error(detail);
                }
            }
            catch (Exception ex)
            {
                return TailscaleSnapshot.Error("运行 tailscale 失败：" + ex.Message);
            }
        }

        private static string SafeRead(Task<string> task)
        {
            try
            {
                if (task != null && task.Wait(1500) && task.Status == TaskStatus.RanToCompletion)
                    return task.Result ?? "";
            }
            catch
            {
            }
            return "";
        }

        private static string FirstLine(string text)
        {
            if (string.IsNullOrEmpty(text))
                return "";
            string trimmed = text.Trim().TrimStart('\uFEFF');
            int newline = trimmed.IndexOfAny(new char[] { '\r', '\n' });
            string line = newline >= 0 ? trimmed.Substring(0, newline) : trimmed;
            line = line.Trim();
            if (line.Length > 160)
                line = line.Substring(0, 159) + "…";
            return line;
        }
    }
}
