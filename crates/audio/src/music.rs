//! Original music: instruments and songs.
//!
//! Voice layout in every song: voice 1 plays bass and drums (drums are
//! instruments with absolute-pitch wave tables), voice 2 plays the lead and
//! voice 3 plays arpeggio chords. Patterns are written in C and transposed
//! per chord by the order list. Leads are written at concert pitch.
//!
//! Instruments (two-digit numbers in the pattern text):
//! 00 pulse bass, 01 pulse lead, 02 arp chord, 03 kick, 04 snare,
//! 05 hi-hat, 06 triangle pad lead, 07 filtered saw bass, 08 pluck lead,
//! 09 glass arp, 10 saw lead, 11 soft triangle bass.

use crate::sid::fmode;
use crate::tracker::{FilterProg, Instrument, Pitch, PulseProg, SongDef, WaveStep};

const fn w(ctrl: u8, pitch: Pitch) -> WaveStep {
    WaveStep { ctrl, pitch }
}

const PULSE: u8 = 0x40;
const SAW: u8 = 0x20;
const TRI: u8 = 0x10;
const NOISE: u8 = 0x80;

const NO_PULSE: PulseProg = PulseProg { start: 0x800, speed: 0, lo: 0, hi: 0 };

const fn inst(ad: u8, sr: u8, wave: &'static [WaveStep], pulse: PulseProg) -> Instrument {
    Instrument {
        ad,
        sr,
        wave,
        wave_loop: None,
        pulse,
        filter: None,
        vib_delay: 0,
        vib_speed: 0,
        vib_depth: 0,
        gate_frames: 0,
        hard_restart: true,
    }
}

const fn vib(mut i: Instrument, delay: u8, speed: u8, depth: u8) -> Instrument {
    i.vib_delay = delay;
    i.vib_speed = speed;
    i.vib_depth = depth;
    i
}

const fn filt(mut i: Instrument, f: FilterProg) -> Instrument {
    i.filter = Some(f);
    i
}

use Pitch::{Abs, Rel};

pub static INSTRUMENTS: [Instrument; 12] = [
    // 00 pulse bass
    inst(0x09, 0x58, &[w(PULSE, Rel(0))], PulseProg { start: 0x300, speed: 0x18, lo: 0x200, hi: 0xa00 }),
    // 01 pulse lead
    vib(
        inst(0x29, 0xa9, &[w(PULSE, Rel(0))], PulseProg { start: 0x400, speed: 0x0c, lo: 0x200, hi: 0x800 }),
        12,
        5,
        3,
    ),
    // 02 arp chord
    inst(0x09, 0x69, &[w(PULSE, Rel(0))], PulseProg { start: 0x600, speed: 0x10, lo: 0x400, hi: 0xa00 }),
    // 03 kick: noise click, then a falling square thump
    inst(
        0x07,
        0x00,
        &[
            w(NOISE, Abs(72)),
            w(PULSE, Abs(46)),
            w(PULSE, Abs(40)),
            w(PULSE, Abs(36)),
            w(PULSE, Abs(33)),
            w(PULSE, Abs(30)),
            w(PULSE, Abs(28)),
            w(PULSE, Abs(26)),
        ],
        NO_PULSE,
    ),
    // 04 snare: noise, short tone body, noise tail
    inst(
        0x07,
        0x00,
        &[
            w(NOISE, Abs(84)),
            w(PULSE, Abs(52)),
            w(PULSE, Abs(48)),
            w(NOISE, Abs(80)),
            w(NOISE, Abs(78)),
            w(NOISE, Abs(76)),
        ],
        NO_PULSE,
    ),
    // 05 hi-hat
    inst(0x02, 0x00, &[w(NOISE, Abs(94))], NO_PULSE),
    // 06 triangle pad lead
    vib(inst(0x5a, 0xaa, &[w(TRI, Rel(0))], NO_PULSE), 8, 4, 4),
    // 07 filtered saw bass with a resonant per-note sweep
    filt(
        inst(0x09, 0x7a, &[w(SAW, Rel(0))], NO_PULSE),
        FilterProg { mode: fmode::LP, res: 11, start: 0x100, speed: 6, lo: 0x080, hi: 0x500 },
    ),
    // 08 pluck lead: octave blip then the note
    inst(
        0x09,
        0x38,
        &[w(PULSE, Rel(12)), w(PULSE, Rel(0))],
        PulseProg { start: 0x200, speed: 0x20, lo: 0x100, hi: 0x800 },
    ),
    // 09 glass arp
    inst(0x0a, 0x5a, &[w(TRI, Rel(0))], NO_PULSE),
    // 10 saw lead
    vib(inst(0x19, 0xa9, &[w(SAW, Rel(0))], NO_PULSE), 10, 5, 3),
    // 11 soft triangle bass
    inst(0x0a, 0x8a, &[w(TRI, Rel(0))], NO_PULSE),
];

