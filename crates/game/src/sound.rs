//! Routes game feedback to the SID audio engine. Shells own the audio device.

pub use audio::{Audio, MixerSettings, Sfx, Track};

use crate::feedback::{Cue, Feedback, Tune};

pub fn sfx(c: Cue) -> Sfx {
    match c {
        Cue::Spawn => Sfx::Spawn,
        Cue::Select => Sfx::Select,
        Cue::Assign => Sfx::Assign,
        Cue::Denied => Sfx::Denied,
        Cue::Dig => Sfx::Dig,
        Cue::Tunnel => Sfx::Tunnel,
        Cue::Plank => Sfx::Plank,
        Cue::SpringPlace => Sfx::SpringPlace,
        Cue::SpringLaunch => Sfx::SpringLaunch,
        Cue::Stop => Sfx::Stop,
        Cue::Release => Sfx::Release,
        Cue::Freeze => Sfx::Freeze,
        Cue::Splat => Sfx::Splat,
        Cue::Drown => Sfx::Drown,
        Cue::Saved => Sfx::Saved,
        Cue::Shrug => Sfx::Shrug,
        Cue::GlideOpen => Sfx::GlideOpen,
        Cue::ClimbOver => Sfx::ClimbOver,
        Cue::Click => Sfx::Click,
        Cue::Explode => Sfx::Explode,
        Cue::Countdown => Sfx::Countdown,
        Cue::Nuke => Sfx::Nuke,
        Cue::PlankLow => Sfx::PlankLow,
        Cue::Star => Sfx::Star,
    }
}

pub fn track(t: Tune) -> Track {
    match t {
        Tune::Title => Track::Title,
        Tune::Level(n) => Track::LEVELS[n as usize % Track::LEVELS.len()],
        Tune::Win => Track::Win,
        Tune::Lose => Track::Lose,
    }
}

/// Plays a sound or music event. Haptic events are ignored here.
pub fn play(a: &mut Audio, f: Feedback) {
    match f {
        Feedback::Sound(c) => {
            a.play_sfx(sfx(c));
        }
        Feedback::Music(t) => a.play_music(track(t)),
        Feedback::Haptic(_) => {}
    }
}

