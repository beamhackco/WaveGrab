//! Tempo and musical key, estimated from the finished file by the stratum-dsp crate.

use serde::{Deserialize, Serialize};
use std::sync::Mutex;

/// Below this the key is shown with a question mark. The crate's estimate of how likely the
/// key is to be right is known to be optimistic under 0.4.
const SURE_KEY: f32 = 0.4;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Music {
    /// None when there's no clear beat.
    pub bpm: Option<f32>,
    /// "Am", "F#". None when there's nothing tonal to go by.
    pub key: Option<String>,
    /// The same key on the Camelot wheel: "8A".
    pub camelot: Option<String>,
    /// Estimated chance that the key is right, 0..1.
    pub key_confidence: f32,
}

impl Music {
    const NONE: Music = Music { bpm: None, key: None, camelot: None, key_confidence: 0.0 };

    /// "142 BPM", or "92.5 BPM" when it isn't close to a whole number.
    pub fn bpm_text(&self) -> Option<String> {
        let bpm = self.bpm?;
        Some(if (bpm - bpm.round()).abs() < 0.15 {
            format!("{bpm:.0} BPM")
        } else {
            format!("{bpm:.1} BPM")
        })
    }

    pub fn key_text(&self) -> Option<String> {
        let key = self.key.as_ref()?;
        Some(if self.key_is_sure() { key.clone() } else { format!("{key}?") })
    }

    pub fn key_is_sure(&self) -> bool {
        self.key_confidence >= SURE_KEY
    }
}

/// Estimate tempo and key from mono samples. Never fails: what can't be found is None.
pub fn detect(mono: &[f32], sample_rate: u32) -> Music {
    // Analyzing several tracks at once is about ten times slower per track on Windows
    // (a known limit of the crate), so they take turns.
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());

    let found = std::panic::catch_unwind(|| {
        stratum_dsp::analyze_audio(mono, sample_rate, &stratum_dsp::AnalysisConfig::default())
    });
    let Ok(Ok(r)) = found else { return Music::NONE };
    Music {
        bpm: (r.bpm.is_finite() && r.bpm > 0.0).then_some(r.bpm),
        key: r.key.map(|k| k.name()),
        camelot: r.key.map(|k| k.alphanumeric()),
        key_confidence: r.key_confidence,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44_100;

    /// `bpm` kicks over a I-IV-V-I progression rooted at `root` Hz, one chord a bar.
    fn song(bpm: f32, root: f32, minor: bool) -> Vec<f32> {
        let third = if minor { 3.0 } else { 4.0 };
        let beat = 60.0 / bpm;
        (0..RATE as usize * 40)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let chord = [0.0, 5.0, 7.0, 0.0][(t / (beat * 4.0)) as usize % 4];
                let pads: f32 = [0.0, third, 7.0]
                    .iter()
                    .map(|n| (std::f32::consts::TAU * root * 2f32.powf((chord + n) / 12.0) * t).sin())
                    .sum();
                let since = t % beat;
                let kick = (std::f32::consts::TAU * 55.0 * since).sin() * (-since * 30.0).exp();
                0.08 * pads + 0.7 * kick
            })
            .collect()
    }

    #[test]
    fn tempo_and_tonic() {
        let m = detect(&song(128.0, 261.63, false), RATE);
        assert!((m.bpm.unwrap() - 128.0).abs() < 1.0, "{m:?}");
        assert_eq!(m.key.as_deref(), Some("C"), "{m:?}");
        assert_eq!(m.camelot.as_deref(), Some("8B"));

        let m = detect(&song(100.0, 220.0, true), RATE);
        assert!((m.bpm.unwrap() - 100.0).abs() < 1.0, "{m:?}");
        assert_eq!(m.key.as_deref(), Some("Am"), "{m:?}");
    }

    #[test]
    fn nothing_to_find() {
        assert_eq!(detect(&[], RATE), Music::NONE);
        assert_eq!(detect(&[0.0; 100], RATE), Music::NONE);
        assert_eq!(detect(&vec![0.0; RATE as usize * 20], RATE).bpm, None);
    }

    #[test]
    fn text() {
        let mut m = Music { bpm: Some(141.93), key: Some("F#m".into()), camelot: None, key_confidence: 0.7 };
        assert_eq!(m.bpm_text().as_deref(), Some("142 BPM"));
        assert_eq!(m.key_text().as_deref(), Some("F#m"));
        (m.bpm, m.key_confidence) = (Some(92.5), 0.2);
        assert_eq!(m.bpm_text().as_deref(), Some("92.5 BPM"));
        assert_eq!(m.key_text().as_deref(), Some("F#m?"));
    }

    #[test]
    fn library_from_before_still_loads() {
        let old = r#"{"title":"a","artist":"b","path":"c","origin":"d","format_desc":"e","source_desc":null,"matched":null,"added":1}"#;
        let e: crate::library::Entry = serde_json::from_str(old).unwrap();
        assert_eq!(e.music, None);
    }
}
