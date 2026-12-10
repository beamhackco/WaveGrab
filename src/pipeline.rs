//! One track from link to finished file:
//! find it (YouTube Music match for Spotify/search) → download the best audio stream with
//! yt-dlp, untouched → convert once with FFmpeg to the chosen WAV/MP3 quality, with tags and
//! cover art → analyse the waveform.
//!
//! The audio is only ever lossy-encoded once by YouTube; WAV output is a straight decode,
//! and MP3 output is a single encode from the original stream (never MP3 → MP3).

use crate::i18n::{t, tf};
use crate::resolve::{Item, ItemSource};
use crate::settings::{CookieBrowser, Format, OutputOptions, WavDepth};
use crate::tools::{Mp3Encoder, Tools};
use crate::util::{self, hidden_command};
use crate::music::{self, Music};
use crate::waveform::{self, Peaks};
use crate::ytmusic;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Queued,
    Matching,
    Downloading,
    Converting,
    Analyzing,
    Done,
    Failed,
    Canceled,
}

impl Stage {
    pub fn is_active(self) -> bool {
        matches!(self, Stage::Matching | Stage::Downloading | Stage::Converting | Stage::Analyzing)
    }
    pub fn label(self) -> &'static str {
        match self {
            Stage::Queued => t("Waiting", "รอคิว"),
            Stage::Matching => t("Finding on YouTube Music", "กำลังหาใน YouTube Music"),
            Stage::Downloading => t("Downloading", "กำลังดาวน์โหลด"),
            Stage::Converting => t("Converting", "กำลังแปลงไฟล์"),
            Stage::Analyzing => t("Drawing waveform", "กำลังวาดเวฟฟอร์ม"),
            Stage::Done => t("Done", "เสร็จแล้ว"),
            Stage::Failed => t("Failed", "ไม่สำเร็จ"),
            Stage::Canceled => t("Canceled", "ยกเลิกแล้ว"),
        }
    }
}

#[derive(Debug)]
pub enum JobEvent {
    Stage(Stage, Option<f32>),
    Meta {
        title: Option<String>,
        artist: Option<String>,
        source_desc: Option<String>,
        matched: Option<String>,
        low_confidence: bool,
        duration: Option<f64>,
    },
    Done { path: PathBuf, peaks: Result<Arc<Peaks>, String> },
    /// Tempo and key, shortly after Done.
    Music(Music),
    Failed(String),
}

#[derive(Clone)]
pub struct JobSpec {
    pub item: Item,
    pub opts: OutputOptions,
    pub out_dir: PathBuf,
    pub cookies: CookieBrowser,
    pub embed_cover: bool,
}

