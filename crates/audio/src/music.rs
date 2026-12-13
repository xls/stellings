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
//! 09 glass arp, 10 saw lead, 11 soft triangle bass, 12 PWM brass lead,
//! 13 tuned tom, 14 filter-sweep arp, 15 slap bass, 16 chase lead,
//! 17 waltz lead.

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

pub static INSTRUMENTS: [Instrument; 18] = [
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
    // 12 PWM brass lead: wide, fast pulse-width sweep
    vib(
        inst(0x48, 0x89, &[w(PULSE, Rel(0))], PulseProg { start: 0x200, speed: 0x30, lo: 0x200, hi: 0xd00 }),
        14,
        5,
        3,
    ),
    // 13 tuned tom: noise hit, then a falling square at the played note
    inst(
        0x08,
        0x00,
        &[
            w(NOISE, Abs(70)),
            w(PULSE, Rel(0)),
            w(PULSE, Rel(-1)),
            w(PULSE, Rel(-2)),
            w(PULSE, Rel(-3)),
            w(PULSE, Rel(-4)),
        ],
        NO_PULSE,
    ),
    // 14 filter-sweep arp: resonant low-pass opening on every note
    filt(
        inst(0x09, 0x6a, &[w(PULSE, Rel(0))], PulseProg { start: 0x500, speed: 0x14, lo: 0x300, hi: 0xb00 }),
        FilterProg { mode: fmode::LP, res: 8, start: 0x180, speed: 3, lo: 0x100, hi: 0x600 },
    ),
    // 15 slap bass: saw octave snap, then pulse
    inst(
        0x08,
        0x48,
        &[w(SAW, Rel(12)), w(PULSE, Rel(0))],
        PulseProg { start: 0x300, speed: 0x20, lo: 0x200, hi: 0x900 },
    ),
    // 16 chase lead: narrow pulse with an octave blip
    vib(
        inst(
            0x08,
            0x88,
            &[w(PULSE, Rel(12)), w(PULSE, Rel(0))],
            PulseProg { start: 0x180, speed: 0x10, lo: 0x100, hi: 0x600 },
        ),
        8,
        7,
        2,
    ),
    // 17 waltz lead: soft attack, slow pulse drift, gentle vibrato
    vib(
        inst(0x4a, 0x9a, &[w(PULSE, Rel(0))], PulseProg { start: 0x800, speed: 0x08, lo: 0x500, hi: 0xb00 }),
        10,
        4,
        4,
    ),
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
    volume: 15,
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
    volume: 15,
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
    volume: 15,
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
    volume: 15,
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
    volume: 15,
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
    volume: 15,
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
    volume: 15,
    patterns: &[
        "A-211 ...*11 E-2 ...*15 === ...*3",
        "E-506 ...*3 C-5 ...*3 A-4 ...*3 G#4 ...*15 === ...*3",
        "A-409A37 ...*11 E-4A47 ...*15 === ...*3",
    ],
    order: &[[(0, 0), (1, 0), (2, 0)]],
    loop_to: None,
};

// ---------------------------------------------------------------------------
// Level 5 "heroic march": G major, tempo 6, snare-roll drums, PWM brass lead.
// Intro (2 bars), A: G D Em C G D C D. B: Em Bm C G Am D G G.
// Bridge: F C D D. A again with high glass stabs. Loops after the intro.
// ---------------------------------------------------------------------------

const H_MARCH: u8 = 0;
const H_ROLL: u8 = 1;
const H_INTRO: u8 = 2;
const H_MAJ: u8 = 3;
const H_MIN: u8 = 4;
const H_REST: u8 = 5;
const H_HI: u8 = 6;
const H_L: u8 = 7;

