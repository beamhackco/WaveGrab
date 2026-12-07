//! User settings and the output quality model.

use crate::i18n::{self, Lang, t};
use crate::util;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Format {
    Wav,
    Mp3,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum WavDepth {
    /// Exactly what the decoder produced. No rounding at all.
    Float32,
    Int24,
    Int16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Mp3Quality {
    Cbr320,
    V0,
    Cbr256,
    Cbr192,
    Cbr128,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum SampleRate {
    /// Keep the source rate (YouTube Opus is always 48 kHz).
    Original,
    Hz44100,
    Hz48000,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum CookieBrowser {
    None,
    Firefox,
    Chrome,
    Edge,
    Brave,
}

impl WavDepth {
    pub const ALL: [WavDepth; 3] = [WavDepth::Float32, WavDepth::Int24, WavDepth::Int16];
    pub fn label(self) -> &'static str {
        match self {
            WavDepth::Float32 => t("32-bit float (highest)", "32-bit float (สูงสุด)"),
            WavDepth::Int24 => "24-bit",
            WavDepth::Int16 => "16-bit (CD)",
        }
    }
    pub fn short(self) -> &'static str {
        match self {
            WavDepth::Float32 => "32-bit float",
            WavDepth::Int24 => "24-bit",
            WavDepth::Int16 => "16-bit",
        }
    }
    pub fn codec(self) -> &'static str {
        match self {
            WavDepth::Float32 => "pcm_f32le",
            WavDepth::Int24 => "pcm_s24le",
            WavDepth::Int16 => "pcm_s16le",
        }
    }
    /// Sample format the resampler should hand to the encoder.
    pub fn sample_fmt(self) -> &'static str {
        match self {
            WavDepth::Float32 => "flt",
            WavDepth::Int24 => "s32",
            WavDepth::Int16 => "s16",
        }
    }
}

impl Mp3Quality {
    pub const ALL: [Mp3Quality; 5] = [
        Mp3Quality::Cbr320,
        Mp3Quality::V0,
        Mp3Quality::Cbr256,
        Mp3Quality::Cbr192,
        Mp3Quality::Cbr128,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Mp3Quality::Cbr320 => t("320 kbps CBR (highest)", "320 kbps CBR (สูงสุด)"),
            Mp3Quality::V0 => "V0 VBR (~245 kbps)",
            Mp3Quality::Cbr256 => "256 kbps CBR",
            Mp3Quality::Cbr192 => "192 kbps CBR",
            Mp3Quality::Cbr128 => "128 kbps CBR",
        }
    }
    pub fn short(self) -> &'static str {
        match self {
            Mp3Quality::Cbr320 => "320 kbps",
            Mp3Quality::V0 => "V0",
            Mp3Quality::Cbr256 => "256 kbps",
            Mp3Quality::Cbr192 => "192 kbps",
            Mp3Quality::Cbr128 => "128 kbps",
        }
    }
    pub fn kbps(self) -> u32 {
        match self {
            Mp3Quality::Cbr320 | Mp3Quality::V0 => 320,
            Mp3Quality::Cbr256 => 256,
            Mp3Quality::Cbr192 => 192,
            Mp3Quality::Cbr128 => 128,
        }
    }
}

impl SampleRate {
    pub const ALL: [SampleRate; 3] = [SampleRate::Original, SampleRate::Hz48000, SampleRate::Hz44100];
    pub fn label(self) -> &'static str {
        match self {
            SampleRate::Original => t("Source rate (no resampling)", "ตามต้นฉบับ (ไม่แปลงอัตรา)"),
            SampleRate::Hz48000 => "48 kHz",
            SampleRate::Hz44100 => "44.1 kHz",
        }
    }
    pub fn hz(self) -> Option<u32> {
        match self {
            SampleRate::Original => None,
            SampleRate::Hz44100 => Some(44_100),
            SampleRate::Hz48000 => Some(48_000),
        }
    }
}

impl CookieBrowser {
    pub const ALL: [CookieBrowser; 5] = [
        CookieBrowser::None,
        CookieBrowser::Firefox,
        CookieBrowser::Chrome,
        CookieBrowser::Edge,
        CookieBrowser::Brave,
    ];
    pub fn label(self) -> &'static str {
        match self {
            CookieBrowser::None => t("Off", "ปิด"),
            CookieBrowser::Firefox => "Firefox",
            CookieBrowser::Chrome => "Chrome",
            CookieBrowser::Edge => "Edge",
            CookieBrowser::Brave => "Brave",
        }
    }
    pub fn ytdlp_name(self) -> Option<&'static str> {
        match self {
            CookieBrowser::None => None,
            CookieBrowser::Firefox => Some("firefox"),
            CookieBrowser::Chrome => Some("chrome"),
            CookieBrowser::Edge => Some("edge"),
            CookieBrowser::Brave => Some("brave"),
        }
    }
}

/// What a single download should be turned into. Captured when the job is queued,
/// so changing the selector later doesn't change jobs already in the list.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct OutputOptions {
    pub format: Format,
    pub wav_depth: WavDepth,
    pub mp3_quality: Mp3Quality,
    pub sample_rate: SampleRate,
}

impl OutputOptions {
    pub fn ext(&self) -> &'static str {
        match self.format {
            Format::Wav => "wav",
            Format::Mp3 => "mp3",
        }
    }
    pub fn describe(&self) -> String {
        let rate = match self.sample_rate.hz() {
            Some(44_100) => " · 44.1 kHz",
            Some(48_000) => " · 48 kHz",
            _ => "",
        };
        match self.format {
            Format::Wav => format!("WAV {}{rate}", self.wav_depth.short()),
            Format::Mp3 => format!("MP3 {}{rate}", self.mp3_quality.short()),
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub format: Format,
    pub wav_depth: WavDepth,
    pub mp3_quality: Mp3Quality,
    pub sample_rate: SampleRate,
    pub output_dir: PathBuf,
    pub parallel: usize,
    pub cookies: CookieBrowser,
    pub embed_cover: bool,
    pub auto_update_ytdlp: bool,
    pub last_ytdlp_update: u64,
    /// Preview loudness, 0..1 (shown as %).
    pub preview_volume: f32,
    pub language: Lang,
}

impl Default for Settings {
    fn default() -> Self {
        let music = dirs::audio_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(std::env::temp_dir);
        Settings {
            format: Format::Wav,
            wav_depth: WavDepth::Float32,
            mp3_quality: Mp3Quality::Cbr320,
            sample_rate: SampleRate::Original,
            output_dir: music.join("WaveGrab"),
            parallel: 2,
            cookies: CookieBrowser::None,
            embed_cover: true,
            auto_update_ytdlp: true,
            last_ytdlp_update: 0,
            preview_volume: 0.5,
            language: i18n::system_default(),
        }
    }
}

impl Settings {
    fn path() -> PathBuf {
        util::app_home().join("settings.json")
    }

    pub fn load() -> Settings {
        fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = fs::write(Self::path(), s);
        }
    }

    pub fn output_options(&self) -> OutputOptions {
        OutputOptions {
            format: self.format,
            wav_depth: self.wav_depth,
            mp3_quality: self.mp3_quality,
            sample_rate: self.sample_rate,
        }
    }
}