// ---------------------------------------------------------------------------
// Title: C major, tempo 6 (125 BPM in 16ths), one chord per 16-row bar.
// Intro of 4 bars, then A (8 bars), B (8), A, B. Loops to the end of the intro.
// ---------------------------------------------------------------------------

const T_GROOVE: u8 = 0;
const T_INTRO: u8 = 1;
const T_FILL: u8 = 2;
const T_MAJ: u8 = 3;
const T_MIN: u8 = 4;
const T_SUS: u8 = 5;
const T_REST: u8 = 6;
const T_L: u8 = 7; // first lead pattern

pub static TITLE: SongDef = SongDef {
    tempo: 6,
    patterns: &[
        // 0 groove: kick, bass, snare
        "C-303 ... C-200 C-3 D-404 ... C-200 G-2 C-303 ... C-300 ... D-404 ... C-200 G-2",
        // 1 intro: kick and bass only
        "C-303 ... C-200 ... ... ... C-300 ... C-303 ... C-200 ... ... ... G-200 ...",
        // 2 fill with snare roll
        "C-303 ... C-200 C-3 D-404 ... C-200 G-2 D-404 ... D-4 ... D-4 D-4 D-4 D-4",
        // 3 major arp stabs
        "C-402A47 ...*7 C-402A47 ...*7",
        // 4 minor arp stabs
        "C-402A37 ...*7 C-402A37 ...*7",
        // 5 major arp with a sus4 turn
        "C-402A47 ...*11 ...A57 ...*3",
        // 6 lead rest
        "=== ...*15",
        // 7.. leads, section A
        "E-501 ... ... G-5 ... E-5 D-5 ... C-5 ... ... ... G-4 ... C-5 D-5",
        "E-501 ... ... D-5 ... B-4 ... G-4 ... ... B-4 ... D-5 ... E-5 ...",
        "F-501 ... ... A-5 ... G-5 F-5 ... E-5 ... C-5 ... ... ... A-4 C-5",
        "D-501 ... ... ... B-4 ... G-4 ... A-4 B-4 D-5 ... G-5 ... ... ...",
        "E-501 ... G-5 ... C-6 ... ... B-5 ... G-5 ... E-5 ... ... D-5 ...",
        "B-401 ... ... E-5 ... G-5 ... A-5 ... E-5 ... ... D-5 ... B-4 ...",
        "C-601 ... ... B-5 ... A-5 ... E-5 ... ... A-5 ... G-5 ... E-5 ...",
        "D-501 ...*5 B-4 ... D-5 ... G-5 ... F-5 ... D-5 ...",
        // 15.. leads, section B
        "A-501 ... ... ... G-5 ... F-5 ... ... ... C-5 ... F-5 ... G-5 ...",
        "A-501 ... G-5 ... ... ... D-5 ... ... ... B-4 ... D-5 ... G-5 ...",
        "G-501 ... ... ... E-5 ... B-4 ... E-5 ... G-5 ... B-5 ... ... ...",
        "C-601 ... B-5 ... A-5 ... ... ... E-5 ... ... ... A-4 ... C-5 ...",
        "D-501 ... F-5 ... A-5 ... ... ... C-6 ... A-5 ... F-5 ... D-5 ...",
        "B-501 ... ... ... A-5 ... G-5 ... F-5 ... D-5 ... B-4 ... ... ...",
        "C-501 ...*15",
        "... ... ... ... E-501 ... G-5 ... C-6 ... ... ... === ...*3",
    ],
    order: &[
        // intro: C Em F G
        [(T_INTRO, 0), (T_REST, 0), (T_MAJ, 0)],
        [(T_INTRO, 4), (T_REST, 0), (T_MIN, 4)],
        [(T_INTRO, 5), (T_REST, 0), (T_MAJ, 5)],
        [(T_INTRO, -5), (T_REST, 0), (T_MAJ, 7)],
        // A: C Em F G C Em Am G
        [(T_GROOVE, 0), (T_L, 0), (T_MAJ, 0)],
        [(T_GROOVE, 4), (T_L + 1, 0), (T_MIN, 4)],
        [(T_GROOVE, 5), (T_L + 2, 0), (T_MAJ, 5)],
        [(T_GROOVE, -5), (T_L + 3, 0), (T_MAJ, 7)],
        [(T_GROOVE, 0), (T_L + 4, 0), (T_MAJ, 0)],
        [(T_GROOVE, 4), (T_L + 5, 0), (T_MIN, 4)],
        [(T_GROOVE, -3), (T_L + 6, 0), (T_MIN, 9)],
        [(T_FILL, -5), (T_L + 7, 0), (T_MAJ, 7)],
        // B: F G Em Am Dm G C C
        [(T_GROOVE, 5), (T_L + 8, 0), (T_MAJ, 5)],
        [(T_GROOVE, -5), (T_L + 9, 0), (T_MAJ, 7)],
        [(T_GROOVE, 4), (T_L + 10, 0), (T_MIN, 4)],
        [(T_GROOVE, -3), (T_L + 11, 0), (T_MIN, 9)],
        [(T_GROOVE, 2), (T_L + 12, 0), (T_MIN, 2)],
        [(T_GROOVE, -5), (T_L + 13, 0), (T_MAJ, 7)],
        [(T_GROOVE, 0), (T_L + 14, 0), (T_SUS, 0)],
        [(T_FILL, 0), (T_L + 15, 0), (T_SUS, 0)],
        // A again
        [(T_GROOVE, 0), (T_L, 0), (T_MAJ, 0)],
        [(T_GROOVE, 4), (T_L + 1, 0), (T_MIN, 4)],
        [(T_GROOVE, 5), (T_L + 2, 0), (T_MAJ, 5)],
        [(T_GROOVE, -5), (T_L + 3, 0), (T_MAJ, 7)],
        [(T_GROOVE, 0), (T_L + 4, 0), (T_MAJ, 0)],
        [(T_GROOVE, 4), (T_L + 5, 0), (T_MIN, 4)],
        [(T_GROOVE, -3), (T_L + 6, 0), (T_MIN, 9)],
        [(T_FILL, -5), (T_L + 7, 0), (T_MAJ, 7)],
        // B again
        [(T_GROOVE, 5), (T_L + 8, 0), (T_MAJ, 5)],
        [(T_GROOVE, -5), (T_L + 9, 0), (T_MAJ, 7)],
        [(T_GROOVE, 4), (T_L + 10, 0), (T_MIN, 4)],
        [(T_GROOVE, -3), (T_L + 11, 0), (T_MIN, 9)],
        [(T_GROOVE, 2), (T_L + 12, 0), (T_MIN, 2)],
        [(T_GROOVE, -5), (T_L + 13, 0), (T_MAJ, 7)],
        [(T_GROOVE, 0), (T_L + 14, 0), (T_SUS, 0)],
        [(T_FILL, 0), (T_L + 15, 0), (T_SUS, 0)],
    ],
    loop_to: Some(4),
};

