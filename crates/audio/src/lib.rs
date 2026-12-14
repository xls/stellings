//! Game audio: a SID-chip emulator, a tracker-style player, original music
//! and a sound-effect set.
//!
//! Two emulated SID chips run side by side. The music SID keeps all three
//! voices for the music. The effects SID plays sound effects on its own three
//! voices with simple voice stealing. A `Mixer` combines both through music,
//! sfx and master buses with a soft limiter.
//!
//! The core has no platform audio dependency and builds for any target,
//! including wasm32, iOS and Android. The optional `device` feature adds
//! `start_output`, which plays an `Audio` through cpal on the default output
//! device (WASAPI, CoreAudio, ALSA, AAudio or WebAudio).

pub mod mixer;
pub mod music;
pub mod sfx;
pub mod sid;
pub mod tracker;

#[cfg(feature = "device")]
pub mod device;
#[cfg(feature = "device")]
pub use device::{start_output, OutputHandle};

pub use mixer::{BusSettings, Mixer, MixerSettings};

use sid::Sid;
use tracker::{MusicPlayer, SfxPlayer, Song};

/// Music tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Track {
    Title,
    Level1,
    Level2,
    Level3,
    Level4,
    Level5,
    Level6,
    Level7,
    Level8,
    Level9,
    Level10,
    Win,
    Lose,
}

impl Track {
    /// All tracks, in declaration order.
    pub const ALL: [Track; 13] = [
        Track::Title,
        Track::Level1,
        Track::Level2,
        Track::Level3,
        Track::Level4,
        Track::Level5,
        Track::Level6,
        Track::Level7,
        Track::Level8,
        Track::Level9,
        Track::Level10,
        Track::Win,
        Track::Lose,
    ];

    /// The ten level songs, in play order.
    pub const LEVELS: [Track; 10] = [
        Track::Level1,
        Track::Level2,
        Track::Level3,
        Track::Level4,
        Track::Level5,
        Track::Level6,
        Track::Level7,
        Track::Level8,
        Track::Level9,
        Track::Level10,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Track::Title => "title",
            Track::Level1 => "level1",
            Track::Level2 => "level2",
            Track::Level3 => "level3",
            Track::Level4 => "level4",
            Track::Level5 => "level5",
            Track::Level6 => "level6",
            Track::Level7 => "level7",
            Track::Level8 => "level8",
            Track::Level9 => "level9",
            Track::Level10 => "level10",
            Track::Win => "win",
            Track::Lose => "lose",
        }
    }

    /// True for tracks that loop forever. Win and Lose play once.
    pub fn loops(self) -> bool {
        !matches!(self, Track::Win | Track::Lose)
    }

    fn def(self) -> &'static tracker::SongDef {
        match self {
            Track::Title => &music::TITLE,
            Track::Level1 => &music::LEVEL1,
            Track::Level2 => &music::LEVEL2,
            Track::Level3 => &music::LEVEL3,
            Track::Level4 => &music::LEVEL4,
            Track::Level5 => &music::LEVEL5,
            Track::Level6 => &music::LEVEL6,
            Track::Level7 => &music::LEVEL7,
            Track::Level8 => &music::LEVEL8,
            Track::Level9 => &music::LEVEL9,
            Track::Level10 => &music::LEVEL10,
            Track::Win => &music::WIN,
            Track::Lose => &music::LOSE,
        }
    }
}

/// Sound effects.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sfx {
    Spawn,
    Select,
    Assign,
    Denied,
    Dig,
    Tunnel,
    Plank,
    SpringPlace,
    SpringLaunch,
    Stop,
    Freeze,
    Splat,
    Drown,
    Saved,
    Shrug,
    GlideOpen,
    ClimbOver,
    Click,
    Explode,
    Countdown,
    Nuke,
    Release,
    /// Soft tick for each of a ramp builder's last planks.
    PlankLow,
    /// A star earned at the end of a level.
    Star,
}