pub static LEVEL5: SongDef = SongDef {
    tempo: 6,
    volume: 15,
    patterns: &[
        "C-303 ... C-200 ... D-404 ... D-4 D-4 C-303 ... G-200 ... D-404 ... C-300 ...",
        "C-303 ... C-200 ... D-404 ... D-4 D-4 D-404 D-4 D-4 D-4 D-4 D-4 D-4 D-4",
        "D-404 ... D-4 D-4 D-4 ... D-4 D-4 D-4 ... D-4 D-4 D-4 D-4 D-4 D-4",
        "C-402A47 ...*3 C-4A47 ...*3 C-4A47 ...*3 C-4A47 ... C-4A47 ...",
        "C-402A37 ...*3 C-4A37 ...*3 C-4A37 ...*3 C-4A37 ... C-4A37 ...",
        "=== ...*15",
        "... C-509A47 ... C-5A47 ... C-5A47 ... C-5A47 ... C-5A47 ... C-5A47 ... C-5A47 ... C-5A47",
        // A
        "D-512 ... ... G-5 ... ... B-5 ... D-6 ... ... ... B-5 ... G-5 ...",
        "A-512 ... ... F#5 ... ... D-5 ... A-5 ... B-5 ... C-6 ... A-5 ...",
        "B-512 ... ... ... G-5 ... E-5 ... G-5 ... B-5 ... E-6 ... D-6 ...",
        "E-612 ... ... ... D-6 ... C-6 ... B-5 ... ... ... A-5 ... G-5 ...",
        "D-512 ... G-5 ... B-5 ... D-6 ... G-6 ... ... ... F#6 ... E-6 ...",
        "D-612 ... ... ... A-5 ... F#5 ... A-5 ... D-6 ... E-6 ... F#6 ...",
        "G-612 ... ... ... E-6 ... C-6 ... E-6 ... G-6 ... A-6 ... G-6 ...",
        "F#612 ...*5 E-6 ... D-6 ... ... ... === ... ... ...",
        // B
        "E-512 ... G-5 ... B-5 ... ... ... A-5 ... G-5 ... F#5 ... E-5 ...",
        "D-512 ... F#5 ... B-5 ... ... ... A-5 ... F#5 ... D-5 ... ... ...",
        "E-512 ... G-5 ... C-6 ... ... ... B-5 ... C-6 ... D-6 ... E-6 ...",
        "D-612 ...*7 B-5 ... G-5 ... === ...*3",
        "C-612 ... ... A-5 ... ... E-5 ... ... A-5 ... C-6 ... E-6 ... ...",
        "F#612 ... ... D-6 ... ... A-5 ... ... D-6 ... F#6 ... A-6 ... ...",
        "G-612 ...*11 F#6 ... E-6 ...",
        "D-612 ...*7 === ...*7",
        // bridge
        "C-612 ...*5 A-5 ... F-5 ...*3 A-5 ... C-6 ...",
        "G-612 ...*5 E-6 ... C-6 ...*3 E-6 ... G-6 ...",
        "F#612 ...*3 E-6 ...*3 D-6 ...*3 C-6 ...*3",
        "A-512 ... B-5 ... C-6 ... D-6 ... E-6 ... F#6 ... G-6 ... A-6 ...",
    ],
    order: &[
        // intro: G D
        [(H_INTRO, 0), (H_REST, 0), (H_MAJ, 7)],
        [(H_ROLL, 2), (H_REST, 0), (H_MAJ, 2)],
        // A: G D Em C G D C D
        [(H_MARCH, -5), (H_L, 0), (H_MAJ, 7)],
        [(H_MARCH, 2), (H_L + 1, 0), (H_MAJ, 2)],
        [(H_MARCH, 4), (H_L + 2, 0), (H_MIN, 4)],
        [(H_MARCH, 0), (H_L + 3, 0), (H_MAJ, 0)],
        [(H_MARCH, -5), (H_L + 4, 0), (H_MAJ, 7)],
        [(H_MARCH, 2), (H_L + 5, 0), (H_MAJ, 2)],
        [(H_MARCH, 0), (H_L + 6, 0), (H_MAJ, 0)],
        [(H_ROLL, 2), (H_L + 7, 0), (H_MAJ, 2)],
        // B: Em Bm C G Am D G G
        [(H_MARCH, 4), (H_L + 8, 0), (H_MIN, 4)],
        [(H_MARCH, -1), (H_L + 9, 0), (H_MIN, -1)],
        [(H_MARCH, 0), (H_L + 10, 0), (H_MAJ, 0)],
        [(H_MARCH, -5), (H_L + 11, 0), (H_MAJ, 7)],
        [(H_MARCH, -3), (H_L + 12, 0), (H_MIN, 9)],
        [(H_MARCH, 2), (H_L + 13, 0), (H_MAJ, 2)],
        [(H_MARCH, -5), (H_L + 14, 0), (H_MAJ, 7)],
        [(H_ROLL, -5), (H_L + 15, 0), (H_MAJ, 7)],
        // bridge: F C D D
        [(H_MARCH, 5), (H_L + 16, 0), (H_MAJ, 5)],
        [(H_MARCH, 0), (H_L + 17, 0), (H_MAJ, 0)],
        [(H_MARCH, 2), (H_L + 18, 0), (H_MAJ, 2)],
        [(H_INTRO, 2), (H_L + 19, 0), (H_MAJ, 2)],
        // A again, high stabs
        [(H_MARCH, -5), (H_L, 0), (H_HI, -5)],
        [(H_MARCH, 2), (H_L + 1, 0), (H_HI, 2)],
        [(H_MARCH, 4), (H_L + 2, 0), (H_MIN, 4)],
        [(H_MARCH, 0), (H_L + 3, 0), (H_HI, 0)],
        [(H_MARCH, -5), (H_L + 4, 0), (H_HI, -5)],
        [(H_MARCH, 2), (H_L + 5, 0), (H_HI, 2)],
        [(H_MARCH, 0), (H_L + 6, 0), (H_HI, 0)],
        [(H_ROLL, 2), (H_L + 7, 0), (H_MAJ, 2)],
    ],
    loop_to: Some(2),
};

// ---------------------------------------------------------------------------
// Level 6 "chase": D minor, tempo 4 (fast), 16th bass, filter-sweep arps.
// Intro (2 bars), A: Dm Dm Bb C Dm Dm Bb A. B: Gm Gm Dm Dm Bb C A A.
// Bridge: F C Gm A F C Bb A (half-time lead). A an octave up, then B again.
// ---------------------------------------------------------------------------

const C_RUN: u8 = 0;
const C_FILL: u8 = 1;
const C_INTRO: u8 = 2;
const C_MIN: u8 = 3;
const C_MAJ: u8 = 4;
const C_REST: u8 = 5;
const C_L: u8 = 6;