// ---------------------------------------------------------------------------
// Level 1 "bouncy": F major, tempo 5 (150 BPM in 16ths), pluck lead.
// A: F Dm Bb C F Am Bb C. B: Gm C F Dm Bb C F F. Form A B A B.
// ---------------------------------------------------------------------------

const B_BOUNCE: u8 = 0;
const B_FILL: u8 = 1;
const B_MAJ: u8 = 2;
const B_MIN: u8 = 3;
const B_MAJ_HI: u8 = 4;
const B_MIN_HI: u8 = 5;
const B_L: u8 = 6;

pub static LEVEL1: SongDef = SongDef {
    tempo: 5,
    patterns: &[
        "C-303 ... C-300 C-3 C-2 ... D-404 ... C-303 C-200 C-3 ... D-404 ... C-200 C-3",
        "C-303 ... C-300 C-3 C-2 ... D-404 ... D-404 ... D-4 D-4 D-4 ... D-4 D-4",
        // 8th-note chord stabs
        "C-402A47 ... C-4A47 ... C-4A47 ... C-4A47 ... C-4A47 ... C-4A47 ... C-4A47 ... C-4A47 ...",
        "C-402A37 ... C-4A37 ... C-4A37 ... C-4A37 ... C-4A37 ... C-4A37 ... C-4A37 ... C-4A37 ...",
        // off-beat stabs one octave up, glass sound
        "... C-509A47 ... C-5A47 ... C-5A47 ... C-5A47 ... C-5A47 ... C-5A47 ... C-5A47 ... C-5A47",
        "... C-509A37 ... C-5A37 ... C-5A37 ... C-5A37 ... C-5A37 ... C-5A37 ... C-5A37 ... C-5A37",
        // leads, section A
        "C-508 ... F-5 ... A-5 ... F-5 ... C-5 ... F-5 ... A-5 ... C-6 ...",
        "D-608 ... ... C-6 A-5 ... F-5 ... D-5 ... F-5 ... A-5 ... ... ...",
        "A#508 ... A-5 ... G-5 ... F-5 ... D-5 ... F-5 ... A#5 ... D-6 ...",
        "C-608 ... ... ... A#5 ... A-5 ... G-5 ... E-5 ... G-5 ... ... ...",
        "F-508 ... A-5 C-6 ... A-5 F-5 ... G-5 ... A-5 ... F-5 ... ... ...",
        "E-508 ... A-5 ... C-6 ... E-6 ... D-6 ... C-6 ... A-5 ... ... ...",
        "D-608 ... C-6 ... A#5 ... A-5 ... A#5 ... D-6 ... F-6 ... ... ...",
        "E-608 ... ... D-6 C-6 ... ... ... G-5 ... ... ... === ... ... ...",
        // leads, section B
        "G-508 ... ... A#5 ... ... D-6 ... ... C-6 ... A#5 ... A-5 ... ...",
        "G-508 ... ... E-5 ... ... C-5 ... ... E-5 ... G-5 ... C-6 ... ...",
        "A-508 ... ... C-6 ... ... F-6 ... ... E-6 ... C-6 ... A-5 ... ...",
        "F-508 ... ... A-5 ... ... D-6 ... ... C-6 ... A-5 ... F-5 ... ...",
        "D-608 ... C-6 ... A#5 ... C-6 ... D-6 ... F-6 ... D-6 ... C-6 ...",
        "E-608 ... D-6 ... C-6 ... A#5 ... G-5 ... ... ... E-5 ... G-5 ...",
        "F-508 ... A-5 ... C-6 ... F-6 ...*9",
        "...*8 C-608 A-5 F-5 C-5 F-5 A-5 C-6 ...",
    ],
    order: &[
        // A: F Dm Bb C F Am Bb C
        [(B_BOUNCE, 5), (B_L, 0), (B_MAJ, 5)],
        [(B_BOUNCE, 2), (B_L + 1, 0), (B_MIN, 2)],
        [(B_BOUNCE, -2), (B_L + 2, 0), (B_MAJ, -2)],
        [(B_FILL, 0), (B_L + 3, 0), (B_MAJ, 0)],
        [(B_BOUNCE, 5), (B_L + 4, 0), (B_MAJ, 5)],
        [(B_BOUNCE, -3), (B_L + 5, 0), (B_MIN, 9)],
        [(B_BOUNCE, -2), (B_L + 6, 0), (B_MAJ, -2)],
        [(B_FILL, 0), (B_L + 7, 0), (B_MAJ, 0)],
        // B: Gm C F Dm Bb C F F
        [(B_BOUNCE, -5), (B_L + 8, 0), (B_MIN_HI, -5)],
        [(B_BOUNCE, 0), (B_L + 9, 0), (B_MAJ_HI, 0)],
        [(B_BOUNCE, 5), (B_L + 10, 0), (B_MAJ_HI, -7)],
        [(B_BOUNCE, 2), (B_L + 11, 0), (B_MIN_HI, 2)],
        [(B_BOUNCE, -2), (B_L + 12, 0), (B_MAJ_HI, -2)],
        [(B_BOUNCE, 0), (B_L + 13, 0), (B_MAJ_HI, 0)],
        [(B_BOUNCE, 5), (B_L + 14, 0), (B_MAJ, 5)],
        [(B_FILL, 5), (B_L + 15, 0), (B_MAJ, 5)],
        // A with high off-beat stabs
        [(B_BOUNCE, 5), (B_L, 0), (B_MAJ_HI, -7)],
        [(B_BOUNCE, 2), (B_L + 1, 0), (B_MIN_HI, 2)],
        [(B_BOUNCE, -2), (B_L + 2, 0), (B_MAJ_HI, -2)],
        [(B_FILL, 0), (B_L + 3, 0), (B_MAJ_HI, 0)],
        [(B_BOUNCE, 5), (B_L + 4, 0), (B_MAJ_HI, -7)],
        [(B_BOUNCE, -3), (B_L + 5, 0), (B_MIN_HI, -3)],
        [(B_BOUNCE, -2), (B_L + 6, 0), (B_MAJ_HI, -2)],
        [(B_FILL, 0), (B_L + 7, 0), (B_MAJ_HI, 0)],
        // B with low stabs
        [(B_BOUNCE, -5), (B_L + 8, 0), (B_MIN, 7)],
        [(B_BOUNCE, 0), (B_L + 9, 0), (B_MAJ, 0)],
        [(B_BOUNCE, 5), (B_L + 10, 0), (B_MAJ, 5)],
        [(B_BOUNCE, 2), (B_L + 11, 0), (B_MIN, 2)],
        [(B_BOUNCE, -2), (B_L + 12, 0), (B_MAJ, -2)],
        [(B_BOUNCE, 0), (B_L + 13, 0), (B_MAJ, 0)],
        [(B_BOUNCE, 5), (B_L + 14, 0), (B_MAJ, 5)],
        [(B_FILL, 5), (B_L + 15, 0), (B_MAJ, 5)],
    ],
    loop_to: Some(0),
};

