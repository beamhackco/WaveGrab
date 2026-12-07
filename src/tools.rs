//! Finds (and, when the user asks, installs) the external tools:
//! yt-dlp for fetching audio, FFmpeg for converting it, and a JavaScript
//! runtime that yt-dlp needs for YouTube since late 2025 (Deno, or Node 22+).

use crate::i18n::{t, tf};
use crate::util::{self, hidden_command};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

pub const YTDLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
pub const FFMPEG_URL: &str =
    "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";
pub const DENO_URL: &str =
    "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip";

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Mp3Encoder {
    #[default]
    None,
    /// LAME, the reference MP3 encoder.
    Lame,
    /// Windows' built-in encoder, used when FFmpeg was built without LAME.
    MediaFoundation,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum JsRuntime {
    #[default]
    None,
    Deno(PathBuf),
    Node(PathBuf, u32),
}

#[derive(Clone, Debug, Default)]
pub struct Tools {
    pub ytdlp: Option<PathBuf>,
    pub ytdlp_version: Option<String>,
    pub ffmpeg: Option<PathBuf>,
    pub mp3: Mp3Encoder,
    pub soxr: bool,
    pub js: JsRuntime,
    pub detected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Install {
    YtDlp,
    Ffmpeg,
    Deno,
}

impl Install {
    pub fn label(self) -> &'static str {
        match self {
            Install::YtDlp => "yt-dlp",
            Install::Ffmpeg => "FFmpeg",
            Install::Deno => "Deno",
        }
    }
}

pub fn tools_dir() -> PathBuf {
    util::app_home().join("tools")
}

impl Tools {
    pub fn detect() -> Tools {
        let dir = tools_dir();
        let local = |name: &str| Some(dir.join(name)).filter(|p| p.is_file());

        let ytdlp = local("yt-dlp.exe").or_else(|| util::find_on_path("yt-dlp.exe"));
        let ytdlp_version = ytdlp.as_ref().and_then(|p| {
            let mut c = hidden_command(p);
            c.arg("--version");
            util::run_capture(c).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
        });

        // Prefer an FFmpeg that has LAME. Ours first, then whatever is on PATH.
        let mut ffmpeg = None;
        let mut mp3 = Mp3Encoder::None;
        let mut soxr = false;
        for cand in [local("ffmpeg.exe"), util::find_on_path("ffmpeg.exe")].into_iter().flatten() {
            let (enc, has_soxr) = probe_ffmpeg(&cand);
            let better = ffmpeg.is_none() || (mp3 != Mp3Encoder::Lame && enc == Mp3Encoder::Lame);
            if better {
                ffmpeg = Some(cand);
                mp3 = enc;
                soxr = has_soxr;
            }
            if mp3 == Mp3Encoder::Lame {
                break;
            }
        }

        let js = if let Some(d) = local("deno.exe").or_else(|| util::find_on_path("deno.exe")) {
            JsRuntime::Deno(d)
        } else if let Some(n) = util::find_on_path("node.exe") {
            let mut c = hidden_command(&n);
            c.arg("-v");
            let major = util::run_capture(c)
                .and_then(|v| v.trim().trim_start_matches('v').split('.').next()?.parse::<u32>().ok())
                .unwrap_or(0);
            if major >= 22 { JsRuntime::Node(n, major) } else { JsRuntime::None }
        } else {
            JsRuntime::None
        };

        Tools { ytdlp, ytdlp_version, ffmpeg, mp3, soxr, js, detected: true }
    }

    pub fn ready(&self) -> bool {
        self.ytdlp.is_some() && self.ffmpeg.is_some() && self.js != JsRuntime::None
    }

    /// What the "Install tools" button would fetch.
    pub fn missing(&self) -> Vec<Install> {
        let mut v = Vec::new();
        if self.ytdlp.is_none() {
            v.push(Install::YtDlp);
        }
        if self.ffmpeg.is_none() || self.mp3 != Mp3Encoder::Lame {
            v.push(Install::Ffmpeg);
        }
        if self.js == JsRuntime::None {
            v.push(Install::Deno);
        }
        v
    }

    pub fn ytdlp_is_ours(&self) -> bool {
        self.ytdlp.as_ref().is_some_and(|p| p.starts_with(tools_dir()))
    }

    /// Arguments that tell yt-dlp which JavaScript runtime to use.
    pub fn js_args(&self) -> Vec<String> {
        match &self.js {
            JsRuntime::Deno(p) => vec!["--js-runtimes".into(), format!("deno:{}", p.display())],
            JsRuntime::Node(p, _) => vec!["--js-runtimes".into(), format!("node:{}", p.display())],
            JsRuntime::None => vec![],
        }
    }

    pub fn summary(&self) -> String {
        let y = match &self.ytdlp_version {
            Some(v) => format!("yt-dlp {v}"),
            None if self.ytdlp.is_some() => "yt-dlp".into(),
            None => t("yt-dlp missing", "ไม่พบ yt-dlp").into(),
        };
        let f = match (&self.ffmpeg, &self.mp3) {
            (None, _) => t("FFmpeg missing", "ไม่พบ FFmpeg").into(),
            (Some(_), Mp3Encoder::Lame) => "FFmpeg + LAME".to_string(),
            (Some(_), Mp3Encoder::MediaFoundation) => t("FFmpeg (Windows MP3 encoder)", "FFmpeg (ตัวเข้ารหัส MP3 ของ Windows)").to_string(),
            (Some(_), Mp3Encoder::None) => t("FFmpeg (no MP3 encoder)", "FFmpeg (ไม่มีตัวเข้ารหัส MP3)").to_string(),
        };
        let j = match &self.js {
            JsRuntime::Deno(_) => "Deno".to_string(),
            JsRuntime::Node(_, v) => format!("Node {v}"),
            JsRuntime::None => t("no JS runtime", "ไม่มีตัวรัน JS").to_string(),
        };
        format!("{y} · {f} · {j}")
    }
}

fn probe_ffmpeg(path: &Path) -> (Mp3Encoder, bool) {
    let mut c = hidden_command(path);
    c.args(["-hide_banner", "-encoders"]);
    let enc = util::run_capture(c).unwrap_or_default();
    let mp3 = if enc.contains(" libmp3lame ") {
        Mp3Encoder::Lame
    } else if enc.contains(" mp3_mf ") {
        Mp3Encoder::MediaFoundation
    } else {
        Mp3Encoder::None
    };
    let mut c = hidden_command(path);
    c.args(["-hide_banner", "-buildconf"]);
    let soxr = util::run_capture(c).unwrap_or_default().contains("--enable-libsoxr");
    (mp3, soxr)
}

/// Download and unpack the requested tools into [`tools_dir`].
pub fn install(items: &[Install], progress: &dyn Fn(String, Option<f32>)) -> Result<(), String> {
    let dir = tools_dir();
    fs::create_dir_all(&dir)
        .map_err(|e| tf(format!("can't create {}: {e}", dir.display()), format!("สร้างโฟลเดอร์ {} ไม่ได้: {e}", dir.display())))?;
    for item in items {
        match item {
            Install::YtDlp => {
                download(YTDLP_URL, &dir.join("yt-dlp.exe"), "yt-dlp", progress)?;
            }
            Install::Ffmpeg => {
                let zip = dir.join("ffmpeg-download.zip");
                download(FFMPEG_URL, &zip, "FFmpeg", progress)?;
                progress(t("Unpacking FFmpeg…", "กำลังแตกไฟล์ FFmpeg…").into(), None);
                let r = extract(&zip, &dir, &["ffmpeg.exe", "ffprobe.exe"]);
                let _ = fs::remove_file(&zip);
                r?;
            }
            Install::Deno => {
                let zip = dir.join("deno-download.zip");
                download(DENO_URL, &zip, "Deno", progress)?;
                progress(t("Unpacking Deno…", "กำลังแตกไฟล์ Deno…").into(), None);
                let r = extract(&zip, &dir, &["deno.exe"]);
                let _ = fs::remove_file(&zip);
                r?;
            }
        }
    }
    Ok(())
}

fn download(url: &str, dest: &Path, label: &str, progress: &dyn Fn(String, Option<f32>)) -> Result<(), String> {
    progress(tf(format!("Downloading {label}…"), format!("กำลังดาวน์โหลด {label}…")), None);
    let resp = util::http().get(url).call().map_err(|e| format!("{label}: {e}"))?;
    let total: Option<u64> = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok());
    let mut reader = resp.into_body().into_reader();
    let part = dest.with_extension("part");
    let mut out = File::create(&part).map_err(|e| format!("{}: {e}", part.display()))?;
    let mut buf = vec![0u8; 256 * 1024];
    let mut done: u64 = 0;
    let mut last_report = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("{label}: {e}"))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        if done - last_report > 512 * 1024 {
            last_report = done;
            let frac = total.map(|t| done as f32 / t.max(1) as f32);
            let size = match total {
                Some(t) => format!("{} / {}", util::fmt_mb(done), util::fmt_mb(t)),
                None => util::fmt_mb(done),
            };
            progress(tf(format!("Downloading {label}… {size}"), format!("กำลังดาวน์โหลด {label}… {size}")), frac);
        }
    }
    out.flush().map_err(|e| e.to_string())?;
    drop(out);
    if total.is_some_and(|t| t != done) {
        let _ = fs::remove_file(&part);
        return Err(tf(format!("{label}: download was cut short"), format!("{label}: ดาวน์โหลดไม่ครบ")));
    }
    let _ = fs::remove_file(dest);
    fs::rename(&part, dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    Ok(())
}