pub static LEVEL6: SongDef = SongDef {
    tempo: 4,
    volume: 12,
    patterns: &[
        "C-303 C-200 C-3 C-2 D-404 C-200 C-3 C-2 C-303 C-200 C-3 C-2 D-404 C-200 C-3 D-404",
        "C-303 C-200 C-3 C-2 D-404 C-200 C-3 C-2 C-413 C-4 A-3 A-3 G-3 G-3 D-404 D-4",
        "C-303 ... C-200 ... C-303 ... C-200 ... C-303 ... C-200 ... C-303 C-200 C-3 C-2",
        "C-414A37 ...*7 C-4A37 ...*7",
        "C-414A47 ...*7 C-4A47 ...*7",
        "=== ...*15",
        // A
        "D-516 D-5 ... A-5 ... ... G-5 F-5 E-5 ... F-5 ... D-5 ... ... ...",
        "D-516 D-5 ... A-5 ... ... A#5 A-5 G-5 ... A-5 ... F-5 ... E-5 ...",
        "D-516 ... F-5 ... A#5 ... D-6 ... C-6 ... A#5 ... A-5 ... F-5 ...",
        "E-516 ... G-5 ... C-6 ... E-6 ... D-6 ... C-6 ... A#5 ... G-5 ...",
        "F-516 F-5 ... C-6 ... ... A#5 A-5 G-5 ... A-5 ... D-6 ... ... ...",
        "D-616 ... C-6 ... A#5 ... A-5 ... G-5 ... F-5 ... E-5 ... D-5 ...",
        "C#516 ... E-5 ... A-5 ... C#6 ... E-6 ...*5 === ...",
        // B
        "G-516 ...*3 A#5 ...*3 D-6 ... C-6 ... A#5 ... A-5 ...",
        "G-516 ...*3 D-6 ...*3 G-6 ... F-6 ... D-6 ... A#5 ...",
        "A-516 ...*3 F-5 ...*3 D-5 ... E-5 ... F-5 ... A-5 ...",
        "D-616 ...*11 === ...*3",
        "F-516 ... A#5 ... D-6 ... F-6 ... E-6 ... D-6 ... C-6 ... A#5 ...",
        "G-516 ... C-6 ... E-6 ... G-6 ... F-6 ... E-6 ... D-6 ... C-6 ...",
        "C#616 ...*7 E-6 ...*7",
        "A-516 ... C#6 ... E-6 ... A-6 ... ...*7 ===",
        // bridge
        "A-516 ...*7 C-6 ...*7",
        "G-516 ...*7 E-5 ...*7",
        "D-516 ...*7 A#5 ...*7",
        "C#616 ...*7 A-5 ...*7",
        "D-616 ...*7 F-6 ...*7",
        "E-616 ... C#6 ... A-5 ... E-5 ... C#5 ... E-5 ... A-5 ... C#6 ...",
    ],
    order: &[
        // intro: Dm A
        [(C_INTRO, 2), (C_REST, 0), (C_MIN, 2)],
        [(C_INTRO, -3), (C_REST, 0), (C_MAJ, 9)],
        // A: Dm Dm Bb C Dm Dm Bb A
        [(C_RUN, 2), (C_L, 0), (C_MIN, 2)],
        [(C_RUN, 2), (C_L + 1, 0), (C_MIN, 2)],
        [(C_RUN, -2), (C_L + 2, 0), (C_MAJ, -2)],
        [(C_RUN, 0), (C_L + 3, 0), (C_MAJ, 0)],
        [(C_RUN, 2), (C_L, 0), (C_MIN, 2)],
        [(C_RUN, 2), (C_L + 4, 0), (C_MIN, 2)],
        [(C_RUN, -2), (C_L + 5, 0), (C_MAJ, -2)],
        [(C_FILL, -3), (C_L + 6, 0), (C_MAJ, 9)],
        // B: Gm Gm Dm Dm Bb C A A
        [(C_RUN, -5), (C_L + 7, 0), (C_MIN, 7)],
        [(C_RUN, -5), (C_L + 8, 0), (C_MIN, 7)],
        [(C_RUN, 2), (C_L + 9, 0), (C_MIN, 2)],
        [(C_RUN, 2), (C_L + 10, 0), (C_MIN, 2)],
        [(C_RUN, -2), (C_L + 11, 0), (C_MAJ, -2)],
        [(C_RUN, 0), (C_L + 12, 0), (C_MAJ, 0)],
        [(C_RUN, -3), (C_L + 13, 0), (C_MAJ, 9)],
        [(C_FILL, -3), (C_L + 14, 0), (C_MAJ, 9)],
        // bridge: F C Gm A F C Bb A
        [(C_INTRO, 5), (C_L + 15, 0), (C_MAJ, 5)],
        [(C_INTRO, 0), (C_L + 16, 0), (C_MAJ, 0)],
        [(C_INTRO, -5), (C_L + 17, 0), (C_MIN, 7)],
        [(C_INTRO, -3), (C_L + 18, 0), (C_MAJ, 9)],
        [(C_INTRO, 5), (C_L + 15, 0), (C_MAJ, 5)],
        [(C_INTRO, 0), (C_L + 16, 0), (C_MAJ, 0)],
        [(C_RUN, -2), (C_L + 19, 0), (C_MAJ, -2)],
        [(C_FILL, -3), (C_L + 20, 0), (C_MAJ, 9)],
        // A one octave up
        [(C_RUN, 2), (C_L, 12), (C_MIN, 2)],
        [(C_RUN, 2), (C_L + 1, 12), (C_MIN, 2)],
        [(C_RUN, -2), (C_L + 2, 12), (C_MAJ, -2)],
        [(C_RUN, 0), (C_L + 3, 12), (C_MAJ, 0)],
        [(C_RUN, 2), (C_L, 12), (C_MIN, 2)],
        [(C_RUN, 2), (C_L + 4, 12), (C_MIN, 2)],
        [(C_RUN, -2), (C_L + 5, 0), (C_MAJ, -2)],
        [(C_FILL, -3), (C_L + 6, 0), (C_MAJ, 9)],
        // B again, chords one octave up
        [(C_RUN, -5), (C_L + 7, 0), (C_MIN, -5)],
        [(C_RUN, -5), (C_L + 8, 0), (C_MIN, -5)],
        [(C_RUN, 2), (C_L + 9, 0), (C_MIN, 14)],
        [(C_RUN, 2), (C_L + 10, 0), (C_MIN, 14)],
        [(C_RUN, -2), (C_L + 11, 0), (C_MAJ, 10)],
        [(C_RUN, 0), (C_L + 12, 0), (C_MAJ, 12)],
        [(C_RUN, -3), (C_L + 13, 0), (C_MAJ, 9)],
        [(C_FILL, -3), (C_L + 14, 0), (C_MAJ, 9)],
    ],
    loop_to: Some(2),
};