// ---------------------------------------------------------------------------
// Level 2 "mysterious": A minor, tempo 7, filtered saw bass, triangle lead.
// A: Am Am F E Am Am Dm E. B: F G Em Am F G E E. Form A B A.
// ---------------------------------------------------------------------------

const M_SPARSE: u8 = 0;
const M_PULSE: u8 = 1;
const M_MIN: u8 = 2;
const M_MAJ: u8 = 3;
const M_L: u8 = 4;

pub static LEVEL2: SongDef = SongDef {
    tempo: 7,
    patterns: &[
        "C-207 ...*7 C-2 ...*3 D-404 ...*3",
        "C-207 ... ... C-2 ... ... C-3 ... C-303 ... C-207 ... D-404 ... C-207 G-2",
        "C-409A37 ...*7 C-4A37 ...*7",
        "C-409A47 ...*7 C-4A47 ...*7",
        // leads, section A
        "E-506 ...*5 A-5 ... B-5 ... C-6 ...*5",
        "B-506 ... A-5 ...*5 E-5 ...*7",
        "F-506 ...*3 A-5 ...*3 C-6 ...*3 B-5 ... A-5 ...",
        "G#506 ...*7 B-5 ...*3 === ...*3",
        "C-606 ...*3 B-5 ... A-5 ... E-6 ...*7",
        "D-606 ... C-6 ... B-5 ... C-6 ... A-5 ...*7",
        "F-506 ... A-5 ... D-6 ...*5 F-6 ... E-6 ... D-6 ...",
        "E-606 ...*5 D-6 ... B-5 ... G#5 ...*5",
        // leads, section B
        "A-506 ...*3 C-6 ...*3 F-6 ...*7",
        "D-606 ... B-5 ... G-5 ...*3 A-5 ... B-5 ... D-6 ...*3",
        "E-606 ...*7 B-5 ...*3 G-5 ...*3",
        "A-506 ...*11 === ...*3",
        "C-606 ... A-5 ... F-5 ... A-5 ... C-6 ... F-6 ...*5",
        "G-606 ...*5 F-6 ... D-6 ... B-5 ...*5",
        "G#506 ...*3 B-5 ...*3 E-6 ...*3 D-6 ...*3",
        "B-506 ...*13 === ...",
    ],
    order: &[
        // A: Am Am F E Am Am Dm E
        [(M_SPARSE, 9), (M_L, 0), (M_MIN, 9)],
        [(M_SPARSE, 9), (M_L + 1, 0), (M_MIN, 9)],
        [(M_SPARSE, 5), (M_L + 2, 0), (M_MAJ, 5)],
        [(M_SPARSE, 4), (M_L + 3, 0), (M_MAJ, 4)],
        [(M_PULSE, 9), (M_L + 4, 0), (M_MIN, 9)],
        [(M_PULSE, 9), (M_L + 5, 0), (M_MIN, 9)],
        [(M_PULSE, 2), (M_L + 6, 0), (M_MIN, 2)],
        [(M_PULSE, 4), (M_L + 7, 0), (M_MAJ, 4)],
        // B: F G Em Am F G E E
        [(M_PULSE, 5), (M_L + 8, 0), (M_MAJ, 5)],
        [(M_PULSE, 7), (M_L + 9, 0), (M_MAJ, 7)],
        [(M_PULSE, 4), (M_L + 10, 0), (M_MIN, 4)],
        [(M_PULSE, 9), (M_L + 11, 0), (M_MIN, 9)],
        [(M_PULSE, 5), (M_L + 12, 0), (M_MAJ, 5)],
        [(M_PULSE, 7), (M_L + 13, 0), (M_MAJ, 7)],
        [(M_PULSE, 4), (M_L + 14, 0), (M_MAJ, 4)],
        [(M_SPARSE, 4), (M_L + 15, 0), (M_MAJ, 4)],
        // A with the busier bass, chords one octave down
        [(M_PULSE, 9), (M_L, 0), (M_MIN, -3)],
        [(M_PULSE, 9), (M_L + 1, 0), (M_MIN, -3)],
        [(M_PULSE, 5), (M_L + 2, 0), (M_MAJ, 5)],
        [(M_PULSE, 4), (M_L + 3, 0), (M_MAJ, 4)],
        [(M_PULSE, 9), (M_L + 4, 0), (M_MIN, -3)],
        [(M_PULSE, 9), (M_L + 5, 0), (M_MIN, -3)],
        [(M_PULSE, 2), (M_L + 6, 0), (M_MIN, 2)],
        [(M_SPARSE, 4), (M_L + 7, 0), (M_MAJ, 4)],
    ],
    loop_to: Some(0),
};