/// Pull the named files (matched by file name, wherever they sit in the zip) into `dir`.
fn extract(zip_path: &Path, dir: &Path, wanted: &[&str]) -> Result<(), String> {
    let file = File::open(zip_path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("bad zip: {e}"))?;
    let mut found = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?.replace('\\', "/");
        let base = name.rsplit('/').next().unwrap_or("").to_string();
        if let Some(w) = wanted.iter().find(|w| w.eq_ignore_ascii_case(&base)) {
            let dest = dir.join(w);
            let tmp = dest.with_extension("part");
            let mut out = File::create(&tmp).map_err(|e| e.to_string())?;
            io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
            drop(out);
            let _ = fs::remove_file(&dest);
            fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
            found.push(*w);
        }
    }
    let missing: Vec<_> = wanted.iter().filter(|w| !found.contains(w)).collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!("archive did not contain {missing:?}"))
    }
}

/// `yt-dlp -U`. Returns yt-dlp's last line of output.
pub fn update_ytdlp(tools: &Tools) -> Result<String, String> {
    let exe = tools.ytdlp.as_ref().ok_or(t("yt-dlp is not installed", "ยังไม่ได้ติดตั้ง yt-dlp"))?;
    let mut c = hidden_command(exe);
    c.arg("-U");
    let out = c.output().map_err(|e| e.to_string())?;
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let last = text
        .lines()
        .map(str::trim).rfind(|l| !l.is_empty())
        .unwrap_or("done")
        .to_string();
    if out.status.success() { Ok(last) } else { Err(last) }
}