impl Sfx {
    pub const ALL: [Sfx; 24] = [
        Sfx::Spawn,
        Sfx::Select,
        Sfx::Assign,
        Sfx::Denied,
        Sfx::Dig,
        Sfx::Tunnel,
        Sfx::Plank,
        Sfx::SpringPlace,
        Sfx::SpringLaunch,
        Sfx::Stop,
        Sfx::Freeze,
        Sfx::Splat,
        Sfx::Drown,
        Sfx::Saved,
        Sfx::Shrug,
        Sfx::GlideOpen,
        Sfx::ClimbOver,
        Sfx::Click,
        Sfx::Explode,
        Sfx::Countdown,
        Sfx::Nuke,
        Sfx::Release,
        Sfx::PlankLow,
        Sfx::Star,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Sfx::Spawn => "spawn",
            Sfx::Select => "select",
            Sfx::Assign => "assign",
            Sfx::Denied => "denied",
            Sfx::Dig => "dig",
            Sfx::Tunnel => "tunnel",
            Sfx::Plank => "plank",
            Sfx::SpringPlace => "spring_place",
            Sfx::SpringLaunch => "spring_launch",
            Sfx::Stop => "stop",
            Sfx::Freeze => "freeze",
            Sfx::Splat => "splat",
            Sfx::Drown => "drown",
            Sfx::Saved => "saved",
            Sfx::Shrug => "shrug",
            Sfx::GlideOpen => "glide_open",
            Sfx::ClimbOver => "climb_over",
            Sfx::Click => "click",
            Sfx::Explode => "explode",
            Sfx::Countdown => "countdown",
            Sfx::Nuke => "nuke",
            Sfx::Release => "release",
            Sfx::PlankLow => "plank_low",
            Sfx::Star => "star",
        }
    }

    /// Voice priority: a new effect only takes a busy voice whose priority is not higher.
    /// 3 = outcome and error cues, 2 = actions, 1 = repetitive work and ticks.
    pub fn priority(self) -> u8 {
        match self {
            Sfx::Saved | Sfx::Splat | Sfx::Denied | Sfx::Freeze | Sfx::Drown | Sfx::Nuke | Sfx::Star => 3,
            Sfx::Dig | Sfx::Tunnel | Sfx::Plank | Sfx::Countdown | Sfx::Spawn => 1,
            _ => 2,
        }
    }

    /// Minimum time between two starts of this effect, in 50 Hz frames. Faster repeats are dropped.
    pub fn min_gap_frames(self) -> u8 {
        match self {
            Sfx::Dig | Sfx::Plank | Sfx::PlankLow => 6,
            Sfx::Tunnel => 8,
            Sfx::Countdown => 10,
            Sfx::Explode | Sfx::Splat | Sfx::Saved | Sfx::Drown => 3,
            Sfx::Click | Sfx::Select | Sfx::Assign | Sfx::Denied | Sfx::Nuke => 0,
            _ => 2,
        }
    }
}

/// PAL frame rate of the players.
const FRAME_HZ: f64 = 50.0;

/// The complete audio engine: music SID, effects SID, players and mixer.
///
/// `Audio` is `Send`. Share it with an audio thread as `Arc<Mutex<Audio>>`.
/// `render` does not allocate.
pub struct Audio {
    sample_rate: u32,
    music_sid: Sid,
    sfx_sid: Sid,
    music: MusicPlayer,
    sfx: SfxPlayer,
    songs: Vec<Song>,
    current: Option<Track>,
    mixer: Mixer,
    samples_per_frame: f64,
    frame_countdown: f64,
}

fn _assert_send() {
    fn is_send<T: Send>() {}
    is_send::<Audio>();
}

