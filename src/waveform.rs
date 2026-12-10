//! Waveform analysis: decode the finished file once and keep min/max/RMS per 5 ms block.

use std::fs::File;
use std::path::Path;

/// Blocks per second of audio.
pub const BLOCKS_PER_SEC: f64 = 200.0;

#[derive(Debug)]
pub struct Peaks {
    pub min: Vec<f32>,
    pub max: Vec<f32>,
    pub rms: Vec<f32>,
    pub duration: f64,
    pub sample_rate: u32,
    pub channels: u16,
    /// Highest absolute sample, for the "peak" read-out.
    pub peak: f32,
}

impl Peaks {
    pub fn len(&self) -> usize {
        self.min.len()
    }

    /// Reduce to `cols` columns of (min, max, rms) for drawing.
    pub fn columns(&self, cols: usize) -> Vec<(f32, f32, f32)> {
        let n = self.len();
        if n == 0 || cols == 0 {
            return vec![(0.0, 0.0, 0.0); cols];
        }
        (0..cols)
            .map(|c| {
                let a = c * n / cols;
                let b = ((c + 1) * n / cols).max(a + 1).min(n);
                let mut mn = f32::MAX;
                let mut mx = f32::MIN;
                let mut sq = 0.0f32;
                for i in a..b {
                    mn = mn.min(self.min[i]);
                    mx = mx.max(self.max[i]);
                    sq += self.rms[i] * self.rms[i];
                }
                (mn, mx, (sq / (b - a) as f32).sqrt())
            })
            .collect()
    }
}

/// How much of a track is kept for tempo and key detection: plenty for any song, without
/// filling memory on hour-long mixes.
const MONO_SECS: usize = 600;

/// The waveform, plus the start of the track as mono samples.
pub fn analyze(path: &Path) -> Result<(Peaks, Vec<f32>), String> {
    use rodio::Source;
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let decoder = rodio::Decoder::try_from(file).map_err(|e| {
        let p = path.display();
        crate::i18n::tf(format!("can't decode {p}: {e}"), format!("ถอดรหัส {p} ไม่ได้: {e}"))
    })?;
    let channels = decoder.channels().get() as usize;
    let sample_rate = decoder.sample_rate().get();
    let block_frames = ((sample_rate as f64 / BLOCKS_PER_SEC).round() as usize).max(1);

    let mut min = Vec::new();
    let mut max = Vec::new();
    let mut rms = Vec::new();
    let mut peak = 0.0f32;
    let mut mono = Vec::new();

    let (mut bmin, mut bmax, mut bsq, mut bframes) = (f32::MAX, f32::MIN, 0.0f64, 0usize);
    let mut acc = 0.0f32;
    let mut ch = 0usize;
    let mut frames: u64 = 0;
    for s in decoder {
        let s = s;
        peak = peak.max(s.abs());
        acc += s;
        ch += 1;
        if ch < channels {
            continue;
        }
        let v = acc / channels as f32;
        acc = 0.0;
        ch = 0;
        frames += 1;
        if mono.len() < MONO_SECS * sample_rate as usize {
            mono.push(v);
        }
        bmin = bmin.min(v);
        bmax = bmax.max(v);
        bsq += (v as f64) * (v as f64);
        bframes += 1;
        if bframes == block_frames {
            min.push(bmin);
            max.push(bmax);
            rms.push((bsq / bframes as f64).sqrt() as f32);
            (bmin, bmax, bsq, bframes) = (f32::MAX, f32::MIN, 0.0, 0);
        }
    }
    if bframes > 0 {
        min.push(bmin);
        max.push(bmax);
        rms.push((bsq / bframes as f64).sqrt() as f32);
    }
    if frames == 0 {
        return Err(format!("{} has no audio", path.display()));
    }
    let peaks = Peaks {
        min,
        max,
        rms,
        duration: frames as f64 / sample_rate as f64,
        sample_rate,
        channels: channels as u16,
        peak,
    };
    Ok((peaks, mono))
}
