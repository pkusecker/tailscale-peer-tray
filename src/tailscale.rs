use crate::model::{parse_status, TailscaleSnapshot};
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

const CLI_TIMEOUT_MS: u64 = 4000;

pub struct StatusFetcher {
    explicit_exe: Option<PathBuf>,
    status_file: Option<PathBuf>,
    resolved_exe: Mutex<Option<PathBuf>>,
}

impl StatusFetcher {
    pub fn new(explicit_exe: Option<String>, status_file: Option<PathBuf>) -> Self {
        let initial = explicit_exe.as_ref().filter(|s| !s.is_empty()).map(PathBuf::from);
        Self {
            explicit_exe: initial.clone(),
            status_file,
            resolved_exe: Mutex::new(initial),
        }
    }

    pub fn fetch(&self) -> TailscaleSnapshot {
        if let Some(path) = &self.status_file {
            return match fs::read(path) {
                Ok(bytes) => {
                    let text = strip_bom_lossy(&bytes);
                    match parse_status(&text) {
                        Ok(s) => s,
                        Err(e) => TailscaleSnapshot::error(&format!("读取状态文件失败：{}", e)),
                    }
                }
                Err(e) => TailscaleSnapshot::error(&format!("读取状态文件失败：{}", e)),
            };
        }
        self.fetch_from_cli()
    }

    fn fetch_from_cli(&self) -> TailscaleSnapshot {
        let exe = if self.explicit_exe.is_some() {
            self.explicit_exe.clone()
        } else {
            let mut guard = self.resolved_exe.lock().unwrap_or_else(|e| e.into_inner());
            let cached = guard.clone().filter(|p| p.exists());
            let found = cached.or_else(find_tailscale_exe);
            *guard = found.clone();
            found
        };

        let Some(exe) = exe.filter(|p| p.exists()) else {
            return TailscaleSnapshot::error("未找到 tailscale.exe，请确认 Tailscale 已安装");
        };

        run_tailscale_cli(&exe)
    }
}

pub fn find_tailscale_exe() -> Option<PathBuf> {
    if let Ok(env_path) = env::var("TAILSCALE_EXE") {
        if !env_path.is_empty() {
            let p = PathBuf::from(env_path);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    for root_var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(root) = env::var_os(root_var) {
            if !root.is_empty() {
                let candidate = PathBuf::from(root).join("Tailscale").join("tailscale.exe");
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    if let Ok(path_var) = env::var("PATH") {
        for raw in path_var.split(';') {
            let dir = raw.trim().trim_matches('"');
            if dir.is_empty() {
                continue;
            }
            let candidate = Path::new(dir).join("tailscale.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn run_tailscale_cli(exe: &Path) -> TailscaleSnapshot {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    let mut child = match Command::new(exe)
        .args(["status", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return TailscaleSnapshot::error(&format!("运行 tailscale 失败：{}", e)),
    };

    let stdout_rx = spawn_reader(child.stdout.take());
    let stderr_rx = spawn_reader(child.stderr.take());

    let start = Instant::now();
    let exit_status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if start.elapsed() >= Duration::from_millis(CLI_TIMEOUT_MS) {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                return TailscaleSnapshot::error(&format!("运行 tailscale 失败：{}", e));
            }
        }
    };

    let Some(status) = exit_status else {
        return TailscaleSnapshot::error("读取 Tailscale 状态超时");
    };

    let stdout_bytes = recv_reader(stdout_rx, 1500).unwrap_or_default();
    let stderr_bytes = recv_reader(stderr_rx, 1500).unwrap_or_default();
    let stdout_raw = String::from_utf8_lossy(&stdout_bytes);
    let stderr_raw = String::from_utf8_lossy(&stderr_bytes);
    let stdout = stdout_raw.trim().trim_start_matches('\u{FEFF}').trim();

    if stdout.starts_with('{') {
        return match parse_status(stdout) {
            Ok(s) => s,
            Err(e) => TailscaleSnapshot::error(&format!("无法解析 Tailscale 状态：{}", e)),
        };
    }

    let mut detail = first_line(&stderr_raw);
    if detail.is_empty() {
        detail = first_line(stdout);
    }
    if detail.is_empty() {
        detail = format!("tailscale 退出码 {}", status.code().unwrap_or(0));
    }
    TailscaleSnapshot::error(&detail)
}

fn spawn_reader<R: Read + Send + 'static>(reader: Option<R>) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut r) = reader {
            let _ = r.read_to_end(&mut buf);
        }
        let _ = tx.send(buf);
    });
    rx
}

fn recv_reader(rx: mpsc::Receiver<Vec<u8>>, timeout_ms: u64) -> Option<Vec<u8>> {
    rx.recv_timeout(Duration::from_millis(timeout_ms)).ok()
}

fn strip_bom_lossy(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    text.trim_start_matches('\u{FEFF}').to_string()
}

fn first_line(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let trimmed = text.trim().trim_start_matches('\u{FEFF}');
    let line = trimmed.split(['\r', '\n']).next().unwrap_or("").trim();
    if line.chars().count() > 160 {
        format!("{}…", line.chars().take(159).collect::<String>())
    } else {
        line.to_string()
    }
}