pub fn run(spec: JobSpec, tools: Arc<Tools>, cancel: Arc<AtomicBool>, emit: &dyn Fn(JobEvent)) {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let work = std::env::temp_dir().join(format!(
        "wavegrab-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let result = fs::create_dir_all(&work)
        .map_err(|e| e.to_string())
        .and_then(|_| run_inner(&spec, &tools, &cancel, emit, &work));
    let _ = fs::remove_dir_all(&work);
    match result {
        Ok(()) => {}
        Err(_) if cancel.load(Ordering::Relaxed) => emit(JobEvent::Stage(Stage::Canceled, None)),
        Err(e) => emit(JobEvent::Failed(e)),
    }
}

fn run_inner(spec: &JobSpec, tools: &Tools, cancel: &Arc<AtomicBool>, emit: &dyn Fn(JobEvent), work: &Path) -> Result<(), String> {
    let ytdlp = tools.ytdlp.as_ref().ok_or(t("yt-dlp is not installed — use Install tools", "ยังไม่ได้ติดตั้ง yt-dlp — กดติดตั้งเครื่องมือ"))?;
    let ffmpeg = tools.ffmpeg.as_ref().ok_or(t("FFmpeg is not installed — use Install tools", "ยังไม่ได้ติดตั้ง FFmpeg — กดติดตั้งเครื่องมือ"))?;
    if spec.opts.format == Format::Mp3 && tools.mp3 == Mp3Encoder::None {
        return Err(t(
            "this FFmpeg has no MP3 encoder — use Install tools to get one with LAME",
            "FFmpeg ตัวนี้ไม่มีตัวเข้ารหัส MP3 — กดติดตั้งเครื่องมือเพื่อใช้ตัวที่มี LAME",
        )
        .into());
    }
    let item = &spec.item;
    let mut title = item.title.clone();
    let mut artist = item.artist.clone();
    let mut album = item.album.clone();
    let mut duration = item.duration;
    let mut cover_url = item.cover_url.clone();
    // Spotify/search items keep their own names; YouTube items take names from the video.
    let mut names_fixed = false;

    // 1. Where to download from.
    let url = match &item.source {
        ItemSource::Url(u) => u.clone(),
        ItemSource::Picked { video_id } => {
            names_fixed = true;
            watch_url(video_id, spec.cookies)
        }
        ItemSource::Match { artists, free_text } => {
            emit(JobEvent::Stage(Stage::Matching, None));
            let m = ytmusic::find(&item.title, artists, item.duration, *free_text)?;
            let c = &m.candidate;
            if *free_text {
                title = c.title.clone();
                artist = c.artists.clone();
                duration = c.duration;
            } else if artist.is_empty() {
                artist = c.artists.clone();
            }
            if album.is_none() {
                album = c.album.clone();
            }
            if cover_url.is_none() {
                cover_url = c.thumbnail.clone();
            }
            names_fixed = true;
            emit(JobEvent::Meta {
                title: Some(title.clone()),
                artist: Some(artist.clone()),
                source_desc: None,
                matched: Some(format!(
                    "{} — {}{}",
                    c.title,
                    c.artists,
                    c.duration.map(|d| format!(" ({})", util::fmt_time(d))).unwrap_or_default()
                )),
                low_confidence: m.low_confidence(),
                duration,
            });
            watch_url(&c.video_id, spec.cookies)
        }
    };
    if cancel.load(Ordering::Relaxed) {
        return Err("Canceled".into());
    }

    // 2. Download the best audio stream exactly as YouTube serves it.
    emit(JobEvent::Stage(Stage::Downloading, None));
    let mut cmd = hidden_command(ytdlp);
    cmd.args(["--no-playlist", "--no-mtime", "--newline", "--progress", "--no-simulate", "--color", "never"])
        .args(["-f", "bestaudio/best"])
        .arg("-o")
        .arg(work.join("audio.%(ext)s"))
        .args([
            "--print",
            "before_dl:WGINFO %(.{id,title,track,artist,artists,creator,uploader,channel,album,duration,acodec,abr,asr,ext,thumbnail})j",
            "--print",
            "after_move:WGFILE %(filepath)s",
            "--progress-template",
            "download:WGPROG %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s",
        ]);
    if let Some(dir) = ffmpeg.parent() {
        cmd.arg("--ffmpeg-location").arg(dir);
    }
    cmd.args(tools.js_args());
    if let Some(b) = spec.cookies.ytdlp_name() {
        cmd.args(["--cookies-from-browser", b]);
    }
    cmd.arg("--").arg(&url);

    let mut info: Option<Value> = None;
    let mut audio_file: Option<PathBuf> = None;
    let mut last_frac = -1.0f32;
    util::run_streaming(cmd, cancel, |line| {
        if let Some(j) = line.strip_prefix("WGINFO ") {
            info = serde_json::from_str(j).ok();
        } else if let Some(p) = line.strip_prefix("WGFILE ") {
            audio_file = Some(PathBuf::from(p.trim()));
        } else if let Some(p) = line.strip_prefix("WGPROG ") {
            let n: Vec<f64> = p.split(' ').map(|x| x.parse().unwrap_or(f64::NAN)).collect();
            let done = n.first().copied().unwrap_or(f64::NAN);
            let total = n.get(1).copied().filter(|t| t.is_finite()).or(n.get(2).copied());
            if let Some(t) = total.filter(|t| t.is_finite() && *t > 0.0) {
                let frac = (done / t).clamp(0.0, 1.0) as f32;
                if frac - last_frac >= 0.01 || frac >= 1.0 {
                    last_frac = frac;
                    emit(JobEvent::Stage(Stage::Downloading, Some(frac)));
                }
            }
        }
    })
    .map_err(|e| friendly_ytdlp_error(&e))?;

    let audio_file = audio_file
        .filter(|p| p.is_file())
        .or_else(|| first_file(work, "audio."))
        .ok_or(t("yt-dlp finished but produced no audio file", "yt-dlp ทำงานเสร็จแต่ไม่ได้ไฟล์เสียง"))?;

    // Names and source quality from the video's info.
    let mut source_desc = None;
    if let Some(i) = &info {
        source_desc = Some(describe_source(i));
        if duration.is_none() {
            duration = i["duration"].as_f64();
        }
        if !names_fixed {
            let (a, t) = names_from_youtube(i);
            artist = a;
            title = t;
            if album.is_none() {
                album = i["album"].as_str().map(String::from);
            }
        }
        if cover_url.is_none() {
            cover_url = i["thumbnail"].as_str().map(String::from);
        }
    }
    emit(JobEvent::Meta {
        title: Some(title.clone()),
        artist: Some(artist.clone()),
        source_desc: source_desc.clone(),
        matched: None,
        low_confidence: false,
        duration,
    });

    // 3. Cover art (MP3 only; WAV has no standard place for it).
    let mut cover_file = None;
    if spec.embed_cover && spec.opts.format == Format::Mp3
        && let Some(u) = &cover_url {
            let dest = work.join("cover.img");
            if fetch_to(u, &dest).is_ok() {
                cover_file = Some(dest);
            }
        }

    // 4. Convert once, to a temp name in the output folder, then rename.
    emit(JobEvent::Stage(Stage::Converting, Some(0.0)));
    fs::create_dir_all(&spec.out_dir).map_err(|e| {
        let d = spec.out_dir.display();
        tf(format!("can't create {d}: {e}"), format!("สร้างโฟลเดอร์ {d} ไม่ได้: {e}"))
    })?;
    let stem = util::sanitize_filename(&if artist.trim().is_empty() {
        title.clone()
    } else {
        format!("{} - {}", artist.trim(), title.trim())
    });
    let final_path = util::unique_path(&spec.out_dir, &stem, spec.opts.ext());
    let tmp_path = spec.out_dir.join(format!(".{stem}.wavegrab-part"));

    let comment = format!("WaveGrab · {}", item.origin);
    let r = convert(
        ffmpeg, tools, &audio_file, cover_file.as_deref(), &tmp_path, &spec.opts, duration, cancel, emit,
        &[("title", &title), ("artist", &artist), ("album", album.as_deref().unwrap_or("")), ("comment", &comment)],
    );
    if let Err(e) = r {
        let _ = fs::remove_file(&tmp_path);
        // A broken cover image shouldn't cost the whole track: try once without it.
        if cover_file.is_some() && !cancel.load(Ordering::Relaxed) {
            convert(
                ffmpeg, tools, &audio_file, None, &tmp_path, &spec.opts, duration, cancel, emit,
                &[("title", &title), ("artist", &artist), ("album", album.as_deref().unwrap_or("")), ("comment", &comment)],
            )
            .inspect_err(|_| {
                let _ = fs::remove_file(&tmp_path);
            })?;
        } else {
            return Err(e);
        }
    }
    fs::rename(&tmp_path, &final_path).map_err(|e| {
        let f = final_path.display();
        tf(format!("can't save {f}: {e}"), format!("บันทึก {f} ไม่ได้: {e}"))
    })?;

    // 5. Waveform, then tempo and key; the track is usable while those are worked out.
    emit(JobEvent::Stage(Stage::Analyzing, None));
    match waveform::analyze(&final_path) {
        Ok((peaks, mono)) => {
            let rate = peaks.sample_rate;
            emit(JobEvent::Done { path: final_path, peaks: Ok(Arc::new(peaks)) });
            emit(JobEvent::Music(music::detect(&mono, rate)));
        }
        Err(e) => emit(JobEvent::Done { path: final_path, peaks: Err(e) }),
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn convert(
    ffmpeg: &Path,
    tools: &Tools,
    input: &Path,
    cover: Option<&Path>,
    output: &Path,
    opts: &OutputOptions,
    duration: Option<f64>,
    cancel: &Arc<AtomicBool>,
    emit: &dyn Fn(JobEvent),
    tags: &[(&str, &str)],
) -> Result<(), String> {
    let mut cmd = hidden_command(ffmpeg);
    cmd.args(["-hide_banner", "-nostdin", "-y", "-loglevel", "error"]).arg("-i").arg(input);
    if let Some(c) = cover {
        cmd.arg("-i").arg(c);
    }
    cmd.args(["-map", "0:a:0", "-map_metadata", "-1", "-map_chapters", "-1"]);

    // Resampling / sample format in one filter so dither applies where it should.
    let mut af: Vec<String> = Vec::new();
    if let Some(hz) = opts.sample_rate.hz() {
        af.push(format!("osr={hz}"));
        if tools.soxr {
            af.push("resampler=soxr".into());
            af.push("precision=28".into());
        } else {
            af.push("filter_size=64".into());
            af.push("phase_shift=10".into());
            af.push("cutoff=0.97".into());
        }
    }
    match opts.format {
        Format::Wav => {
            af.push(format!("osf={}", opts.wav_depth.sample_fmt()));
            if opts.wav_depth == WavDepth::Int16 {
                af.push("dither_method=triangular_hp".into());
            }
            cmd.args(["-af", &format!("aresample={}", af.join(":"))]);
            cmd.args(["-c:a", opts.wav_depth.codec(), "-rf64", "auto", "-f", "wav"]);
        }
        Format::Mp3 => {
            if !af.is_empty() {
                cmd.args(["-af", &format!("aresample={}", af.join(":"))]);
            }
            match tools.mp3 {
                Mp3Encoder::Lame => {
                    cmd.args(["-c:a", "libmp3lame"]);
                    if opts.mp3_quality == crate::settings::Mp3Quality::V0 {
                        cmd.args(["-q:a", "0"]);
                    } else {
                        cmd.args(["-b:a", &format!("{}k", opts.mp3_quality.kbps())]);
                    }
                }
                _ => {
                    cmd.args(["-c:a", "mp3_mf", "-b:a", &format!("{}k", opts.mp3_quality.kbps())]);
                }
            }
            if cover.is_some() {
                cmd.args([
                    "-map", "1:v:0", "-c:v", "mjpeg", "-q:v", "2",
                    "-vf", "crop='min(iw,ih)':'min(iw,ih)',scale='min(800,iw)':-1",
                    "-disposition:v:0", "attached_pic",
                    "-metadata:s:v:0", "title=Album cover",
                    "-metadata:s:v:0", "comment=Cover (front)",
                ]);
            }
            cmd.args(["-id3v2_version", "3", "-write_id3v1", "1", "-f", "mp3"]);
        }
    }
    for (k, v) in tags {
        if !v.is_empty() {
            cmd.arg("-metadata").arg(format!("{k}={v}"));
        }
    }
    cmd.args(["-progress", "pipe:1", "-nostats"]).arg(output);

    let mut last = -1.0f32;
    util::run_streaming(cmd, cancel, |line| {
        if let (Some(v), Some(d)) = (line.strip_prefix("out_time_us="), duration)
            && let Ok(us) = v.trim().parse::<f64>() {
                let frac = (us / 1e6 / d.max(0.001)).clamp(0.0, 1.0) as f32;
                if frac - last >= 0.02 {
                    last = frac;
                    emit(JobEvent::Stage(Stage::Converting, Some(frac)));
                }
            }
    })
    .map_err(|e| format!("FFmpeg: {e}"))
}

/// Convert a local file with the same settings a download would use (for testing).
pub fn convert_file(tools: &Tools, input: &Path, out_dir: &Path, opts: &OutputOptions, cover: Option<&Path>) -> Result<PathBuf, String> {
    let ffmpeg = tools.ffmpeg.as_ref().ok_or(t("FFmpeg is not installed", "ยังไม่ได้ติดตั้ง FFmpeg"))?;
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let stem = input.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let out = util::unique_path(out_dir, &format!("{stem} [{}]", util::sanitize_filename(&opts.describe())), opts.ext());
    let cancel = Arc::new(AtomicBool::new(false));
    convert(ffmpeg, tools, input, cover, &out, opts, None, &cancel, &|_| {}, &[("title", &stem), ("artist", "WaveGrab test")])?;
    Ok(out)
}

/// Cut `start..end` seconds out of `src` into a WAV under `dir`, sample-accurately.
pub fn export_slice(tools: &Tools, src: &Path, start: f64, end: f64, depth: WavDepth, dir: &Path) -> Result<PathBuf, String> {
    let ffmpeg = tools.ffmpeg.as_ref().ok_or(t("FFmpeg is not installed", "ยังไม่ได้ติดตั้ง FFmpeg"))?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let stem = src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "slice".into());
    let name = util::sanitize_filename(&format!(
        "{stem} [{}-{}]",
        util::fmt_time_file(start),
        util::fmt_time_file(end)
    ));
    let out = dir.join(format!("{name}.wav"));
    if out.is_file() {
        return Ok(out);
    }
    let tmp = dir.join(format!(".{name}.wavegrab-part"));
    let mut cmd = hidden_command(ffmpeg);
    cmd.args(["-hide_banner", "-nostdin", "-y", "-loglevel", "error"])
        .arg("-i")
        .arg(src)
        .args([
            "-map", "0:a:0", "-map_metadata", "-1",
            "-af", &format!("atrim=start={start:.6}:end={end:.6},asetpts=N/SR/TB"),
            "-c:a", depth.codec(), "-f", "wav",
        ])
        .arg(&tmp);
    let out_cmd = cmd.output().map_err(|e| e.to_string())?;
    if !out_cmd.status.success() {
        let _ = fs::remove_file(&tmp);
        return Err(format!("FFmpeg: {}", String::from_utf8_lossy(&out_cmd.stderr).trim()));
    }
    fs::rename(&tmp, &out).map_err(|e| e.to_string())?;
    Ok(out)
}

fn fetch_to(url: &str, dest: &Path) -> Result<(), String> {
    let bytes = util::http()
        .get(url)
        .call()
        .map_err(|e| e.to_string())?
        .into_body()
        .with_config()
        .limit(15 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| e.to_string())?;
    fs::write(dest, bytes).map_err(|e| e.to_string())
}

fn first_file(dir: &Path, prefix: &str) -> Option<PathBuf> {
    fs::read_dir(dir).ok()?.filter_map(|e| e.ok()).map(|e| e.path()).find(|p| {
        p.is_file() && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(prefix))
    })
}

fn describe_source(i: &Value) -> String {
    let codec = i["acodec"].as_str().unwrap_or("?");
    let codec = match codec {
        c if c.starts_with("opus") => "Opus".to_string(),
        c if c.starts_with("mp4a") => "AAC".to_string(),
        c if c.starts_with("vorbis") => "Vorbis".to_string(),
        c if c.starts_with("mp3") => "MP3".to_string(),
        c if c.starts_with("flac") => "FLAC".to_string(),
        c => c.to_uppercase(),
    };
    let mut s = codec;
    if let Some(abr) = i["abr"].as_f64() {
        s.push_str(&format!(" {} kbps", abr.round() as u32));
    }
    if let Some(asr) = i["asr"].as_f64() {
        let k = asr / 1000.0;
        if (k - k.round()).abs() < 0.01 {
            s.push_str(&format!(" · {} kHz", k.round()));
        } else {
            s.push_str(&format!(" · {k:.1} kHz"));
        }
    }
    s
}

/// Best guess at (artist, title) from a YouTube video's info.
fn names_from_youtube(i: &Value) -> (String, String) {
    let track = i["track"].as_str().filter(|s| !s.is_empty());
    let artist = i["artists"][0].as_str()
        .or(i["artist"].as_str())
        .or(i["creator"].as_str())
        .filter(|s| !s.is_empty());
    if let (Some(t), Some(a)) = (track, artist) {
        return (a.split(", ").next().unwrap_or(a).to_string(), t.to_string());
    }
    let raw = i["title"].as_str().unwrap_or("Untitled");
    let title = clean_video_title(raw);
    if let Some((a, t)) = title.split_once(" - ").or_else(|| title.split_once(" – "))
        && !a.trim().is_empty() && !t.trim().is_empty() {
            return (a.trim().to_string(), t.trim().to_string());
        }
    let channel = i["channel"].as_str().or(i["uploader"].as_str()).unwrap_or("");
    let channel = channel.trim_end_matches(" - Topic").trim_end_matches("VEVO").trim();
    (channel.to_string(), title)
}

fn watch_url(video_id: &str, cookies: CookieBrowser) -> String {
    if cookies != CookieBrowser::None {
        // Signed-in YouTube Music (Premium) can offer a higher-bitrate stream here.
        format!("https://music.youtube.com/watch?v={video_id}")
    } else {
        format!("https://www.youtube.com/watch?v={video_id}")
    }
}

pub fn clean_video_title(t: &str) -> String {
    let noise = [
        "official music video", "official video", "official audio", "official lyric video", "lyric video",
        "official visualizer", "visualizer", "lyrics", "audio", "hd", "4k", "hq", "official", "music video",
        "video oficial", "videoclip", "video clip", "mv", "m/v",
    ];
    let mut s = t.to_string();
    for (open, close) in [('(', ')'), ('[', ']'), ('【', '】')] {
        let mut from = 0;
        while let Some(a) = s[from..].find(open).map(|a| a + from) {
            let Some(b) = s[a..].find(close).map(|b| b + a) else { break };
            let inner = s[a + open.len_utf8()..b].trim().to_lowercase();
            if noise.iter().any(|n| inner == *n || inner.starts_with(n)) {
                s.replace_range(a..b + close.len_utf8(), "");
            } else {
                from = b + close.len_utf8();
            }
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn friendly_ytdlp_error(e: &str) -> String {
    let l = e.to_lowercase();
    if l.contains("sign in to confirm") || l.contains("not a bot") {
        tf(
            format!("YouTube asked to confirm you're not a bot. Try again later, or turn on browser sign-in in Settings.\n{e}"),
            format!("YouTube ขอให้ยืนยันว่าไม่ใช่บอท ลองใหม่ภายหลัง หรือเปิด \u{201c}ใช้บัญชีจากเบราว์เซอร์\u{201d} ในหน้าตั้งค่า\n{e}"),
        )
    } else if l.contains("javascript runtime") || l.contains("js runtime") {
        tf(
            format!("yt-dlp needs a JavaScript runtime (Deno or Node 22+). Use Install tools.\n{e}"),
            format!("yt-dlp ต้องใช้ตัวรัน JavaScript (Deno หรือ Node 22 ขึ้นไป) กดติดตั้งเครื่องมือ\n{e}"),
        )
    } else if l.contains("could not copy") && l.contains("cookie") {
        tf(
            format!("Couldn't read the browser's cookies (close the browser, or pick Firefox).\n{e}"),
            format!("อ่านคุกกี้ของเบราว์เซอร์ไม่ได้ (ปิดเบราว์เซอร์ก่อน หรือเลือก Firefox)\n{e}"),
        )
    } else {
        e.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn video_titles() {
        assert_eq!(clean_video_title("Rick Astley - Never Gonna Give You Up (Official Music Video)"), "Rick Astley - Never Gonna Give You Up");
        assert_eq!(clean_video_title("Song [Official Audio] (Remix)"), "Song (Remix)");
        let (a, t) = names_from_youtube(&json!({"title": "Daft Punk - One More Time (Official Video)", "channel": "Daft Punk"}));
        assert_eq!((a.as_str(), t.as_str()), ("Daft Punk", "One More Time"));
        let (a, t) = names_from_youtube(&json!({"title": "x", "track": "Get Lucky", "artists": ["Daft Punk", "Pharrell"]}));
        assert_eq!((a.as_str(), t.as_str()), ("Daft Punk", "Get Lucky"));
    }

    #[test]
    fn source_desc() {
        assert_eq!(describe_source(&json!({"acodec": "opus", "abr": 133.4, "asr": 48000})), "Opus 133 kbps · 48 kHz");
        assert_eq!(describe_source(&json!({"acodec": "mp4a.40.2", "abr": 129.5, "asr": 44100})), "AAC 130 kbps · 44.1 kHz");
    }
}
