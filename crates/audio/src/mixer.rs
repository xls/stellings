//! Output mixer: master, music and sfx buses with smooth gain changes and a
//! soft-knee peak limiter on the master bus.

use serde::{Deserialize, Serialize};

/// Volume and mute state of one bus.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BusSettings {
    /// Volume 0.0..=1.0. The applied gain is `volume * volume`, which is
    /// closer to perceived loudness than a linear gain.
    pub volume: f32,
    pub muted: bool,
}

impl Default for BusSettings {
    fn default() -> Self {
        BusSettings { volume: 1.0, muted: false }
    }
}

impl BusSettings {
    pub fn new(volume: f32) -> Self {
        BusSettings { volume, muted: false }
    }

    fn gain(&self) -> f32 {
        if self.muted {
            0.0
        } else {
            let v = if self.volume.is_finite() { self.volume.clamp(0.0, 1.0) } else { 0.0 };
            v * v
        }
    }
}

/// Mixer settings the game can save and restore.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MixerSettings {
    pub master: BusSettings,
    pub music: BusSettings,
    pub sfx: BusSettings,
}

impl Default for MixerSettings {
    fn default() -> Self {
        MixerSettings {
            master: BusSettings::new(1.0),
            music: BusSettings::new(0.8),
            sfx: BusSettings::new(0.9),
        }
    }
}

/// Fixed level trims that balance the two SID outputs.
const MUSIC_TRIM: f32 = 1.0;
const SFX_TRIM: f32 = 1.2;

/// Limiter knee start and ceiling.
const KNEE: f32 = 0.7;
const CEILING: f32 = 0.95;

#[derive(Clone, Debug)]
pub struct Mixer {
    settings: MixerSettings,
    target_music: f32,
    target_sfx: f32,
    gain_music: f32,
    gain_sfx: f32,
    smooth: f32,
    env: f32,
    release: f32,
}

impl Mixer {
    pub fn new(sample_rate: u32, settings: MixerSettings) -> Self {
        let mut m = Mixer {
            settings,
            target_music: 0.0,
            target_sfx: 0.0,
            gain_music: 0.0,
            gain_sfx: 0.0,
            smooth: 0.0,
            env: 0.0,
            release: 0.0,
        };
        m.set_sample_rate(sample_rate);
        m.set_settings(settings);
        m.gain_music = m.target_music;
        m.gain_sfx = m.target_sfx;
        m
    }

    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        let sr = sample_rate.max(8000) as f32;
        // 20 ms gain smoothing, 150 ms limiter release.
        self.smooth = 1.0 - (-1.0 / (0.020 * sr)).exp();
        self.release = (-1.0 / (0.150 * sr)).exp();
    }

    pub fn settings(&self) -> MixerSettings {
        self.settings
    }

    /// Apply new settings. The gains glide to the new values over about 20 ms.
    pub fn set_settings(&mut self, s: MixerSettings) {
        self.settings = s;
        let master = s.master.gain();
        self.target_music = master * s.music.gain() * MUSIC_TRIM;
        self.target_sfx = master * s.sfx.gain() * SFX_TRIM;
    }

    /// Mix one music and one sfx sample into the limited master output.
    #[inline]
    pub fn process(&mut self, music: f32, sfx: f32) -> f32 {
        self.gain_music += (self.target_music - self.gain_music) * self.smooth;
        self.gain_sfx += (self.target_sfx - self.gain_sfx) * self.smooth;
        let x = music * self.gain_music + sfx * self.gain_sfx;
        let a = x.abs();
        if a > self.env {
            self.env = a;
        } else {
            self.env = a + (self.env - a) * self.release;
        }
        let g = if self.env <= KNEE {
            1.0
        } else {
            // Soft knee: output level approaches CEILING smoothly.
            let over = self.env - KNEE;
            let range = CEILING - KNEE;
            let out = KNEE + range * (over / range).tanh();
            out / self.env
        };
        (x * g).clamp(-CEILING, CEILING)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limiter_holds_ceiling() {
        let mut m = Mixer::new(48_000, MixerSettings::default());
        for i in 0..48_000 {
            let x = if i % 2 == 0 { 3.0 } else { -3.0 };
            let y = m.process(x, x);
            assert!(y.abs() <= CEILING + 1e-6);
        }
    }

    #[test]
    fn gain_changes_are_smooth() {
        let mut m = Mixer::new(48_000, MixerSettings::default());
        let mut s = MixerSettings::default();
        s.music.muted = true;
        m.set_settings(s);
        let mut prev = m.process(0.3, 0.0);
        for _ in 0..4800 {
            let y = m.process(0.3, 0.0);
            assert!((y - prev).abs() < 0.01, "step too large");
            prev = y;
        }
        assert!(prev.abs() < 0.01);
    }
}
