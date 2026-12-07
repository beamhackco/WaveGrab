//! Small helpers shared by every module: paths, processes, HTTP, formatting.

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

pub const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36";

/// Where settings, the library list and downloaded tools live.
///
/// `WAVEGRAB_HOME` wins; otherwise the folder of the exe when it is writable
/// (portable install), otherwise `%LOCALAPPDATA%\WaveGrab`.
pub fn app_home() -> PathBuf {
    static HOME: OnceLock<PathBuf> = OnceLock::new();
    HOME.get_or_init(|| {
        if let Some(h) = std::env::var_os("WAVEGRAB_HOME") {
            let p = PathBuf::from(h);
            let _ = fs::create_dir_all(&p);
            return p;
        }
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent() {
                let in_build_dir = dir.components().any(|c| c.as_os_str() == "target");
                if !in_build_dir && dir_writable(dir) {
                    return dir.to_path_buf();
                }
            }
        let p = dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("WaveGrab");
        let _ = fs::create_dir_all(&p);
        p
    })
    .clone()
}

pub fn dir_writable(dir: &Path) -> bool {
    let probe = dir.join(".wavegrab-write-test");
    match fs::write(&probe, b"ok") {
        Ok(()) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// A `Command` that never flashes a console window and makes Python tools speak UTF-8.
pub fn hidden_command(program: impl AsRef<OsStr>) -> Command {
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c.env("PYTHONIOENCODING", "utf-8").env("PYTHONUTF8", "1");
    c
}

/// Kill a process and everything it started (yt-dlp.exe is a launcher that spawns Python).
pub fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        let _ = hidden_command("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
    }
}

/// Run a command, feeding each stdout line to `on_line`. Stops the process tree when
/// `cancel` is set. On failure returns the most useful stderr lines.
pub fn run_streaming(
    mut cmd: Command,
    cancel: &Arc<AtomicBool>,
    mut on_line: impl FnMut(&str),
) -> Result<(), String> {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("could not start {:?}: {e}", cmd.get_program()))?;
    let pid = child.id();
    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");

    let tail: Arc<Mutex<VecDeque<String>>> = Arc::new(Mutex::new(VecDeque::new()));
    let tail_w = tail.clone();
    let err_thread = thread::spawn(move || {
        let mut r = BufReader::new(stderr);
        let mut buf = Vec::new();
        while r.read_until(b'\n', &mut buf).map(|n| n > 0).unwrap_or(false) {
            let line = String::from_utf8_lossy(&buf).trim_end().to_string();
            buf.clear();
            if line.is_empty() {
                continue;
            }
            let mut t = tail_w.lock().unwrap();
            t.push_back(line);
            if t.len() > 40 {
                t.pop_front();
            }
        }
    });

    let finished = Arc::new(AtomicBool::new(false));
    let watcher = {
        let finished = finished.clone();
        let cancel = cancel.clone();
        thread::spawn(move || {
            while !finished.load(Ordering::Relaxed) {
                if cancel.load(Ordering::Relaxed) {
                    kill_tree(pid);
                    break;
                }
                thread::sleep(Duration::from_millis(150));
            }
        })
    };

    let mut r = BufReader::new(stdout);
    let mut buf = Vec::new();
    while r.read_until(b'\n', &mut buf).map(|n| n > 0).unwrap_or(false) {
        let line = String::from_utf8_lossy(&buf);
        on_line(line.trim_end_matches(['\r', '\n']));
        buf.clear();
    }
    let status = child.wait();
    finished.store(true, Ordering::Relaxed);
    let _ = watcher.join();
    let _ = err_thread.join();

    if cancel.load(Ordering::Relaxed) {
        return Err("Canceled".into());
    }
    match status {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(summarize_stderr(&tail.lock().unwrap(), s.code())),
        Err(e) => Err(e.to_string()),
    }
}

fn summarize_stderr(lines: &VecDeque<String>, code: Option<i32>) -> String {
    let errors: Vec<&String> = lines.iter().filter(|l| l.contains("ERROR")).collect();
    let picked: Vec<&String> = if errors.is_empty() {
        lines.iter().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect()
    } else {
        errors.into_iter().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect()
    };
    let text = picked.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n");
    if text.is_empty() {
        format!("process exited with code {}", code.unwrap_or(-1))
    } else {
        text
    }
}

/// Run a command to completion and return stdout (lossy UTF-8).
pub fn run_capture(mut cmd: Command) -> Option<String> {
    let out = cmd.stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn find_on_path(exe: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(exe))
        .find(|p| p.is_file())
}

pub fn http() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    ureq::Agent::config_builder()
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .user_agent(USER_AGENT)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(40)))
        .build()
        .into()
}

pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Make a string safe as a Windows file name.
pub fn sanitize_filename(s: &str) -> String {
    let mut out: String = s
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = out.trim_matches(|c: char| c == '.' || c == ' ').to_string();
    if out.chars().count() > 150 {
        out = out.chars().take(150).collect::<String>().trim_end().to_string();
    }
    let upper = out.to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "LPT1", "LPT2"];
    if out.is_empty() || reserved.contains(&upper.as_str()) {
        out = format!("track {out}").trim().to_string();
    }
    out
}

/// `dir/stem.ext`, or `dir/stem (2).ext` and so on if that name is taken.
pub fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    (2..10_000)
        .map(|n| dir.join(format!("{stem} ({n}).{ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

pub fn fmt_time(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// `m:ss.mmm`, for selection read-outs.
pub fn fmt_time_ms(secs: f64) -> String {
    let ms = (secs.max(0.0) * 1000.0).round() as u64;
    format!("{}:{:02}.{:03}", ms / 60_000, (ms / 1000) % 60, ms % 1000)
}

/// File-name friendly time, like `1m02.50s`.
pub fn fmt_time_file(secs: f64) -> String {
    let cs = (secs.max(0.0) * 100.0).round() as u64;
    format!("{}m{:02}.{:02}s", cs / 6000, (cs / 100) % 60, cs % 100)
}

pub fn fmt_mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

/// Open Explorer with the file selected.
pub fn show_in_folder(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn();
    }
    #[cfg(not(windows))]
    {
        if let Some(dir) = path.parent() {
            let _ = open::that(dir);
        }
    }
}