// ---------------------------------------------------------------------------
// Level 3 "driving": E minor, tempo 5, pumping 8th bass, saw lead.
// A: Em C D Em Em C D B. B: Am C D Em Am C B B. Form A B A B.
// ---------------------------------------------------------------------------

const D_DRIVE: u8 = 0;
const D_FILL: u8 = 1;
const D_MIN: u8 = 2;
const D_MAJ: u8 = 3;
const D_L: u8 = 4;

pub static LEVEL3: SongDef = SongDef {
    tempo: 5,
    patterns: &[
        "C-303 C-200 C-3 C-2 D-404 C-200 C-3 C-2 C-303 C-200 C-3 C-2 D-404 C-200 C-3 C-2",
        "C-303 C-200 C-3 C-2 D-404 C-200 C-3 C-2 D-404 D-4 C-303 D-404 D-4 D-4 D-4 D-4",
        "C-402A37 ... C-4A37 ... C-4A37 ... C-4A37 ... C-4A37 ... C-4A37 ... C-4A37 ... C-4A37 ...",
        "C-402A47 ... C-4A47 ... C-4A47 ... C-4A47 ... C-4A47 ... C-4A47 ... C-4A47 ... C-4A47 ...",
        // leads, section A
        "B-410 ... E-5 ... G-5 ... B-5 ... ... ... A-5 ... G-5 ... F#5 ...",
        "G-510 ... E-5 ... ... ... C-5 ... E-5 ... G-5 ... C-6 ... ... ...",
        "A-510 ... F#5 ... D-5 ... F#5 ... A-5 ... D-6 ... C-6 ... A-5 ...",
        "B-510 ...*7 === ...*7",
        "E-610 ... D-6 ... B-5 ... ... ... G-5 ... A-5 ... B-5 ... ... ...",
        "C-610 ... B-5 ... G-5 ... ... ... E-5 ... G-5 ... C-6 ... E-6 ...",
        "D-610 ... ... ... F#6 ... ... ... E-6 ... D-6 ... C-6 ... A-5 ...",
        "B-510 ... ... ... D#6 ... ... ... F#6 ...*5 === ...",
        // leads, section B
        "A-510 ... C-6 ... E-6 ... C-6 ... A-5 ... E-5 ... A-5 ... B-5 ...",
        "C-610 ... ... ... G-5 ... ... ... E-5 ... G-5 ... C-6 ... D-6 ...",
        "F#610 ... E-6 ... D-6 ... A-5 ... F#5 ... A-5 ... D-6 ... E-6 ...",
        "G-610 ...*5 F#6 ... E-6 ...*7",
        "E-610 ... ... C-6 ... ... A-5 ... ... C-6 ... ... E-6 ... A-6 ...",
        "G-610 ... ... E-6 ... ... C-6 ... ... E-6 ... ... G-6 ... C-7 ...",
        "B-610 ...*3 A-6 ...*3 F#6 ...*3 D#6 ...*3",
        "F#610 ...*11 === ...*3",
    ],
    order: &[
        // A: Em C D Em Em C D B
        [(D_DRIVE, 4), (D_L, 0), (D_MIN, 4)],
        [(D_DRIVE, 0), (D_L + 1, 0), (D_MAJ, 0)],
        [(D_DRIVE, 2), (D_L + 2, 0), (D_MAJ, 2)],
        [(D_FILL, 4), (D_L + 3, 0), (D_MIN, 4)],
        [(D_DRIVE, 4), (D_L + 4, 0), (D_MIN, 4)],
        [(D_DRIVE, 0), (D_L + 5, 0), (D_MAJ, 0)],
        [(D_DRIVE, 2), (D_L + 6, 0), (D_MAJ, 2)],
        [(D_FILL, -1), (D_L + 7, 0), (D_MAJ, -1)],
        // B: Am C D Em Am C B B
        [(D_DRIVE, -3), (D_L + 8, 0), (D_MIN, 9)],
        [(D_DRIVE, 0), (D_L + 9, 0), (D_MAJ, 0)],
        [(D_DRIVE, 2), (D_L + 10, 0), (D_MAJ, 2)],
        [(D_DRIVE, 4), (D_L + 11, 0), (D_MIN, 4)],
        [(D_DRIVE, -3), (D_L + 12, 0), (D_MIN, 9)],
        [(D_DRIVE, 0), (D_L + 13, 0), (D_MAJ, 0)],
        [(D_DRIVE, -1), (D_L + 14, 0), (D_MAJ, -1)],
        [(D_FILL, -1), (D_L + 15, 0), (D_MAJ, -1)],
        // A with chords one octave up
        [(D_DRIVE, 4), (D_L, 0), (D_MIN, 16)],
        [(D_DRIVE, 0), (D_L + 1, 0), (D_MAJ, 12)],
        [(D_DRIVE, 2), (D_L + 2, 0), (D_MAJ, 14)],
        [(D_FILL, 4), (D_L + 3, 0), (D_MIN, 16)],
        [(D_DRIVE, 4), (D_L + 4, 0), (D_MIN, 16)],
        [(D_DRIVE, 0), (D_L + 5, 0), (D_MAJ, 12)],
        [(D_DRIVE, 2), (D_L + 6, 0), (D_MAJ, 14)],
        [(D_FILL, -1), (D_L + 7, 0), (D_MAJ, 11)],
        // B again
        [(D_DRIVE, -3), (D_L + 8, 0), (D_MIN, 9)],
        [(D_DRIVE, 0), (D_L + 9, 0), (D_MAJ, 0)],
        [(D_DRIVE, 2), (D_L + 10, 0), (D_MAJ, 2)],
        [(D_DRIVE, 4), (D_L + 11, 0), (D_MIN, 4)],
        [(D_DRIVE, -3), (D_L + 12, 0), (D_MIN, 9)],
        [(D_DRIVE, 0), (D_L + 13, 0), (D_MAJ, 0)],
        [(D_DRIVE, -1), (D_L + 14, 0), (D_MAJ, -1)],
        [(D_FILL, -1), (D_L + 15, 0), (D_MAJ, -1)],
    ],
    loop_to: Some(0),
};

