//! Events the game asks the platform to play: sounds, music and haptics.
//! Shells drain them each frame with `Game::drain_feedback` and route them to audio and vibration.

/// Sound effect cues.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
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
    Release,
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
    /// Soft tick for each of a ramp builder's last planks.
    PlankLow,
    /// A star earned at the end of a level.
    Star,
}

/// Music to play. `Level(n)` picks one of the in-game loops, n in 0..4.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tune {
    Title,
    Level(u8),
    Win,
    Lose,
}

/// Haptic patterns, mapped by each shell to the platform's own feedback styles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Haptic {
    /// Picking an item in a list or bar.
    Selection,
    Light,
    Medium,
    Heavy,
    Success,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Feedback {
    Sound(Cue),
    Music(Tune),
    Haptic(Haptic),
}