// ---------------------------------------------------------------------------
// Level 7 "melancholy waltz": B minor, 3/4 (12 rows per bar), tempo 7.
// Intro (2 bars), A: Bm Em A D G Em F# F#. B: G A D Bm Em F# Bm Bm.
// Bridge: D A Bm F#m G D Em F#. A one octave up. Oom-pah-pah: bass on the
// first beat, soft chords on beats two and three.
// ---------------------------------------------------------------------------

const W_BASS: u8 = 0;
const W_WALK: u8 = 1;
const W_MIN: u8 = 2;
const W_MAJ: u8 = 3;
const W_REST: u8 = 4;
const W_L: u8 = 5;

pub static LEVEL7: SongDef = SongDef {
    tempo: 7,
    volume: 15,
    patterns: &[
        "C-211 ...*3 C-305 ...*3 C-305 ...*3",
        "C-211 ...*3 G-2 ...*3 C-3 ...*3",
        "... ...*3 C-409A37 ...*3 C-4A37 ...*3",
        "... ...*3 C-409A47 ...*3 C-4A47 ...*3",
        "=== ...*11",
        // A
        "F#517 ...*5 D-5 ... C#5 ... D-5 ...",
        "B-517 ...*5 G-5 ... F#5 ... E-5 ...",
        "E-517 ...*3 C#5 ...*3 A-4 ...*3",
        "F#517 ...*7 === ...*3",
        "B-517 ...*5 D-6 ... C#6 ... B-5 ...",
        "G-517 ...*5 B-5 ... A-5 ... G-5 ...",
        "F#517 ...*3 A#5 ...*3 C#6 ...*3",
        "C#617 ...*5 A#5 ...*3 === ...",
        // B
        "D-617 ...*3 B-5 ... D-6 ... G-6 ...*3",
        "E-617 ...*3 C#6 ... E-6 ... A-6 ...*3",
        "F#617 ...*5 E-6 ... D-6 ... C#6 ...",
        "D-617 ...*7 B-5 ...*3",
        "G-517 ... A-5 ... B-5 ... E-6 ...*5",
        "C#617 ...*3 A#5 ...*3 F#5 ...*3",
        "B-517 ...*11",
        "=== ...*7 F#517 ... A-5 ...",
        // bridge
        "A-517 ...*5 F#5 ...*5",
        "E-517 ...*5 C#5 ...*5",
        "D-517 ...*5 F#5 ...*5",
        "C#517 ...*5 A-4 ...*5",
        "B-417 ... D-5 ... G-5 ... B-5 ...*5",
        "A-517 ... F#5 ... D-5 ... A-5 ...*5",
        "G-517 ... B-5 ... E-6 ... G-6 ...*5",
        "F#617 ...*5 E-6 ... C#6 ... A#5 ...",
    ],
    order: &[
        // intro: Bm F#
        [(W_BASS, -1), (W_REST, 0), (W_MIN, 11)],
        [(W_BASS, 6), (W_REST, 0), (W_MAJ, 6)],
        // A: Bm Em A D G Em F# F#
        [(W_BASS, -1), (W_L, 0), (W_MIN, 11)],
        [(W_BASS, 4), (W_L + 1, 0), (W_MIN, 4)],
        [(W_BASS, -3), (W_L + 2, 0), (W_MAJ, 9)],
        [(W_BASS, 2), (W_L + 3, 0), (W_MAJ, 2)],
        [(W_BASS, -5), (W_L + 4, 0), (W_MAJ, 7)],
        [(W_BASS, 4), (W_L + 5, 0), (W_MIN, 4)],
        [(W_BASS, 6), (W_L + 6, 0), (W_MAJ, 6)],
        [(W_WALK, 6), (W_L + 7, 0), (W_MAJ, 6)],
        // B: G A D Bm Em F# Bm Bm
        [(W_WALK, -5), (W_L + 8, 0), (W_MAJ, 7)],
        [(W_WALK, -3), (W_L + 9, 0), (W_MAJ, 9)],
        [(W_WALK, 2), (W_L + 10, 0), (W_MAJ, 2)],
        [(W_WALK, -1), (W_L + 11, 0), (W_MIN, 11)],
        [(W_WALK, 4), (W_L + 12, 0), (W_MIN, 4)],
        [(W_WALK, 6), (W_L + 13, 0), (W_MAJ, 6)],
        [(W_BASS, -1), (W_L + 14, 0), (W_MIN, 11)],
        [(W_BASS, -1), (W_L + 15, 0), (W_MIN, 11)],
        // bridge: D A Bm F#m G D Em F#
        [(W_BASS, 2), (W_L + 16, 0), (W_MAJ, 2)],
        [(W_BASS, -3), (W_L + 17, 0), (W_MAJ, 9)],
        [(W_BASS, -1), (W_L + 18, 0), (W_MIN, 11)],
        [(W_BASS, 6), (W_L + 19, 0), (W_MIN, 6)],
        [(W_WALK, -5), (W_L + 20, 0), (W_MAJ, 7)],
        [(W_WALK, 2), (W_L + 21, 0), (W_MAJ, 2)],
        [(W_WALK, 4), (W_L + 22, 0), (W_MIN, 4)],
        [(W_WALK, 6), (W_L + 23, 0), (W_MAJ, 6)],
        // A one octave up, chords low
        [(W_BASS, -1), (W_L, 12), (W_MIN, -1)],
        [(W_BASS, 4), (W_L + 1, 12), (W_MIN, 4)],
        [(W_BASS, -3), (W_L + 2, 12), (W_MAJ, -3)],
        [(W_BASS, 2), (W_L + 3, 12), (W_MAJ, 2)],
        [(W_BASS, -5), (W_L + 4, 12), (W_MAJ, -5)],
        [(W_BASS, 4), (W_L + 5, 12), (W_MIN, 4)],
        [(W_BASS, 6), (W_L + 6, 12), (W_MAJ, 6)],
        [(W_WALK, 6), (W_L + 7, 0), (W_MAJ, 6)],
    ],
    loop_to: Some(2),
};

