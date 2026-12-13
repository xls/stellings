//! Saved progress and settings. Shells hand the game a `Storage`; without one, everything lives in memory.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::sound::MixerSettings;

/// Key-value text store owned by the platform shell.
pub trait Storage {
    fn load(&self, key: &str) -> Option<String>;
    fn save(&mut self, key: &str, value: &str);
}

/// One file per key, `<key>.json`, in a folder. Creates the folder on the first save.
pub struct FileStorage {
    dir: PathBuf,
}

impl FileStorage {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    fn path(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.json"))
    }
}

impl Storage for FileStorage {
    fn load(&self, key: &str) -> Option<String> {
        std::fs::read_to_string(self.path(key)).ok()
    }

    fn save(&mut self, key: &str, value: &str) {
        let path = self.path(key);
        let tmp = self.dir.join(format!("{key}.json.tmp"));
        let result = std::fs::create_dir_all(&self.dir)
            .and_then(|_| std::fs::write(&tmp, value))
            .and_then(|_| std::fs::rename(&tmp, &path));
        if let Err(e) = result {
            eprintln!("save {}: {e}", path.display());
        }
    }
}

pub(crate) const PROGRESS_KEY: &str = "progress";
pub(crate) const SETTINGS_KEY: &str = "settings";
/// Tip ids in `Progress::tips`.
pub(crate) const TIP_PAUSE: &str = "jobs-while-paused";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LevelRecord {
    pub cleared: bool,
    /// Most walkers saved in one attempt.
    pub best: u32,
}

/// Player progress, keyed by level name so that new or reordered levels keep their records.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub levels: BTreeMap<String, LevelRecord>,
    /// Job keys (as in level files) whose introduction card the player has seen.
    pub seen_jobs: Vec<String>,
    /// One-time tips already shown.
    pub tips: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Music volume, 0..=1.
    pub music: f32,
    /// Sound effects volume, 0..=1.
    pub effects: f32,
    pub muted: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let m = MixerSettings::default();
        Self { music: m.music.volume, effects: m.sfx.volume, muted: false }
    }
}

impl Settings {
    pub fn mixer(&self) -> MixerSettings {
        let clamp = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 1.0 };
        let mut m = MixerSettings::default();
        m.master.muted = self.muted;
        m.music.volume = clamp(self.music);
        m.sfx.volume = clamp(self.effects);
        m
    }
}

/// Parses saved JSON. Missing or corrupt data gives the defaults.
pub(crate) fn parse<T: Default + for<'de> Deserialize<'de>>(text: Option<String>) -> T {
    text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}