impl Audio {
    /// Create the engine for output at `sample_rate` Hz.
    pub fn new(sample_rate: u32) -> Self {
        let sample_rate = sample_rate.max(8000);
        let songs = Track::ALL
            .iter()
            .map(|t| Song::compile(t.def()).unwrap_or_else(|e| panic!("song {:?}: {e}", t)))
            .collect();
        let mut music_sid = Sid::new(sample_rate);
        music_sid.write(0x18, 0x0f);
        let mut sfx_sid = Sid::new(sample_rate);
        let sfx = SfxPlayer::new(&sfx::SFX);
        sfx.init(&mut sfx_sid);
        Audio {
            sample_rate,
            music_sid,
            sfx_sid,
            music: MusicPlayer::new(&music::INSTRUMENTS),
            sfx,
            songs,
            current: None,
            mixer: Mixer::new(sample_rate, MixerSettings::default()),
            samples_per_frame: sample_rate as f64 / FRAME_HZ,
            frame_countdown: 0.0,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Change the output rate (for example to match the device). Playback continues.
    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        let sample_rate = sample_rate.max(8000);
        self.sample_rate = sample_rate;
        self.music_sid.set_sample_rate(sample_rate);
        self.sfx_sid.set_sample_rate(sample_rate);
        self.mixer.set_sample_rate(sample_rate);
        self.samples_per_frame = sample_rate as f64 / FRAME_HZ;
        self.frame_countdown = self.frame_countdown.min(self.samples_per_frame);
    }

    /// Start a track from the beginning. If the same track is already
    /// playing, nothing happens.
    pub fn play_music(&mut self, t: Track) {
        if self.current == Some(t) && self.music.is_playing() {
            return;
        }
        let song = &self.songs[t as usize];
        self.music.start(song, &mut self.music_sid);
        self.current = Some(t);
    }

    /// Stop the music with a short release.
    pub fn stop_music(&mut self) {
        self.music.stop(&mut self.music_sid);
        self.current = None;
    }

    /// The track that is playing, if any. A finished jingle returns `None`.
    pub fn current_track(&self) -> Option<Track> {
        if self.music.is_playing() { self.current } else { None }
    }

    pub fn is_music_playing(&self) -> bool {
        self.music.is_playing()
    }

    /// Trigger a sound effect. It starts at once, not at the next frame.
    /// Returns false when it was dropped: repeated too soon (`Sfx::min_gap_frames`) or
    /// every voice busy with a more important effect (`Sfx::priority`).
    pub fn play_sfx(&mut self, s: Sfx) -> bool {
        self.sfx.play(s as usize, s.priority(), s.min_gap_frames(), &mut self.sfx_sid)
    }

    /// True while any sound effect program runs.
    pub fn is_sfx_active(&self) -> bool {
        self.sfx.is_active()
    }

    pub fn mixer_settings(&self) -> MixerSettings {
        self.mixer.settings()
    }

    /// Apply mixer settings. Gain changes glide over about 20 ms.
    pub fn set_mixer_settings(&mut self, s: MixerSettings) {
        self.mixer.set_settings(s);
    }

    /// Fill `out` with interleaved samples for `channels` channels.
    ///
    /// The engine is mono. Each frame of `channels` samples gets the same
    /// value in every channel: `channels = 1` gives mono, `2` gives
    /// interleaved stereo (L, R, L, R, ...), larger counts are also accepted.
    /// A trailing partial frame is filled too. `channels = 0` is treated as 1.
    pub fn render(&mut self, out: &mut [f32], channels: usize) {
        let ch = channels.max(1);
        for frame in out.chunks_mut(ch) {
            if self.frame_countdown <= 0.0 {
                let song = self.current.map(|t| &self.songs[t as usize]);
                if let Some(song) = song {
                    self.music.tick(song, &mut self.music_sid);
                }
                self.sfx.tick(&mut self.sfx_sid);
                self.frame_countdown += self.samples_per_frame;
            }
            self.frame_countdown -= 1.0;
            let m = if self.music.is_playing() || !self.music_sid.is_silent() {
                self.music_sid.sample()
            } else {
                0.0
            };
            let s = if self.sfx.is_active() || !self.sfx_sid.is_silent() {
                self.sfx_sid.sample()
            } else {
                0.0
            };
            let y = self.mixer.process(m, s);
            frame.fill(y);
        }
    }

    /// Length of one pass of a track in seconds (for jingles: the full length
    /// before the release tail).
    pub fn track_seconds(&self, t: Track) -> f64 {
        self.songs[t as usize].frames_one_pass() as f64 / FRAME_HZ
    }

    /// Length of the looping part of a track in seconds, `None` for jingles.
    pub fn track_loop_seconds(&self, t: Track) -> Option<f64> {
        self.songs[t as usize].frames_loop().map(|f| f as f64 / FRAME_HZ)
    }

    /// Number of effect voices running a program (0-3).
    pub fn sfx_voices_active(&self) -> usize {
        self.sfx.active_voices()
    }

    /// Music SID register snapshot, for tests and tools.
    pub fn music_sid(&self) -> &Sid {
        &self.music_sid
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_songs_compile_with_consistent_lengths() {
        for t in Track::ALL {
            let song = Song::compile(t.def()).unwrap();
            for (i, e) in song.order.iter().enumerate() {
                let l0 = song.patterns[e[0].0 as usize].len();
                for (p, _) in e {
                    let l = song.patterns[*p as usize].len();
                    assert_eq!(l, l0, "{:?} order {i}: pattern {p} has {l} rows, voice 1 has {l0}", t);
                }
            }
            // Instruments referenced exist.
            for p in &song.patterns {
                for r in p {
                    if let Some(i) = r.inst {
                        assert!((i as usize) < music::INSTRUMENTS.len(), "{:?}: instrument {i}", t);
                    }
                }
            }
        }
    }

    #[test]
    fn track_durations() {
        let a = Audio::new(44_100);
        for t in Track::ALL {
            let len = a.track_seconds(t);
            match t {
                Track::Title => {
                    let lp = a.track_loop_seconds(t).unwrap();
                    assert!((60.0..=90.0).contains(&lp), "title loop {lp} s");
                }
                Track::Win | Track::Lose => {
                    assert!((3.5..=4.5).contains(&len), "{:?} {len} s", t);
                    assert!(a.track_loop_seconds(t).is_none());
                }
                Track::Level1 | Track::Level2 | Track::Level3 | Track::Level4 => {
                    let lp = a.track_loop_seconds(t).unwrap();
                    assert!((45.0..=90.0).contains(&lp), "{:?} loop {lp} s", t);
                }
                _ => {
                    let lp = a.track_loop_seconds(t).unwrap();
                    assert!((45.0..=75.0).contains(&lp), "{:?} loop {lp} s", t);
                    assert!(len <= 80.0, "{:?} pass {len} s", t);
                }
            }
        }
    }

    #[test]
    fn track_order_matches_enum() {
        for (i, t) in Track::ALL.iter().enumerate() {
            assert_eq!(*t as usize, i);
        }
        assert_eq!(Track::LEVELS.len(), 10);
        assert!(Track::LEVELS.iter().all(|t| t.loops()));
    }

    #[test]
    fn jingles_end() {
        let mut a = Audio::new(22_050);
        a.play_music(Track::Win);
        let mut buf = vec![0.0f32; 22_050];
        for _ in 0..5 {
            a.render(&mut buf, 1);
        }
        assert!(!a.is_music_playing());
        // Tail released: silent after a few more seconds.
        for _ in 0..4 {
            a.render(&mut buf, 1);
        }
        assert!(buf.iter().all(|x| x.abs() < 1e-3));
    }

    #[test]
    fn music_is_audible() {
        let mut a = Audio::new(22_050);
        for t in Track::ALL {
            a.play_music(t);
            let mut buf = vec![0.0f32; 22_050 * 3];
            a.render(&mut buf, 1);
            let peak = buf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(peak > 0.05, "{:?} peak {peak}", t);
            assert!(peak <= 1.0);
        }
    }

    #[test]
    fn voice_stealing_keeps_music() {
        let mut a = Audio::new(22_050);
        a.play_music(Track::Level3);
        let mut buf = vec![0.0f32; 2048];
        a.render(&mut buf, 2);
        let before: Vec<u8> = (0..0x19).map(|r| a.music_sid().read(r)).collect();
        for s in Sfx::ALL {
            a.play_sfx(s);
        }
        for _ in 0..10 {
            a.play_sfx(Sfx::Explode);
            a.play_sfx(Sfx::Dig);
        }
        assert_eq!(a.sfx_voices_active(), 3);
        let after: Vec<u8> = (0..0x19).map(|r| a.music_sid().read(r)).collect();
        assert_eq!(before, after, "sfx must not touch the music SID");
        a.render(&mut buf, 2);
        assert!(a.is_music_playing());
    }

    #[test]
    fn every_sfx_sounds_and_ends() {
        for s in Sfx::ALL {
            let mut a = Audio::new(22_050);
            a.play_sfx(s);
            let mut buf = vec![0.0f32; 22_050 * 3];
            a.render(&mut buf, 1);
            let peak = buf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(peak > 0.02, "{:?} peak {peak}", s);
            assert!(!a.is_sfx_active(), "{:?} still running", s);
        }
    }

    #[test]
    fn sfx_table_matches_enum() {
        assert_eq!(Sfx::ALL.len(), sfx::SFX.len());
        for (i, s) in Sfx::ALL.iter().enumerate() {
            assert_eq!(*s as usize, i);
        }
    }

    #[test]
    fn repetitive_cues_do_not_cut_important_ones() {
        let mut a = Audio::new(22_050);
        let mut buf = vec![0.0f32; 441];
        assert!(a.play_sfx(Sfx::Saved));
        assert!(a.play_sfx(Sfx::Splat));
        assert!(a.play_sfx(Sfx::Denied));
        // a storm of digs and ticks while they play (the shortest lasts 16 frames) finds no voice
        for _ in 0..12 {
            a.play_sfx(Sfx::Dig);
            a.play_sfx(Sfx::Countdown);
            a.play_sfx(Sfx::Tunnel);
            a.render(&mut buf, 1);
        }
        let ids: Vec<_> = a.sfx.voices().iter().flatten().copied().collect();
        assert_eq!(ids.len(), 3);
        for s in [Sfx::Saved, Sfx::Splat, Sfx::Denied] {
            assert!(ids.contains(&(s as usize)), "{:?} was cut", s);
        }
    }

    #[test]
    fn repeated_dig_is_rate_limited() {
        let mut a = Audio::new(22_050);
        // 441 samples = one 50 Hz frame at 22050 Hz
        let mut buf = vec![0.0f32; 441];
        let mut started = 0;
        for _ in 0..50 {
            if a.play_sfx(Sfx::Dig) {
                started += 1;
            }
            a.render(&mut buf, 1);
        }
        // one second of attempts every frame: at most one start per gap
        let max = 50 / Sfx::Dig.min_gap_frames() as usize + 1;
        assert!(started <= max && started >= max - 1, "started {started}, max {max}");
    }

    #[test]
    fn render_handles_channel_counts() {
        let mut a = Audio::new(48_000);
        a.play_music(Track::Title);
        for ch in [0usize, 1, 2, 3, 6] {
            let mut buf = vec![0.0f32; 1001];
            a.render(&mut buf, ch);
            if ch >= 2 {
                for f in buf.chunks_exact(ch) {
                    assert!(f.iter().all(|x| *x == f[0]));
                }
            }
        }
    }

    #[test]
    fn mixer_settings_roundtrip() {
        let mut a = Audio::new(44_100);
        let mut s = a.mixer_settings();
        s.music.volume = 0.3;
        s.sfx.muted = true;
        a.set_mixer_settings(s);
        assert_eq!(a.mixer_settings(), s);
    }
}