// ---------------------------------------------------------------------------
// Level 8 "funky groove": E dorian, tempo 6, syncopated slap bass,
// off-beat seventh-chord stabs, lead with slides and portamento.
// Intro (2 bars, bass solo), A: Em7 A7 Em7 A7 Em7 A7 Cmaj7 Bm7.
// B: Cmaj7 Bm7 Am7 Bm7 C D Em Em. Bridge: Am7 D7 Gmaj7 Cmaj7.
// A again with the busier bass and high stabs.
// ---------------------------------------------------------------------------

const F_GROOVE: u8 = 0;
const F_GROOVE2: u8 = 1;
const F_INTRO: u8 = 2;
const F_MIN7: u8 = 3;
const F_DOM7: u8 = 4;
const F_MAJ7: u8 = 5;
const F_REST: u8 = 6;
const F_L: u8 = 7;

pub static LEVEL8: SongDef = SongDef {
    tempo: 6,
    volume: 15,
    patterns: &[
        "C-303 ... C-315 ... D-404 C-215 ... C-3 ... C-2 C-303 ... D-404 ... A#215 B-2",
        "C-303 ... C-315 C-3 D-404 ... G-215 ... C-303 C-215 ... D-3 D-404 ... D#315 E-3",
        "C-315 ... ... C-3 ... ... C-2 ... C-3 ... ... C-3 ... A#2 B-2 ...",
        "... ... C-402A3A ... ... ... ... C-4A3A ... ... C-4A3A ...*5",
        "... ... C-402A4A ... ... ... ... C-4A4A ... ... C-4A4A ...*5",
        "... ... C-402A4B ... ... ... ... C-4A4B ... ... C-4A4B ...*5",
        "=== ...*15",
        // A
        "E-501 ... G-5 ... ... A-5 ... B-5P20 ...*4 D-6 ... B-5 ...",
        "C#601 ... ... B-5 ... A-5 ... G-5 ... ... E-5 ... G-5 A-5 ... ...",
        "B-501 ... ... B-5 ... D-6 ... ... E-6 ... D-6 ... B-5 ... A-5 ...",
        "G-501 ... ... E-5 ... ... C#5 ... E-5 ... ... ... ===*4",
        "C#601 ... ... E-6 ... C#6 ... A-5 ... ... G-5 ... F#5 ... E-5 ...",
        "G-501 ... B-5 ... ... E-6 ... ... D-6 ... B-5 ... G-5 ... E-5 ...",
        "F#501 ...*5 A-5 ... B-5U08 ...*7",
        // B
        "E-601 ...*3 D-6 ... B-5 ... G-5 ...*3 E-5 ... G-5 ...",
        "F#601 ...*3 D-6 ... B-5 ... A-5 ...*3 F#5 ... A-5 ...",
        "E-601 ...*3 C-6 ... A-5 ... G-5 ...*3 E-5 ... G-5 ...",
        "D-601 ...*3 B-5 ... A-5 ... F#5 ...*3 === ...*3",
        "G-501 ... C-6 ... E-6 ... G-6 ...*3 E-6 ... C-6 ...*3",
        "A-501 ... D-6 ... F#6 ... A-6 ...*3 F#6 ... D-6 ...*3",
        "E-601 ...*7 B-5D04 ...*7",
        "=== ...*11 B-501 ... D-6 ...",
        // bridge
        "C-601 ...*5 A-5 ...*5 G-5 ... E-5 ...",
        "F#501 ...*5 A-5 ...*5 C-6 ... D-6 ...",
        "B-501 ...*7 D-6 ...*7",
        "E-601 ...*5 D-6 ... C-6 ... B-5 ... A-5 ... G-5 ...",
    ],
    order: &[
        // intro: Em7 A7 (bass solo)
        [(F_INTRO, 4), (F_REST, 0), (F_REST, 0)],
        [(F_INTRO, -3), (F_REST, 0), (F_REST, 0)],
        // A: Em7 A7 Em7 A7 Em7 A7 Cmaj7 Bm7
        [(F_GROOVE, 4), (F_L, 0), (F_MIN7, 4)],
        [(F_GROOVE, -3), (F_L + 1, 0), (F_DOM7, 9)],
        [(F_GROOVE, 4), (F_L + 2, 0), (F_MIN7, 4)],
        [(F_GROOVE, -3), (F_L + 3, 0), (F_DOM7, 9)],
        [(F_GROOVE, 4), (F_L, 0), (F_MIN7, 4)],
        [(F_GROOVE, -3), (F_L + 4, 0), (F_DOM7, 9)],
        [(F_GROOVE, 0), (F_L + 5, 0), (F_MAJ7, 0)],
        [(F_GROOVE2, -1), (F_L + 6, 0), (F_MIN7, -1)],
        // B: Cmaj7 Bm7 Am7 Bm7 C D Em Em
        [(F_GROOVE, 0), (F_L + 7, 0), (F_MAJ7, 0)],
        [(F_GROOVE, -1), (F_L + 8, 0), (F_MIN7, -1)],
        [(F_GROOVE, -3), (F_L + 9, 0), (F_MIN7, 9)],
        [(F_GROOVE, -1), (F_L + 10, 0), (F_MIN7, -1)],
        [(F_GROOVE2, 0), (F_L + 11, 0), (F_MAJ7, 0)],
        [(F_GROOVE2, 2), (F_L + 12, 0), (F_DOM7, 2)],
        [(F_GROOVE, 4), (F_L + 13, 0), (F_MIN7, 4)],
        [(F_GROOVE2, 4), (F_L + 14, 0), (F_MIN7, 4)],
        // bridge: Am7 D7 Gmaj7 Cmaj7
        [(F_GROOVE2, -3), (F_L + 15, 0), (F_MIN7, 9)],
        [(F_GROOVE2, 2), (F_L + 16, 0), (F_DOM7, 2)],
        [(F_GROOVE2, -5), (F_L + 17, 0), (F_MAJ7, 7)],
        [(F_GROOVE2, 0), (F_L + 18, 0), (F_MAJ7, 0)],
        // A again: busier bass, high stabs
        [(F_GROOVE2, 4), (F_L, 0), (F_MIN7, 16)],
        [(F_GROOVE2, -3), (F_L + 1, 0), (F_DOM7, 9)],
        [(F_GROOVE2, 4), (F_L + 2, 0), (F_MIN7, 16)],
        [(F_GROOVE2, -3), (F_L + 3, 0), (F_DOM7, 9)],
        [(F_GROOVE2, 4), (F_L, 0), (F_MIN7, 16)],
        [(F_GROOVE2, -3), (F_L + 4, 0), (F_DOM7, 9)],
        [(F_GROOVE2, 0), (F_L + 5, 0), (F_MAJ7, 12)],
        [(F_GROOVE, -1), (F_L + 6, 0), (F_MIN7, 11)],
    ],
    loop_to: Some(2),
};