// ---------------------------------------------------------------------------
// Level 4 "dreamy": D major, tempo 8, triangle pad lead, seventh-chord arps.
// A: D Bm G A D F#m G A. B: G A F#m Bm Em A D D. Form A B A.
// ---------------------------------------------------------------------------

const R_SOFT: u8 = 0;
const R_TICK: u8 = 1;
const R_MAJ7: u8 = 2;
const R_MIN7: u8 = 3;
const R_L: u8 = 4;

pub static LEVEL4: SongDef = SongDef {
    tempo: 8,
    patterns: &[
        "C-211 ...*5 G-2 ...*5 C-3 ...*3",
        "C-211 ...*3 C-305 ... G-211 ...*3 C-305 ... C-311 ...*3",
        // root, third and seventh: a soft open chord
        "C-409A4B ...*15",
        "C-409A3A ...*15",
        // leads, section A
        "F#506 ...*5 A-5 ... C#6 ...*7",
        "D-606 ...*3 C#6 ... B-5 ...*9",
        "B-506 ... A-5 ... G-5 ...*3 D-5 ...*3 G-5 ... A-5 ...",
        "E-506 ...*11 === ...*3",
        "A-506 ...*3 F#5 ... A-5 ... D-6 ...*7",
        "C#606 ...*3 A-5 ...*3 F#5 ...*3 E-5 ...*3",
        "D-506 ... G-5 ... B-5 ... D-6 ...*5 E-6 ... D-6 ...",
        "C#606 ...*7 E-6 ...*3 === ...*3",
        // leads, section B
        "B-506 ...*5 C#6 ... D-6 ...*7",
        "E-606 ...*3 D-6 ... C#6 ... A-5 ...*7",
        "A-506 ...*3 C#6 ...*3 F#6 ...*7",
        "F#606 ... E-6 ... D-6 ... B-5 ...*9",
        "G-506 ...*3 B-5 ...*3 E-6 ...*5 D-6 ...",
        "C#606 ...*5 B-5 ... A-5 ...*7",
        "D-606 ...*15",
        "=== ...*7 A-506 ... B-5 ... C#6 ... E-6 ...",
    ],
    order: &[
        // A: D Bm G A D F#m G A
        [(R_SOFT, 2), (R_L, 0), (R_MAJ7, 2)],
        [(R_SOFT, -1), (R_L + 1, 0), (R_MIN7, -1)],
        [(R_SOFT, -5), (R_L + 2, 0), (R_MAJ7, 7)],
        [(R_SOFT, -3), (R_L + 3, 0), (R_MAJ7, 9)],
        [(R_SOFT, 2), (R_L + 4, 0), (R_MAJ7, 2)],
        [(R_SOFT, 6), (R_L + 5, 0), (R_MIN7, 6)],
        [(R_SOFT, -5), (R_L + 6, 0), (R_MAJ7, 7)],
        [(R_SOFT, -3), (R_L + 7, 0), (R_MAJ7, 9)],
        // B: G A F#m Bm Em A D D
        [(R_TICK, -5), (R_L + 8, 0), (R_MAJ7, 7)],
        [(R_TICK, -3), (R_L + 9, 0), (R_MAJ7, 9)],
        [(R_TICK, 6), (R_L + 10, 0), (R_MIN7, 6)],
        [(R_TICK, -1), (R_L + 11, 0), (R_MIN7, -1)],
        [(R_TICK, 4), (R_L + 12, 0), (R_MIN7, 4)],
        [(R_TICK, -3), (R_L + 13, 0), (R_MAJ7, 9)],
        [(R_TICK, 2), (R_L + 14, 0), (R_MAJ7, 2)],
        [(R_SOFT, 2), (R_L + 15, 0), (R_MAJ7, 2)],
        // A with the light tick
        [(R_TICK, 2), (R_L, 0), (R_MAJ7, 2)],
        [(R_TICK, -1), (R_L + 1, 0), (R_MIN7, -1)],
        [(R_TICK, -5), (R_L + 2, 0), (R_MAJ7, 7)],
        [(R_TICK, -3), (R_L + 3, 0), (R_MAJ7, 9)],
        [(R_TICK, 2), (R_L + 4, 0), (R_MAJ7, 2)],
        [(R_TICK, 6), (R_L + 5, 0), (R_MIN7, 6)],
        [(R_TICK, -5), (R_L + 6, 0), (R_MAJ7, 7)],
        [(R_SOFT, -3), (R_L + 7, 0), (R_MAJ7, 9)],
    ],
    loop_to: Some(0),
};

