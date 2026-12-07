//! Preview playback with rodio. The audio device is opened on first use.

use std::fs::File;
use std::path::Path;
use std::time::Duration;

pub struct AudioPlayer {
    device: Option<rodio::MixerDeviceSink>,
    player: Option<rodio::Player>,
    /// Which job is loaded.
    pub current: Option<u64>,
    /// Slider position, 0..1.
    volume: f32,
}

/// Slider position to amplitude. Squared, so the slider feels even to the ear:
/// 50 % is about -12 dB rather than a barely quieter -6 dB.
fn gain(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    v * v
}

impl AudioPlayer {
    pub fn new(volume: f32) -> Self {
        AudioPlayer { device: None, player: None, current: None, volume: volume.clamp(0.0, 1.0) }
    }

    pub fn set_volume(&mut self, v: f32) {
        self.volume = v.clamp(0.0, 1.0);
        if let Some(p) = &self.player {
            p.set_volume(gain(self.volume));
        }
    }

    pub fn play(&mut self, job: u64, path: &Path, from: f64) -> Result<(), String> {
        self.stop();
        if self.device.is_none() {
            let mut d = rodio::DeviceSinkBuilder::open_default_sink().map_err(|e| format!("audio output: {e}"))?;
            d.log_on_drop(false);
            self.device = Some(d);
        }
        let device = self.device.as_ref().unwrap();
        let file = File::open(path).map_err(|e| e.to_string())?;
        let source = rodio::Decoder::try_from(file).map_err(|e| e.to_string())?;
        let player = rodio::Player::connect_new(device.mixer());
        player.set_volume(gain(self.volume));
        player.append(source);
        if from > 0.01 {
            let _ = player.try_seek(Duration::from_secs_f64(from));
        }
        player.play();
        self.player = Some(player);
        self.current = Some(job);
        Ok(())
    }

    pub fn seek(&mut self, to: f64) {
        if let Some(p) = &self.player {
            let _ = p.try_seek(Duration::from_secs_f64(to.max(0.0)));
        }
    }

    pub fn toggle_pause(&mut self) {
        if let Some(p) = &self.player {
            if p.is_paused() { p.play() } else { p.pause() }
        }
    }

    pub fn stop(&mut self) {
        if let Some(p) = self.player.take() {
            p.stop();
        }
        self.current = None;
    }

    pub fn is_paused(&self) -> bool {
        self.player.as_ref().is_none_or(|p| p.is_paused())
    }

    pub fn position(&self) -> Option<f64> {
        self.player.as_ref().map(|p| p.get_pos().as_secs_f64())
    }

    /// Call every frame: forgets the track once it has played to the end.
    pub fn poll(&mut self) {
        if self.player.as_ref().is_some_and(|p| p.empty()) {
            self.player = None;
            self.current = None;
        }
    }
}