// ---------------------------------------------------------------------------
// Level 9 "epic anthem": C minor, tempo 7, filtered saw bass, PWM brass lead.
// Intro (2 bars), A: Cm Ab Eb Bb Cm Ab Fm G. B: Ab Bb Cm Cm Ab Bb G G.
// Bridge: Fm Cm Ab A (pivot). A again a whole tone up in D minor, then a
// G turnaround bar that leads back to C minor for the loop.
// ---------------------------------------------------------------------------

const E_DRIVE: u8 = 0;
const E_BIG: u8 = 1;
const E_INTRO: u8 = 2;
const E_MIN: u8 = 3;
const E_MAJ: u8 = 4;
const E_SMIN: u8 = 5;
const E_SMAJ: u8 = 6;
const E_REST: u8 = 7;
const E_L: u8 = 8;

pub static LEVEL9: SongDef = SongDef {
    tempo: 7,
    volume: 12,
    patterns: &[
        "C-303 ... C-207 ... C-3 ... C-2 ... D-404 ... C-207 ... C-3 ... C-2 ...",
        "C-303 ... C-207 ... C-303 ... C-207 ... D-404 ... C-207 ... C-303 D-404 D-4 D-4",
        "C-207 ...*15",
        "C-402A37 ...*15",
        "C-402A47 ...*15",
        "C-402A37 ... C-4A37 ... C-4A37 ... C-4A37 ... C-4A37 ... C-4A37 ... C-4A37 ... C-4A37 ...",
        "C-402A47 ... C-4A47 ... C-4A47 ... C-4A47 ... C-4A47 ... C-4A47 ... C-4A47 ... C-4A47 ...",
        "=== ...*15",
        // A
        "G-512 ...*5 C-6 ... D-6 ... D#6 ...*5",
        "D-612 ... C-6 ...*3 G#5 ...*3 C-6 ... D#6 ...*3",
        "D#612 ...*3 D-6 ... A#5 ... G-5 ...*7",
        "F-512 ...*3 G-5 ...*3 A#5 ...*3 D-6 ...*3",
        "G-612 ...*5 F-6 ... D#6 ... D-6 ... C-6 ... D#6 ...",
        "C-612 ...*5 D#6 ... D-6 ... C-6 ... G#5 ...*3",
        "G#512 ...*3 C-6 ...*3 F-6 ...*3 D#6 ... D-6 ...",
        "D-612 ...*7 B-5 ...*3 === ...*3",
        // B
        "D#612 ... D#6 ... D#6 ... F-6 ... D#6 ...*3 C-6 ...*3",
        "D-612 ... D-6 ... D-6 ... D#6 ... F-6 ...*7",
        "G-612 ...*7 D#6 ...*3 C-6 ...*3",
        "C-612 ...*11 === ...*3",
        "C-712 ...*3 A#6 ...*3 G#6 ...*3 G-6 ...*3",
        "F-612 ...*3 G-6 ...*3 A#6 ...*7",
        "B-612 ...*7 G-6 ...*7",
        "D-612 ...*3 F-6 ...*3 G-6 ...*3 B-6 ...*3",
        // bridge
        "C-612 ...*7 G#5 ...*7",
        "G-512 ...*7 D#5 ...*7",
        "C-612 ...*7 D#6 ...*7",
        "C#612 ... E-6 ... A-6 ...*5 G-6 ... F-6 ... E-6 ...",
    ],
    order: &[
        // intro: Cm G
        [(E_INTRO, 0), (E_REST, 0), (E_MIN, 0)],
        [(E_INTRO, -5), (E_REST, 0), (E_MAJ, 7)],
        // A: Cm Ab Eb Bb Cm Ab Fm G
        [(E_DRIVE, 0), (E_L, 0), (E_MIN, 0)],
        [(E_DRIVE, -4), (E_L + 1, 0), (E_MAJ, 8)],
        [(E_DRIVE, 3), (E_L + 2, 0), (E_MAJ, 3)],
        [(E_DRIVE, -2), (E_L + 3, 0), (E_MAJ, -2)],
        [(E_DRIVE, 0), (E_L + 4, 0), (E_MIN, 0)],
        [(E_DRIVE, -4), (E_L + 5, 0), (E_MAJ, 8)],
        [(E_DRIVE, 5), (E_L + 6, 0), (E_MIN, 5)],
        [(E_BIG, -5), (E_L + 7, 0), (E_MAJ, 7)],
        // B: Ab Bb Cm Cm Ab Bb G G
        [(E_DRIVE, -4), (E_L + 8, 0), (E_SMAJ, 8)],
        [(E_DRIVE, -2), (E_L + 9, 0), (E_SMAJ, 10)],
        [(E_DRIVE, 0), (E_L + 10, 0), (E_SMIN, 0)],
        [(E_BIG, 0), (E_L + 11, 0), (E_SMIN, 0)],
        [(E_DRIVE, -4), (E_L + 12, 0), (E_SMAJ, 8)],
        [(E_DRIVE, -2), (E_L + 13, 0), (E_SMAJ, 10)],
        [(E_DRIVE, -5), (E_L + 14, 0), (E_SMAJ, 7)],
        [(E_BIG, -5), (E_L + 15, 0), (E_SMAJ, 7)],
        // bridge: Fm Cm Ab A
        [(E_INTRO, 5), (E_L + 16, 0), (E_MIN, 5)],
        [(E_INTRO, 0), (E_L + 17, 0), (E_MIN, 0)],
        [(E_INTRO, -4), (E_L + 18, 0), (E_MAJ, 8)],
        [(E_BIG, -3), (E_L + 19, 0), (E_SMAJ, 9)],
        // A in D minor: Dm Bb F C Dm Bb Gm A
        [(E_BIG, 2), (E_L, 2), (E_SMIN, 2)],
        [(E_DRIVE, -2), (E_L + 1, 2), (E_SMAJ, 10)],
        [(E_DRIVE, 5), (E_L + 2, 2), (E_SMAJ, 5)],
        [(E_DRIVE, 0), (E_L + 3, 2), (E_SMAJ, 0)],
        [(E_BIG, 2), (E_L + 4, 2), (E_SMIN, 2)],
        [(E_DRIVE, -2), (E_L + 5, 2), (E_SMAJ, 10)],
        [(E_DRIVE, 7), (E_L + 6, 2), (E_SMIN, 7)],
        [(E_BIG, -3), (E_L + 7, 2), (E_SMAJ, 9)],
        // turnaround: G, back to C minor
        [(E_BIG, -5), (E_L + 15, 0), (E_MAJ, 7)],
    ],
    loop_to: Some(2),
};

