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

/// Current save format. 1 had no version field; 2 added the version and `LevelRecord::all`;
/// 3 added `Settings::reduce_motion`.
pub const SAVE_VERSION: u32 = 3;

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
    /// Replay goal: won with at least the level's star target saved.
    pub all: bool,
}

/// Saves without a version field come from format 1.
fn unversioned() -> u32 {
    1
}

/// Player progress, keyed by level name so that new or reordered levels keep their records.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    #[serde(default = "unversioned")]
    pub version: u32,
    pub levels: BTreeMap<String, LevelRecord>,
    /// Job keys (as in level files) whose introduction card the player has seen.
    pub seen_jobs: Vec<String>,
    /// One-time tips already shown.
    pub tips: Vec<String>,
}

impl Default for Progress {
    fn default() -> Self {
        Self { version: SAVE_VERSION, levels: BTreeMap::new(), seen_jobs: Vec::new(), tips: Vec::new() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(default = "unversioned")]
    pub version: u32,
    /// Music volume, 0..=1.
    pub music: f32,
    /// Sound effects volume, 0..=1.
    pub effects: f32,
    pub muted: bool,
    /// No screen shake, no camera eases, only small confetti bursts.
    pub reduce_motion: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let m = MixerSettings::default();
        Self { version: SAVE_VERSION, music: m.music.volume, effects: m.sfx.volume, muted: false, reduce_motion: false }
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

/// Saved data with a format version.
pub(crate) trait Versioned {
    fn version(&self) -> u32;
    /// Brings data from an older format up to `SAVE_VERSION`.
    fn migrate(&mut self);
}

impl Versioned for Progress {
    fn version(&self) -> u32 {
        self.version
    }
    fn migrate(&mut self) {
        // 1 -> 2: `LevelRecord::all` defaults to false; the game marks it from `best` once levels load
        self.version = self.version.max(SAVE_VERSION);
    }
}

impl Versioned for Settings {
    fn version(&self) -> u32 {
        self.version
    }
    fn migrate(&mut self) {
        // 2 -> 3: `reduce_motion` defaults to off
        self.version = self.version.max(SAVE_VERSION);
    }
}

/// Most backup copies kept per key.
const MAX_BACKUPS: u32 = 5;

/// Key of backup copy `n` of `key`.
pub(crate) fn backup_key(key: &str, n: u32) -> String {
    format!("{key}-backup-{n}")
}

/// Keeps `text` under a free backup key, unless an identical backup exists. When every slot is
/// taken, the last one is replaced.
fn backup(st: &mut dyn Storage, key: &str, text: &str) {
    for n in 1..=MAX_BACKUPS {
        let k = backup_key(key, n);
        match st.load(&k) {
            Some(old) if old == text => return,
            Some(_) if n < MAX_BACKUPS => continue,
            _ => {
                st.save(&k, text);
                return;
            }
        }
    }
}

/// Loads and migrates saved data. Missing data gives the defaults. Unreadable data, or data from a
/// newer format, is copied to a backup key first, so a later save does not destroy it.
pub(crate) fn load<T: Default + Versioned + for<'de> Deserialize<'de>>(st: &mut dyn Storage, key: &str) -> T {
    let Some(text) = st.load(key) else { return T::default() };
    match serde_json::from_str::<T>(&text) {
        Ok(mut v) => {
            if v.version() > SAVE_VERSION {
                backup(st, key, &text);
            }
            v.migrate();
            v
        }
        Err(_) => {
            if !text.trim().is_empty() {
                backup(st, key, &text);
            }
            T::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Mem(HashMap<String, String>);

    impl Storage for Mem {
        fn load(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn save(&mut self, key: &str, value: &str) {
            self.0.insert(key.to_string(), value.to_string());
        }
    }

    #[test]
    fn old_saves_migrate() {
        let mut st = Mem::default();
        st.save(PROGRESS_KEY, r#"{"levels":{"Soft Ground":{"cleared":true,"best":9}},"seen_jobs":["dig"]}"#);
        st.save(SETTINGS_KEY, r#"{"music":0.5,"effects":0.25,"muted":true}"#);
        let p: Progress = load(&mut st, PROGRESS_KEY);
        assert_eq!(p.version, SAVE_VERSION);
        let r = &p.levels["Soft Ground"];
        assert!(r.cleared && r.best == 9 && !r.all);
        assert_eq!(p.seen_jobs, ["dig"]);
        let s: Settings = load(&mut st, SETTINGS_KEY);
        assert_eq!(s.version, SAVE_VERSION);
        assert!(s.muted && s.music == 0.5 && !s.reduce_motion);
        assert!(st.0.keys().all(|k| !k.contains("backup")), "readable saves need no backup");
    }

    #[test]
    fn unreadable_saves_are_kept() {
        let mut st = Mem::default();
        st.save(PROGRESS_KEY, "{\"levels\": oops");
        let p: Progress = load(&mut st, PROGRESS_KEY);
        assert!(p.levels.is_empty());
        assert_eq!(st.load(&backup_key(PROGRESS_KEY, 1)).as_deref(), Some("{\"levels\": oops"));
        // loading the same text again does not make a second copy
        let _: Progress = load(&mut st, PROGRESS_KEY);
        assert!(st.load(&backup_key(PROGRESS_KEY, 2)).is_none());
        // different broken text goes to the next slot
        st.save(PROGRESS_KEY, "garbage");
        let _: Progress = load(&mut st, PROGRESS_KEY);
        assert_eq!(st.load(&backup_key(PROGRESS_KEY, 2)).as_deref(), Some("garbage"));
    }

    #[test]
    fn newer_saves_are_backed_up() {
        let mut st = Mem::default();
        let text = r#"{"version":99,"levels":{},"future":1}"#;
        st.save(PROGRESS_KEY, text);
        let p: Progress = load(&mut st, PROGRESS_KEY);
        assert_eq!(p.version, 99);
        assert_eq!(st.load(&backup_key(PROGRESS_KEY, 1)).as_deref(), Some(text));
    }

    #[test]
    fn version_2_settings_keep_their_values() {
        let mut st = Mem::default();
        st.save(SETTINGS_KEY, r#"{"version":2,"music":0.3,"effects":0.7,"muted":false}"#);
        let s: Settings = load(&mut st, SETTINGS_KEY);
        assert_eq!(s.version, SAVE_VERSION);
        assert!(s.music == 0.3 && s.effects == 0.7 && !s.reduce_motion);
        let text = serde_json::to_string(&Settings { reduce_motion: true, ..s }).unwrap();
        st.save(SETTINGS_KEY, &text);
        let s: Settings = load(&mut st, SETTINGS_KEY);
        assert!(s.reduce_motion);
    }

    #[test]
    fn fresh_saves_have_the_current_version() {
        let text = serde_json::to_string(&Progress::default()).unwrap();
        assert!(text.contains(&format!("\"version\":{SAVE_VERSION}")));
    }
}