// ---------------------------------------------------------------------------
// Jingles (no loop).
// ---------------------------------------------------------------------------

/// Win: a rising sparkle run that lands on a long high C. 50 rows at tempo 4.
pub static WIN: SongDef = SongDef {
    tempo: 4,
    patterns: &[
        "C-303 ...*3 D-404 ...*3 C-303 ... D-404 D-4 C-200 ...*23 === ...*13",
        "C-508 E-5 G-5 C-6 E-5 G-5 C-6 E-6 G-5 C-6 E-6 G-6 C-601 ...*23 === ...*13",
        "... ...*11 C-402A47 ...*23 === ...*13",
    ],
    order: &[[(0, 0), (1, 0), (2, 0)]],
    loop_to: None,
};

/// Lose: a slow falling minor line ending on a sighing leading tone. 32 rows at tempo 6.
pub static LOSE: SongDef = SongDef {
    tempo: 6,
    patterns: &[
        "A-211 ...*11 E-2 ...*15 === ...*3",
        "E-506 ...*3 C-5 ...*3 A-4 ...*3 G#4 ...*15 === ...*3",
        "A-409A37 ...*11 E-4A47 ...*15 === ...*3",
    ],
    order: &[[(0, 0), (1, 0), (2, 0)]],
    loop_to: None,
};