// ---------------------------------------------------------------------------
// Level 10 "triumphant finale": D major, tempo 5, PWM brass lead, tom fills.
// Intro (2 bars, snare build), A: D A Bm G D A G A. B: G A F#m Bm G A D D.
// Bridge: Bb C D D Bb C A A. A again with filter-sweep chords.
// ---------------------------------------------------------------------------

const Z_DRIVE: u8 = 0;
const Z_FILL: u8 = 1;
const Z_INTRO: u8 = 2;
const Z_MAJ: u8 = 3;
const Z_MIN: u8 = 4;
const Z_SWEEP: u8 = 5;
const Z_SWEEP_MIN: u8 = 6;
const Z_REST: u8 = 7;
const Z_L: u8 = 8;

pub static LEVEL10: SongDef = SongDef {
    tempo: 5,
    volume: 15,
    patterns: &[
        "C-303 ... C-200 C-3 D-404 ... C-200 C-3 C-303 C-303 C-200 C-3 D-404 ... C-200 G-2",
        "C-303 ... C-200 C-3 D-404 ... C-200 C-3 C-413 ... A-3 ... F-3 ... D-404 D-4",
        "D-404 ...*3 D-4 ...*3 D-4 ... D-4 ... D-4 D-4 D-4 D-4",
        "C-402A47 ... C-4A47 ... C-4A47 ... C-4A47 ... C-4A47 ... C-4A47 ... C-4A47 ... C-4A47 ...",
        "C-402A37 ... C-4A37 ... C-4A37 ... C-4A37 ... C-4A37 ... C-4A37 ... C-4A37 ... C-4A37 ...",
        "C-414A47 ...*7 C-4A47 ...*7",
        "C-414A37 ...*7 C-4A37 ...*7",
        "=== ...*15",
        // A
        "A-512 ... ... D-6 ... ... F#6 ... E-6 ... D-6 ... A-5 ... ... ...",
        "C#612 ... ... E-6 ... ... A-6 ... G-6 ... F#6 ... E-6 ... ... ...",
        "D-612 ... ... F#6 ... ... B-6 ... A-6 ... F#6 ... D-6 ... ... ...",
        "B-512 ...*5 D-6 ... G-6 ...*7",
        "A-512 ... ... D-6 ... ... F#6 ... A-6 ... G-6 ... F#6 ... E-6 ...",
        "E-612 ... ... C#6 ... ... A-5 ... C#6 ... E-6 ... A-6 ... G-6 ...",
        "F#612 ...*3 E-6 ...*3 D-6 ...*3 B-5 ...*3",
        "C#612 ...*7 E-6 ...*3 === ...*3",
        // B
        "D-612 ... B-5 ... D-6 ... G-6 ...*9",
        "E-612 ... C#6 ... E-6 ... A-6 ...*9",
        "F#612 ...*3 E-6 ... C#6 ... A-5 ...*7",
        "B-512 ...*3 C#6 ... D-6 ... F#6 ...*7",
        "G-612 ...*5 F#6 ... E-6 ... D-6 ...*5",
        "E-612 ...*5 F#6 ... G-6 ... A-6 ...*5",
        "F#612 ...*15",
        "=== ...*7 A-512 ... B-5 ... C#6 ... D-6 ...",
        // bridge
        "D-612 ...*5 F-6 ... A#6 ...*7",
        "E-612 ...*5 G-6 ... C-7 ...*7",
        "A-612 ... F#6 ... D-6 ... A-5 ... D-6 ... F#6 ... A-6 ... D-7 ...",
        "C#712 ...*7 A-6 ...*7",
        "E-612 ... C#6 ... A-5 ... E-5 ... === ...*7",
    ],
    order: &[
        // intro: D A
        [(Z_INTRO, 2), (Z_REST, 0), (Z_MAJ, 2)],
        [(Z_INTRO, -3), (Z_REST, 0), (Z_MAJ, 9)],
        // A: D A Bm G D A G A
        [(Z_DRIVE, 2), (Z_L, 0), (Z_MAJ, 2)],
        [(Z_DRIVE, -3), (Z_L + 1, 0), (Z_MAJ, 9)],
        [(Z_DRIVE, -1), (Z_L + 2, 0), (Z_MIN, 11)],
        [(Z_DRIVE, -5), (Z_L + 3, 0), (Z_MAJ, 7)],
        [(Z_DRIVE, 2), (Z_L + 4, 0), (Z_MAJ, 2)],
        [(Z_DRIVE, -3), (Z_L + 5, 0), (Z_MAJ, 9)],
        [(Z_DRIVE, -5), (Z_L + 6, 0), (Z_MAJ, 7)],
        [(Z_FILL, -3), (Z_L + 7, 0), (Z_MAJ, 9)],
        // B: G A F#m Bm G A D D
        [(Z_DRIVE, -5), (Z_L + 8, 0), (Z_MAJ, 7)],
        [(Z_DRIVE, -3), (Z_L + 9, 0), (Z_MAJ, 9)],
        [(Z_DRIVE, 6), (Z_L + 10, 0), (Z_MIN, 6)],
        [(Z_DRIVE, -1), (Z_L + 11, 0), (Z_MIN, 11)],
        [(Z_DRIVE, -5), (Z_L + 12, 0), (Z_MAJ, 7)],
        [(Z_DRIVE, -3), (Z_L + 13, 0), (Z_MAJ, 9)],
        [(Z_DRIVE, 2), (Z_L + 14, 0), (Z_MAJ, 2)],
        [(Z_FILL, 2), (Z_L + 15, 0), (Z_MAJ, 2)],
        // bridge: Bb C D D Bb C A A
        [(Z_DRIVE, -2), (Z_L + 16, 0), (Z_SWEEP, -2)],
        [(Z_DRIVE, 0), (Z_L + 17, 0), (Z_SWEEP, 0)],
        [(Z_DRIVE, 2), (Z_L + 14, 0), (Z_SWEEP, 2)],
        [(Z_FILL, 2), (Z_L + 18, 0), (Z_SWEEP, 2)],
        [(Z_DRIVE, -2), (Z_L + 16, 0), (Z_SWEEP, -2)],
        [(Z_DRIVE, 0), (Z_L + 17, 0), (Z_SWEEP, 0)],
        [(Z_DRIVE, -3), (Z_L + 19, 0), (Z_SWEEP, 9)],
        [(Z_INTRO, -3), (Z_L + 20, 0), (Z_SWEEP, 9)],
        // A again with filter-sweep chords
        [(Z_DRIVE, 2), (Z_L, 0), (Z_SWEEP, 2)],
        [(Z_DRIVE, -3), (Z_L + 1, 0), (Z_SWEEP, 9)],
        [(Z_DRIVE, -1), (Z_L + 2, 0), (Z_SWEEP_MIN, 11)],
        [(Z_DRIVE, -5), (Z_L + 3, 0), (Z_SWEEP, 7)],
        [(Z_DRIVE, 2), (Z_L + 4, 0), (Z_SWEEP, 2)],
        [(Z_DRIVE, -3), (Z_L + 5, 0), (Z_SWEEP, 9)],
        [(Z_DRIVE, -5), (Z_L + 6, 0), (Z_SWEEP, 7)],
        [(Z_FILL, -3), (Z_L + 7, 0), (Z_SWEEP, 9)],
    ],
    loop_to: Some(2),
};
