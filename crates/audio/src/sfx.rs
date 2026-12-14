//! Sound effect programs for the effects SID.
//!
//! Each effect is an ADSR plus a list of steps (see `tracker::SfxStep`).
//! `note` 0 continues the previous frequency without a retrigger, `pw` 0
//! keeps the previous pulse width. `ctrl` includes the gate bit (0x01).
//! Frequency reference: note 48 (C-4) = 4460, note 60 = 8920, note 72 = 17840.

use crate::tracker::{SfxDef, SfxStep};

const fn s(frames: u8, ctrl: u8, note: u8, slide: i16, pw: u16) -> SfxStep {
    SfxStep { frames, ctrl, note, slide, pw }
}

const TRI: u8 = 0x11;
const SAW: u8 = 0x21;
const PUL: u8 = 0x41;
const NOI: u8 = 0x81;
const TRI_OFF: u8 = 0x10;
const PUL_OFF: u8 = 0x40;
const NOI_OFF: u8 = 0x80;
const SAW_OFF: u8 = 0x20;

/// Effect table, in the same order as `crate::Sfx`.
pub static SFX: [SfxDef; 24] = [
    // Spawn: portal whoosh, noise swelling up then falling away
    SfxDef {
        ad: 0x8a,
        sr: 0xa8,
        steps: &[s(10, NOI, 40, 1500, 0), s(12, NOI, 0, -1200, 0), s(10, NOI_OFF, 0, -500, 0)],
    },
    // Select: two quick rising squares
    SfxDef {
        ad: 0x00,
        sr: 0xf6,
        steps: &[s(2, PUL, 72, 0, 0x400), s(3, PUL, 79, 0, 0), s(6, PUL_OFF, 0, 0, 0)],
    },
    // Assign: rising blip
    SfxDef {
        ad: 0x00,
        sr: 0xa7,
        steps: &[s(4, PUL, 64, 400, 0x600), s(6, PUL_OFF, 0, 400, 0)],
    },
    // Denied: low buzz, two falling notes
    SfxDef {
        ad: 0x00,
        sr: 0xa6,
        steps: &[s(5, SAW, 40, 0, 0), s(1, SAW_OFF, 0, 0, 0), s(8, SAW, 36, 0, 0), s(6, SAW_OFF, 0, 0, 0)],
    },
    // Dig: very short thud
    SfxDef {
        ad: 0x03,
        sr: 0x00,
        steps: &[s(1, NOI, 50, 0, 0), s(2, PUL, 30, -150, 0x800), s(2, PUL_OFF, 0, -150, 0)],
    },
    // Tunnel: narrow-pulse drill buzz wobbling in pitch
    SfxDef {
        ad: 0x00,
        sr: 0xc4,
        steps: &[
            s(2, PUL, 38, 300, 0x180),
            s(2, PUL, 0, -300, 0),
            s(2, PUL, 0, 300, 0),
            s(2, PUL, 0, -300, 0),
            s(4, PUL_OFF, 0, 0, 0),
        ],
    },
    // Plank: wooden click
    SfxDef {
        ad: 0x02,
        sr: 0x00,
        steps: &[s(1, NOI, 80, 0, 0), s(1, TRI, 67, 0, 0), s(3, TRI_OFF, 0, -500, 0)],
    },
    // SpringPlace: metallic tick and a small rise
    SfxDef {
        ad: 0x00,
        sr: 0xa5,
        steps: &[s(1, NOI, 84, 0, 0), s(4, PUL, 60, 600, 0x300), s(4, PUL_OFF, 0, 600, 0)],
    },
    // SpringLaunch: boing, a rising triangle that wobbles
    SfxDef {
        ad: 0x00,
        sr: 0xa8,
        steps: &[
            s(3, TRI, 43, 800, 0),
            s(3, TRI, 0, -300, 0),
            s(3, TRI, 0, 500, 0),
            s(3, TRI, 0, -200, 0),
            s(3, TRI, 0, 400, 0),
            s(8, TRI_OFF, 0, 200, 0),
        ],
    },
    // Stop: firm square tone
    SfxDef {
        ad: 0x00,
        sr: 0xb6,
        steps: &[s(8, PUL, 55, 0, 0x800), s(6, PUL_OFF, 0, 0, 0)],
    },
    // Freeze: high crystal shimmer
    SfxDef {
        ad: 0x00,
        sr: 0x89,
        steps: &[
            s(2, TRI, 84, 0, 0),
            s(2, TRI, 91, 0, 0),
            s(2, TRI, 88, 0, 0),
            s(2, TRI, 95, 0, 0),
            s(2, TRI, 91, 0, 0),
            s(10, TRI_OFF, 0, 0, 0),
        ],
    },
    // Splat: soft low splash
    SfxDef {
        ad: 0x05,
        sr: 0x48,
        steps: &[s(2, NOI, 50, -800, 0), s(6, NOI, 0, -600, 0), s(10, NOI_OFF, 0, -300, 0)],
    },
    // Drown: bubbles rising in pitch while the base sinks
    SfxDef {
        ad: 0x00,
        sr: 0x84,
        steps: &[
            s(3, TRI, 60, 700, 0),
            s(3, TRI, 58, 700, 0),
            s(3, TRI, 55, 700, 0),
            s(3, TRI, 52, 700, 0),
            s(3, TRI, 48, 700, 0),
            s(3, TRI, 45, 700, 0),
            s(8, TRI_OFF, 0, -200, 0),
        ],
    },
    // Saved: happy major sparkle
    SfxDef {
        ad: 0x00,
        sr: 0x97,
        steps: &[
            s(2, PUL, 72, 0, 0x400),
            s(2, PUL, 76, 0, 0),
            s(2, PUL, 79, 0, 0),
            s(2, PUL, 84, 0, 0),
            s(8, PUL_OFF, 0, 0, 0),
        ],
    },
    // Shrug: two puzzled blips, the second bending up
    SfxDef {
        ad: 0x00,
        sr: 0x84,
        steps: &[s(5, TRI, 62, 0, 0), s(2, TRI_OFF, 0, 0, 0), s(6, TRI, 59, 60, 0), s(6, TRI_OFF, 0, 0, 0)],
    },
    // GlideOpen: cape whoosh
    SfxDef {
        ad: 0x39,
        sr: 0x89,
        steps: &[s(4, NOI, 60, 1200, 0), s(10, NOI_OFF, 0, 400, 0)],
    },
    // ClimbOver: little up-step
    SfxDef {
        ad: 0x00,
        sr: 0x95,
        steps: &[s(3, PUL, 60, 0, 0x600), s(4, PUL, 67, 0, 0), s(4, PUL_OFF, 0, 0, 0)],
    },
    // Click: UI button tick
    SfxDef {
        ad: 0x01,
        sr: 0x01,
        steps: &[s(1, PUL, 84, 0, 0x800), s(1, PUL_OFF, 0, 0, 0)],
    },
    // Explode: short sparkly pop
    SfxDef {
        ad: 0x03,
        sr: 0x03,
        steps: &[s(1, NOI, 90, 0, 0), s(2, NOI, 80, -1500, 0), s(3, TRI, 84, -2000, 0), s(2, TRI_OFF, 0, 0, 0)],
    },
    // Countdown: soft tick
    SfxDef {
        ad: 0x02,
        sr: 0x02,
        steps: &[s(1, TRI, 79, 0, 0), s(1, TRI_OFF, 0, 0, 0)],
    },
    // Nuke: rising alarm, three sweeps
    SfxDef {
        ad: 0x00,
        sr: 0xf6,
        steps: &[
            s(12, PUL, 55, 250, 0x800),
            s(12, PUL, 55, 250, 0),
            s(12, PUL, 55, 250, 0),
            s(6, PUL_OFF, 0, 0, 0),
        ],
    },
    // Release: short upward blip
    SfxDef {
        ad: 0x00,
        sr: 0x95,
        steps: &[s(3, PUL, 60, 900, 0x500), s(3, PUL_OFF, 0, 900, 0)],
    },
    // PlankLow: soft woody tick, a little higher than the plank click
    SfxDef {
        ad: 0x01,
        sr: 0x00,
        steps: &[s(1, NOI, 88, 0, 0), s(1, TRI, 76, 0, 0), s(2, TRI_OFF, 0, -300, 0)],
    },
    // Star: bright rising chime for a star earned
    SfxDef {
        ad: 0x00,
        sr: 0xa9,
        steps: &[
            s(2, PUL, 79, 0, 0x300),
            s(2, PUL, 84, 0, 0),
            s(2, PUL, 88, 0, 0),
            s(2, PUL, 91, 0, 0),
            s(3, TRI, 96, 0, 0),
            s(3, TRI, 91, 0, 0),
            s(3, TRI, 96, 0, 0),
            s(14, TRI_OFF, 0, 0, 0),
        ],
    },
];
