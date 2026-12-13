//! Tracker-style music player and sound-effect player for the SID.
//!
//! Both players run on 50 Hz PAL frame ticks, like classic C64 players.
//!
//! Music data model:
//! - An `Instrument` has an ADSR, a wave table (one step per frame: waveform
//!   bits plus a relative or absolute pitch, with an optional loop point), a
//!   pulse-width program (ping-pong sweep), an optional filter program, an
//!   optional delayed vibrato and an optional automatic gate-off time.
//! - A pattern is a text string of rows for one voice (see `parse_pattern`).
//! - A song has an order list. Each entry holds a (pattern, transpose) pair
//!   for each of the three voices. The entry length is the length of the
//!   voice 1 pattern. Shorter patterns are padded with empty rows.
//! - Tempo is the number of frames per row.
//!
//! Pattern text: rows are separated by whitespace. `|` tokens are ignored and
//! only help readability. Each row is:
//!
//! ```text
//! NOTE [II] [Exx] [*N]
//! ```
//!
//! - `NOTE`: `C-4`, `C#4` and so on (octave 0-7), `...` for no new note,
//!   `===` for gate off (release).
//! - `II`: optional instrument number, exactly two decimal digits.
//! - `Exx`: optional effect letter with two hex digits:
//!   `A` arpeggio (x and y semitones), `U` slide up, `D` slide down,
//!   `P` portamento to the new note, `V` vibrato (speed x, depth y),
//!   `W` pulse sweep (signed), `S` filter sweep (signed), `F` filter
//!   cutoff (high 8 bits), `T` tempo, `X00` clear effect.
//! - `*N`: repeat the row N times in total (only useful for `...`).
//!
//! An effect lasts until the next note or the next effect on that voice.
//! `S` and `F` act on the shared filter program. They do nothing until an
//! instrument with a filter program has played a note, and the cutoff stays
//! inside that program's `lo..hi` range when the range is not empty.

use crate::sid::{ctrl, Sid, PAL_CLOCK};

/// Pitch of a wave table step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pitch {
    /// Semitones relative to the played note.
    Rel(i8),
    /// Absolute note number (0 = C-0).
    Abs(u8),
}

/// One frame of an instrument wave table. `ctrl` holds the waveform,
/// ring, sync and test bits. The player adds the gate bit.
#[derive(Clone, Copy, Debug)]
pub struct WaveStep {
    pub ctrl: u8,
    pub pitch: Pitch,
}

/// Pulse width program: starts at `start` and sweeps by `speed` per frame,
/// bouncing between `lo` and `hi`. All values are 12-bit.
#[derive(Clone, Copy, Debug)]
pub struct PulseProg {
    pub start: u16,
    pub speed: i16,
    pub lo: u16,
    pub hi: u16,
}

/// Filter program, started when an instrument that has one plays a note.
/// The cutoff (11-bit) starts at `start` and sweeps by `speed` per frame,
/// bouncing between `lo` and `hi`.
#[derive(Clone, Copy, Debug)]
pub struct FilterProg {
    /// Filter mode bits (`sid::fmode::LP`, `BP`, `HP`).
    pub mode: u8,
    /// Resonance 0-15.
    pub res: u8,
    pub start: u16,
    pub speed: i16,
    pub lo: u16,
    pub hi: u16,
}

#[derive(Clone, Copy, Debug)]
pub struct Instrument {
    pub ad: u8,
    pub sr: u8,
    pub wave: &'static [WaveStep],
    /// Wave table index to jump to after the last step. `None` holds the last step.
    pub wave_loop: Option<u8>,
    pub pulse: PulseProg,
    pub filter: Option<FilterProg>,
    /// Instrument vibrato: frames of delay, speed and depth (0 = none).
    pub vib_delay: u8,
    pub vib_speed: u8,
    pub vib_depth: u8,
    /// Release the gate automatically after this many frames (0 = hold).
    pub gate_frames: u8,
    /// Gate off with zero ADSR on the frame before each new note.
    pub hard_restart: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    Arp(u8, u8),
    SlideUp(u8),
    SlideDown(u8),
    Porta(u8),
    Vibrato(u8, u8),
    PulseSweep(i8),
    FilterSweep(i8),
    FilterCut(u8),
    Tempo(u8),
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteCmd {
    None,
    Note(u8),
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub note: NoteCmd,
    pub inst: Option<u8>,
    pub fx: Effect,
}

const EMPTY_ROW: Row = Row { note: NoteCmd::None, inst: None, fx: Effect::None };

/// Song source data, written as Rust constants.
#[derive(Clone, Copy, Debug)]
pub struct SongDef {
    pub tempo: u8,
    /// SID master volume 0-15 (15 for most songs; lower to balance loud songs).
    pub volume: u8,
    pub patterns: &'static [&'static str],
    /// Each entry: (pattern index, transpose in semitones) for voices 1, 2, 3.
    pub order: &'static [[(u8, i8); 3]],
    /// Order index to loop to at the end. `None` plays once.
    pub loop_to: Option<u8>,
}

/// A parsed song, ready for the player.
#[derive(Clone, Debug)]
pub struct Song {
    pub tempo: u8,
    /// SID master volume 0-15.
    pub volume: u8,
    pub patterns: Vec<Vec<Row>>,
    pub order: Vec<[(u8, i8); 3]>,
    pub loop_to: Option<usize>,
}

impl Song {
    pub fn compile(def: &SongDef) -> Result<Song, String> {
        let mut patterns = Vec::with_capacity(def.patterns.len());
        for (i, p) in def.patterns.iter().enumerate() {
            patterns.push(parse_pattern(p).map_err(|e| format!("pattern {i}: {e}"))?);
        }
        for (i, e) in def.order.iter().enumerate() {
            for (p, _) in e {
                if *p as usize >= patterns.len() {
                    return Err(format!("order {i}: pattern {p} missing"));
                }
            }
        }
        if def.order.is_empty() {
            return Err("empty order list".into());
        }
        Ok(Song {
            tempo: def.tempo.max(1),
            volume: def.volume.min(15),
            patterns,
            order: def.order.to_vec(),
            loop_to: def.loop_to.map(|l| l as usize),
        })
    }

    fn entry_len(&self, pos: usize) -> usize {
        self.patterns[self.order[pos][0].0 as usize].len().max(1)
    }

    /// Total play time in frames of one pass, ignoring tempo effects.
    pub fn frames_one_pass(&self) -> u32 {
        let rows: usize = (0..self.order.len()).map(|p| self.entry_len(p)).sum();
        rows as u32 * self.tempo as u32
    }

    /// Play time in frames of the looping part (from the loop point to the end).
    pub fn frames_loop(&self) -> Option<u32> {
        let l = self.loop_to?;
        let rows: usize = (l..self.order.len()).map(|p| self.entry_len(p)).sum();
        Some(rows as u32 * self.tempo as u32)
    }

    fn row(&self, pos: usize, row: usize, voice: usize) -> (Row, i8) {
        let (p, tr) = self.order[pos][voice];
        let pat = &self.patterns[p as usize];
        (pat.get(row).copied().unwrap_or(EMPTY_ROW), tr)
    }

    fn next_pos(&self, pos: usize, row: usize) -> Option<(usize, usize)> {
        if row + 1 < self.entry_len(pos) {
            Some((pos, row + 1))
        } else if pos + 1 < self.order.len() {
            Some((pos + 1, 0))
        } else {
            self.loop_to.map(|l| (l, 0))
        }
    }
}

fn parse_note(s: &str) -> Result<NoteCmd, String> {
    let b = s.as_bytes();
    if s == "..." {
        return Ok(NoteCmd::None);
    }
    if s == "===" {
        return Ok(NoteCmd::Off);
    }
    let base = match b[0] {
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => return Err(format!("bad note '{s}'")),
    };
    let acc = match b[1] {
        b'-' => 0,
        b'#' => 1,
        _ => return Err(format!("bad accidental in '{s}'")),
    };
    if !(b'0'..=b'7').contains(&b[2]) {
        return Err(format!("bad octave in '{s}'"));
    }
    Ok(NoteCmd::Note(((b[2] - b'0') * 12 + base + acc) as u8))
}

fn parse_row(tok: &str) -> Result<(Row, usize), String> {
    let (body, count) = match tok.split_once('*') {
        Some((b, n)) => (b, n.parse::<usize>().map_err(|_| format!("bad repeat in '{tok}'"))?),
        None => (tok, 1),
    };
    if body.len() < 3 || !body.is_ascii() {
        return Err(format!("bad row '{tok}'"));
    }
    let note = parse_note(&body[..3])?;
    let mut rest = &body[3..];
    let mut inst = None;
    if rest.len() >= 2 && rest.as_bytes()[0].is_ascii_digit() {
        inst = Some(rest[..2].parse::<u8>().map_err(|_| format!("bad instrument in '{tok}'"))?);
        rest = &rest[2..];
    }
    let mut fx = Effect::None;
    if !rest.is_empty() {
        if rest.len() != 3 {
            return Err(format!("bad effect in '{tok}'"));
        }
        let v = u8::from_str_radix(&rest[1..], 16).map_err(|_| format!("bad effect value in '{tok}'"))?;
        let (hi, lo) = (v >> 4, v & 15);
        fx = match rest.as_bytes()[0] {
            b'A' => Effect::Arp(hi, lo),
            b'U' => Effect::SlideUp(v),
            b'D' => Effect::SlideDown(v),
            b'P' => Effect::Porta(v),
            b'V' => Effect::Vibrato(hi, lo),
            b'W' => Effect::PulseSweep(v as i8),
            b'S' => Effect::FilterSweep(v as i8),
            b'F' => Effect::FilterCut(v),
            b'T' => Effect::Tempo(v),
            b'X' => Effect::Clear,
            _ => return Err(format!("unknown effect in '{tok}'")),
        };
    }
    Ok((Row { note, inst, fx }, count.max(1)))
}

/// Parse one pattern string into rows.
pub fn parse_pattern(s: &str) -> Result<Vec<Row>, String> {
    let mut rows = Vec::new();
    for tok in s.split_whitespace() {
        if tok == "|" {
            continue;
        }
        let (row, n) = parse_row(tok)?;
        for _ in 0..n {
            rows.push(row);
        }
    }
    Ok(rows)
}

/// SID frequency register value for a note number (0 = C-0, 57 = A-4 = 440 Hz).
pub fn note_freq(note: i32) -> u32 {
    let hz = 440.0 * 2f64.powf((note as f64 - 57.0) / 12.0);
    ((hz * 16_777_216.0 / PAL_CLOCK as f64).round() as u32).min(0xffff)
}

/// Precomputed frequency table for notes 0..=95.
#[derive(Clone, Debug)]
pub struct FreqTable([u16; 96]);

impl FreqTable {
    pub fn new() -> Self {
        let mut t = [0u16; 96];
        for (i, v) in t.iter_mut().enumerate() {
            *v = note_freq(i as i32) as u16;
        }
        FreqTable(t)
    }

    #[inline]
    pub fn get(&self, note: i32) -> i32 {
        self.0[note.clamp(0, 95) as usize] as i32
    }
}

impl Default for FreqTable {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, Debug)]
struct Chan {
    active: bool,
    note: i32,
    inst: usize,
    gate: bool,
    wave_pos: usize,
    frames: u32,
    slide: i32,
    fx: Effect,
    arp_pos: u8,
    vib_phase: u8,
    pulse: i32,
    pulse_speed: i32,
    last_ctrl: u8,
}

impl Chan {
    const fn new() -> Self {
        Chan {
            active: false,
            note: 0,
            inst: 0,
            gate: false,
            wave_pos: 0,
            frames: 0,
            slide: 0,
            fx: Effect::None,
            arp_pos: 0,
            vib_phase: 0,
            pulse: 0x800,
            pulse_speed: 0,
            last_ctrl: 0,
        }
    }
}

/// Plays a `Song` on one SID. Call `tick` once per 50 Hz frame.
#[derive(Clone, Debug)]
pub struct MusicPlayer {
    instruments: &'static [Instrument],
    freqs: FreqTable,
    playing: bool,
    pos: usize,
    row: usize,
    tick: u8,
    tempo: u8,
    volume: u8,
    chans: [Chan; 3],
    filter_owner: Option<usize>,
    filter_prog: Option<FilterProg>,
    cutoff: i32,
    filter_speed: i32,
    filter_mode: u8,
}

impl MusicPlayer {
    pub fn new(instruments: &'static [Instrument]) -> Self {
        MusicPlayer {
            instruments,
            freqs: FreqTable::new(),
            playing: false,
            pos: 0,
            row: 0,
            tick: 0,
            tempo: 6,
            volume: 15,
            chans: [Chan::new(); 3],
            filter_owner: None,
            filter_prog: None,
            cutoff: 0,
            filter_speed: 0,
            filter_mode: 0,
        }
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// Start a song from the beginning.
    pub fn start(&mut self, song: &Song, sid: &mut Sid) {
        self.release_all(sid, false);
        self.playing = true;
        self.pos = 0;
        self.row = 0;
        self.tick = 0;
        self.tempo = song.tempo;
        self.volume = song.volume;
        self.chans = [Chan::new(); 3];
        self.filter_owner = None;
        self.filter_prog = None;
        self.filter_mode = 0;
        sid.write(0x17, 0x00);
        sid.write(0x18, self.volume);
    }

    /// Stop playing. With `fast`, use a short release so the music fades quickly.
    pub fn stop(&mut self, sid: &mut Sid) {
        self.release_all(sid, true);
        self.playing = false;
    }

    fn release_all(&mut self, sid: &mut Sid, fast: bool) {
        for (v, c) in self.chans.iter_mut().enumerate() {
            let base = (v * 7) as u8;
            if fast {
                let sr = sid.read(base + 6);
                sid.write(base + 6, (sr & 0xf0) | 0x05);
            }
            sid.write(base + 4, c.last_ctrl & !ctrl::GATE);
            c.gate = false;
            c.active = false;
        }
    }

    /// Advance one 50 Hz frame.
    pub fn tick(&mut self, song: &Song, sid: &mut Sid) {
        if !self.playing {
            return;
        }
        if self.tick == 0 {
            for v in 0..3 {
                let (row, tr) = song.row(self.pos, self.row, v);
                self.apply_row(v, row, tr, sid);
            }
        }
        for v in 0..3 {
            self.update_chan(v, sid);
        }
        self.update_filter(sid);

        // Hard restart on the last frame of the row.
        if self.tempo >= 2 && self.tick + 1 == self.tempo
            && let Some((np, nr)) = song.next_pos(self.pos, self.row) {
                for v in 0..3 {
                    let (row, _) = song.row(np, nr, v);
                    if let NoteCmd::Note(_) = row.note {
                        if matches!(row.fx, Effect::Porta(_)) {
                            continue;
                        }
                        let inst = row.inst.map(|i| i as usize).unwrap_or(self.chans[v].inst);
                        if self.instruments.get(inst).map(|i| i.hard_restart).unwrap_or(false) {
                            let base = (v * 7) as u8;
                            let c = &mut self.chans[v];
                            sid.write(base + 5, 0x00);
                            sid.write(base + 6, 0x00);
                            c.last_ctrl &= !ctrl::GATE;
                            sid.write(base + 4, c.last_ctrl);
                            c.gate = false;
                        }
                    }
                }
            }

        self.tick += 1;
        if self.tick >= self.tempo {
            self.tick = 0;
            match song.next_pos(self.pos, self.row) {
                Some((p, r)) => {
                    self.pos = p;
                    self.row = r;
                }
                None => {
                    self.release_all(sid, false);
                    self.playing = false;
                }
            }
        }
    }

    fn apply_row(&mut self, v: usize, row: Row, tr: i8, sid: &mut Sid) {
        let base = (v * 7) as u8;
        if let Some(i) = row.inst
            && (i as usize) < self.instruments.len() {
                self.chans[v].inst = i as usize;
            }
        match row.fx {
            Effect::None => {}
            Effect::Tempo(t) => self.tempo = t.max(1),
            Effect::FilterSweep(s) => self.filter_speed = s as i32,
            Effect::FilterCut(c) => self.cutoff = (c as i32) << 3,
            Effect::PulseSweep(s) => self.chans[v].pulse_speed = s as i32,
            Effect::Clear => self.chans[v].fx = Effect::None,
            fx => self.chans[v].fx = fx,
        }
        match row.note {
            NoteCmd::None => {}
            NoteCmd::Off => {
                let c = &mut self.chans[v];
                c.gate = false;
                c.last_ctrl &= !ctrl::GATE;
                sid.write(base + 4, c.last_ctrl);
            }
            NoteCmd::Note(n) => {
                let note = n as i32 + tr as i32;
                let porta = matches!(row.fx, Effect::Porta(_)) && self.chans[v].active;
                let inst = self.instruments[self.chans[v].inst];
                if porta {
                    let c = &mut self.chans[v];
                    let old = self.freqs.get(c.note) + c.slide;
                    c.slide = old - self.freqs.get(note);
                    c.note = note;
                    return;
                }
                if !matches!(row.fx, Effect::None) {
                    // Effect given on this row: keep it.
                } else {
                    self.chans[v].fx = Effect::None;
                }
                let c = &mut self.chans[v];
                c.active = true;
                c.note = note;
                c.wave_pos = 0;
                c.frames = 0;
                c.slide = 0;
                c.arp_pos = 0;
                c.vib_phase = 0;
                c.pulse = inst.pulse.start as i32;
                c.pulse_speed = inst.pulse.speed as i32;
                if matches!(row.fx, Effect::PulseSweep(_))
                    && let Effect::PulseSweep(s) = row.fx {
                        c.pulse_speed = s as i32;
                    }
                // Retrigger: gate off (if still on), new ADSR, gate on in update.
                if c.gate {
                    c.last_ctrl &= !ctrl::GATE;
                    sid.write(base + 4, c.last_ctrl);
                }
                sid.write(base + 5, inst.ad);
                sid.write(base + 6, inst.sr);
                c.gate = true;
                if let Some(fp) = inst.filter {
                    self.filter_owner = Some(v);
                    self.filter_prog = Some(fp);
                    self.cutoff = fp.start as i32;
                    self.filter_speed = fp.speed as i32;
                    self.filter_mode = fp.mode;
                    sid.write(0x17, (fp.res << 4) | (1 << v));
                } else if self.filter_owner == Some(v) {
                    self.filter_owner = None;
                    sid.write(0x17, 0x00);
                }
            }
        }
    }

    fn update_chan(&mut self, v: usize, sid: &mut Sid) {
        let base = (v * 7) as u8;
        let c = &mut self.chans[v];
        if !c.active {
            return;
        }
        let inst = &self.instruments[c.inst];
        if inst.gate_frames > 0 && c.frames == inst.gate_frames as u32 {
            c.gate = false;
        }
        let step = inst.wave.get(c.wave_pos).copied().unwrap_or(WaveStep { ctrl: 0, pitch: Pitch::Rel(0) });
        if c.wave_pos + 1 < inst.wave.len() {
            c.wave_pos += 1;
        } else if let Some(l) = inst.wave_loop {
            c.wave_pos = (l as usize).min(inst.wave.len().saturating_sub(1));
        }

        let mut note = match step.pitch {
            Pitch::Rel(r) => c.note + r as i32,
            Pitch::Abs(a) => a as i32,
        };
        let relative = matches!(step.pitch, Pitch::Rel(_));
        if let Effect::Arp(x, y) = c.fx {
            if relative {
                note += match c.arp_pos {
                    0 => 0,
                    1 => x as i32,
                    _ => y as i32,
                };
            }
            c.arp_pos = (c.arp_pos + 1) % 3;
        }
        match c.fx {
            Effect::SlideUp(s) => c.slide += s as i32 * 4,
            Effect::SlideDown(s) => c.slide -= s as i32 * 4,
            Effect::Porta(s) => {
                let sp = s as i32 * 4;
                if c.slide > 0 {
                    c.slide = (c.slide - sp).max(0);
                } else {
                    c.slide = (c.slide + sp).min(0);
                }
            }
            _ => {}
        }
        let mut freq = self.freqs.get(note) + if relative { c.slide } else { 0 };

        let (vs, vd) = match c.fx {
            Effect::Vibrato(s, d) => (s, d),
            _ if inst.vib_depth > 0 && c.frames >= inst.vib_delay as u32 => (inst.vib_speed, inst.vib_depth),
            _ => (0, 0),
        };
        if vd > 0 && relative {
            c.vib_phase = c.vib_phase.wrapping_add(vs * 4);
            let p = c.vib_phase as i32;
            let tri = if p < 128 { p - 64 } else { 192 - p }; // -64..64
            let semi = self.freqs.get(note + 1) - self.freqs.get(note);
            freq += semi * vd as i32 * tri / (64 * 12);
        }
        let freq = freq.clamp(0, 0xffff) as u32;

        c.pulse += c.pulse_speed;
        let (lo, hi) = (inst.pulse.lo as i32, inst.pulse.hi as i32);
        if hi > lo {
            if c.pulse >= hi {
                c.pulse = hi;
                c.pulse_speed = -c.pulse_speed.abs();
            } else if c.pulse <= lo {
                c.pulse = lo;
                c.pulse_speed = c.pulse_speed.abs();
            }
        }
        let pw = c.pulse.clamp(0, 0xfff) as u32;

        sid.write(base, (freq & 0xff) as u8);
        sid.write(base + 1, (freq >> 8) as u8);
        sid.write(base + 2, (pw & 0xff) as u8);
        sid.write(base + 3, (pw >> 8) as u8);
        let ctrl_val = step.ctrl | if c.gate { ctrl::GATE } else { 0 };
        if ctrl_val != c.last_ctrl {
            sid.write(base + 4, ctrl_val);
            c.last_ctrl = ctrl_val;
        }
        c.frames += 1;
    }

    fn update_filter(&mut self, sid: &mut Sid) {
        let Some(fp) = self.filter_prog else {
            return;
        };
        self.cutoff += self.filter_speed;
        let (lo, hi) = (fp.lo as i32, fp.hi as i32);
        if hi > lo {
            if self.cutoff >= hi {
                self.cutoff = hi;
                self.filter_speed = -self.filter_speed.abs();
            } else if self.cutoff <= lo {
                self.cutoff = lo;
                self.filter_speed = self.filter_speed.abs();
            }
        }
        let c = self.cutoff.clamp(0, 0x7ff) as u32;
        sid.write(0x15, (c & 7) as u8);
        sid.write(0x16, (c >> 3) as u8);
        let mode = if self.filter_owner.is_some() { self.filter_mode } else { 0 };
        sid.write(0x18, mode | self.volume);
    }
}

/// One step of a sound effect program.
#[derive(Clone, Copy, Debug)]
pub struct SfxStep {
    /// Length in 50 Hz frames.
    pub frames: u8,
    /// Control register value, including the gate bit.
    pub ctrl: u8,
    /// Note number to start this step at. 0 keeps the current frequency
    /// (legato, no retrigger). A new note retriggers the envelope.
    pub note: u8,
    /// Raw frequency change per frame (signed).
    pub slide: i16,
    /// 12-bit pulse width, 0 keeps the current value.
    pub pw: u16,
}

/// A sound effect: ADSR plus a list of steps.
#[derive(Clone, Copy, Debug)]
pub struct SfxDef {
    pub ad: u8,
    pub sr: u8,
    pub steps: &'static [SfxStep],
}

#[derive(Clone, Copy, Debug)]
struct Slot {
    sfx: Option<usize>,
    step: usize,
    frame: u8,
    freq: i32,
    serial: u64,
    last_ctrl: u8,
    /// Started since the last tick: the next tick does not advance it.
    fresh: bool,
    /// Priority of the running program. Higher wins a voice.
    prio: u8,
}

/// Plays sound effects on the three voices of a dedicated SID.
/// A new effect takes a voice already playing the same effect, else a free
/// voice, else the lowest-priority voice (the oldest among equals), but only
/// when that voice's priority is not above the new effect's. An effect that
/// started less than its minimum gap ago is not restarted.
#[derive(Clone, Debug)]
pub struct SfxPlayer {
    defs: &'static [SfxDef],
    freqs: FreqTable,
    slots: [Slot; 3],
    serial: u64,
    /// 50 Hz frames ticked so far.
    frames: u64,
    /// Frame of the last start, per effect.
    last_start: Vec<Option<u64>>,
}

impl SfxPlayer {
    pub fn new(defs: &'static [SfxDef]) -> Self {
        let s = Slot { sfx: None, step: 0, frame: 0, freq: 0, serial: 0, last_ctrl: 0, fresh: false, prio: 0 };
        SfxPlayer { defs, freqs: FreqTable::new(), slots: [s; 3], serial: 0, frames: 0, last_start: vec![None; defs.len()] }
    }

    pub fn init(&self, sid: &mut Sid) {
        sid.write(0x17, 0x00);
        sid.write(0x18, 0x0f);
    }

    pub fn is_active(&self) -> bool {
        self.slots.iter().any(|s| s.sfx.is_some())
    }

    /// Number of voices currently running a program.
    pub fn active_voices(&self) -> usize {
        self.slots.iter().filter(|s| s.sfx.is_some()).count()
    }

    /// Effect running on each voice.
    pub fn voices(&self) -> [Option<usize>; 3] {
        [self.slots[0].sfx, self.slots[1].sfx, self.slots[2].sfx]
    }

    /// Starts effect `id` with priority `prio`. `min_gap` is the minimum number of
    /// 50 Hz frames between two starts of the same effect. Returns false when the
    /// effect was dropped: unknown, too soon, or every voice busy with a higher priority.
    pub fn play(&mut self, id: usize, prio: u8, min_gap: u8, sid: &mut Sid) -> bool {
        if id >= self.defs.len() || self.defs[id].steps.is_empty() {
            return false;
        }
        if self.last_start[id].is_some_and(|t| self.frames.saturating_sub(t) < min_gap as u64) {
            return false;
        }
        let v = self
            .slots
            .iter()
            .position(|s| s.sfx == Some(id))
            .or_else(|| self.slots.iter().position(|s| s.sfx.is_none()))
            .or_else(|| {
                (0..3)
                    .filter(|&i| self.slots[i].prio <= prio)
                    .min_by_key(|&i| (self.slots[i].prio, self.slots[i].serial))
            });
        let Some(v) = v else { return false };
        self.serial += 1;
        self.last_start[id] = Some(self.frames);
        let def = self.defs[id];
        let base = (v * 7) as u8;
        let s = &mut self.slots[v];
        s.sfx = Some(id);
        s.step = 0;
        s.frame = 0;
        s.serial = self.serial;
        s.fresh = true;
        s.prio = prio;
        sid.write(base + 5, def.ad);
        sid.write(base + 6, def.sr);
        self.frame(v, sid);
        true
    }

    /// Advance one 50 Hz frame.
    pub fn tick(&mut self, sid: &mut Sid) {
        self.frames += 1;
        for v in 0..3 {
            if self.slots[v].fresh {
                self.slots[v].fresh = false;
            } else if self.slots[v].sfx.is_some() {
                self.frame(v, sid);
            }
        }
    }

    fn frame(&mut self, v: usize, sid: &mut Sid) {
        let base = (v * 7) as u8;
        let s = &mut self.slots[v];
        let Some(id) = s.sfx else { return };
        let def = &self.defs[id];
        if s.step >= def.steps.len() {
            s.last_ctrl &= !ctrl::GATE;
            sid.write(base + 4, s.last_ctrl);
            s.sfx = None;
            return;
        }
        let st = def.steps[s.step];
        if s.frame == 0 {
            if st.note != 0 {
                s.freq = self.freqs.get(st.note as i32);
                if st.ctrl & ctrl::GATE != 0 {
                    // Retrigger the envelope.
                    sid.write(base + 4, s.last_ctrl & !ctrl::GATE);
                    s.last_ctrl &= !ctrl::GATE;
                }
            }
            if st.pw != 0 {
                sid.write(base + 2, (st.pw & 0xff) as u8);
                sid.write(base + 3, (st.pw >> 8) as u8);
            }
        } else {
            s.freq = (s.freq + st.slide as i32).clamp(0, 0xffff);
        }
        let f = s.freq as u32;
        sid.write(base, (f & 0xff) as u8);
        sid.write(base + 1, (f >> 8) as u8);
        if st.ctrl != s.last_ctrl {
            sid.write(base + 4, st.ctrl);
            s.last_ctrl = st.ctrl;
        }
        s.frame += 1;
        if s.frame >= st.frames.max(1) {
            s.frame = 0;
            s.step += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_rows() {
        let r = parse_pattern("C-401A47 ... === D#3 ...*3 | G-7V24").unwrap();
        assert_eq!(r.len(), 8);
        assert_eq!(r[0], Row { note: NoteCmd::Note(48), inst: Some(1), fx: Effect::Arp(4, 7) });
        assert_eq!(r[2].note, NoteCmd::Off);
        assert_eq!(r[3].note, NoteCmd::Note(39));
        assert_eq!(r[7].fx, Effect::Vibrato(2, 4));
    }

    fn run(pattern: &'static [&'static str], frames: usize) -> Vec<[u8; 0x19]> {
        let def = SongDef { tempo: 4, volume: 15, patterns: pattern, order: &[[(0, 0), (1, 0), (1, 0)]], loop_to: Some(0) };
        let song = Song::compile(&def).unwrap();
        let mut sid = Sid::new(44_100);
        let mut p = MusicPlayer::new(&crate::music::INSTRUMENTS);
        p.start(&song, &mut sid);
        let mut out = Vec::new();
        for _ in 0..frames {
            p.tick(&song, &mut sid);
            let mut r = [0u8; 0x19];
            for (i, v) in r.iter_mut().enumerate() {
                *v = sid.read(i as u8);
            }
            out.push(r);
        }
        out
    }

    fn freq(r: &[u8; 0x19]) -> u32 {
        r[0] as u32 | ((r[1] as u32) << 8)
    }

    #[test]
    fn effects_move_registers() {
        // Slide up then slide down.
        let f = run(&["C-401U10 ...*3 ...D10 ...*3", "...*8"], 32);
        assert!(freq(&f[12]) > freq(&f[1]));
        assert!(freq(&f[28]) < freq(&f[16]));
        // Portamento: from C-4 towards C-5, reaching it.
        let f = run(&["C-402 ...*3 C-5P40 ...*7", "...*12"], 48);
        let (c4, c5) = (note_freq(48), note_freq(60));
        assert!(freq(&f[17]) > c4 && freq(&f[17]) < c5);
        assert_eq!(freq(&f[47]), c5);
        // Vibrato effect: frequency moves both ways around the note.
        let f = run(&["C-401V48 ...*7", "...*8"], 32);
        let fs: Vec<u32> = f.iter().map(freq).collect();
        assert!(fs.iter().any(|&x| x > c4) && fs.iter().any(|&x| x < c4));
        // Pulse sweep overrides the instrument speed.
        let f = run(&["C-402W40 ...*7", "...*8"], 8);
        let pw = |r: &[u8; 0x19]| r[2] as u32 | ((r[3] as u32 & 15) << 8);
        assert!(pw(&f[3]) >= pw(&f[1]) + 0x80);
        // Filter: cutoff set and swept on a filter instrument.
        let f = run(&["C-207F40 ...S08 ...*6", "...*8"], 32);
        assert_eq!(f[0][0x17] & 1, 1, "voice 1 routed to the filter");
        assert!(f[30][0x16] > f[4][0x16]);
        // Tempo: T02 halves the row length, so the second note comes sooner.
        let f = run(&["C-401T02 ... D-4 ...*5", "...*8"], 8);
        assert_eq!(freq(&f[4]), note_freq(50));
    }

    static TEST_SFX: [SfxDef; 3] = [
        SfxDef { ad: 0, sr: 0xf0, steps: &[SfxStep { frames: 40, ctrl: 0x11, note: 60, slide: 0, pw: 0 }] },
        SfxDef { ad: 0, sr: 0xf0, steps: &[SfxStep { frames: 40, ctrl: 0x11, note: 64, slide: 0, pw: 0 }] },
        SfxDef { ad: 0, sr: 0xf0, steps: &[SfxStep { frames: 40, ctrl: 0x11, note: 67, slide: 0, pw: 0 }] },
    ];

    #[test]
    fn sfx_priority_protects_important_voices() {
        static DEFS: [SfxDef; 4] = [TEST_SFX[0], TEST_SFX[1], TEST_SFX[2], TEST_SFX[0]];
        let mut sid = Sid::new(22_050);
        let mut p = SfxPlayer::new(&DEFS);
        // one low effect (oldest) and two important ones fill the voices
        assert!(p.play(0, 1, 0, &mut sid));
        p.tick(&mut sid);
        assert!(p.play(1, 3, 0, &mut sid));
        assert!(p.play(2, 3, 0, &mut sid));
        // a new important effect steals the low voice, not the older important one
        assert!(p.play(3, 3, 0, &mut sid));
        assert_eq!(p.voices(), [Some(3), Some(1), Some(2)]);
        // the same effect restarts on its own voice whatever its priority
        assert!(p.play(1, 0, 0, &mut sid));
        assert_eq!(p.voices(), [Some(3), Some(1), Some(2)]);
    }

    #[test]
    fn sfx_low_priority_is_dropped_when_all_voices_are_more_important() {
        static DEFS: [SfxDef; 4] = [TEST_SFX[0], TEST_SFX[1], TEST_SFX[2], TEST_SFX[0]];
        let mut sid = Sid::new(22_050);
        let mut p = SfxPlayer::new(&DEFS);
        assert!(p.play(0, 3, 0, &mut sid));
        assert!(p.play(1, 3, 0, &mut sid));
        assert!(p.play(2, 2, 0, &mut sid));
        // priority 1 loses against 3, 3, 2
        assert!(!p.play(3, 1, 0, &mut sid));
        assert_eq!(p.voices(), [Some(0), Some(1), Some(2)]);
        // priority 2 takes the priority-2 voice, the important ones stay
        assert!(p.play(3, 2, 0, &mut sid));
        assert_eq!(p.voices(), [Some(0), Some(1), Some(3)]);
        // equal priorities: the oldest voice goes
        let mut q = SfxPlayer::new(&DEFS);
        assert!(q.play(0, 1, 0, &mut sid));
        assert!(q.play(1, 1, 0, &mut sid));
        assert!(q.play(2, 1, 0, &mut sid));
        assert!(q.play(3, 1, 0, &mut sid));
        assert_eq!(q.voices(), [Some(3), Some(1), Some(2)]);
    }

    #[test]
    fn sfx_rate_limit() {
        let mut sid = Sid::new(22_050);
        let mut p = SfxPlayer::new(&TEST_SFX);
        assert!(p.play(0, 1, 5, &mut sid));
        // too soon: dropped
        assert!(!p.play(0, 1, 5, &mut sid));
        for _ in 0..4 {
            p.tick(&mut sid);
            assert!(!p.play(0, 1, 5, &mut sid));
        }
        p.tick(&mut sid);
        assert!(p.play(0, 1, 5, &mut sid), "allowed again after the gap");
        // other effects are not limited by it
        assert!(p.play(1, 1, 5, &mut sid));
        // a gap of 0 never limits
        assert!(p.play(2, 1, 0, &mut sid));
        assert!(p.play(2, 1, 0, &mut sid));
    }

    #[test]
    fn a4_is_440() {
        let f = note_freq(57) as f64 * PAL_CLOCK as f64 / 16_777_216.0;
        assert!((f - 440.0).abs() < 0.1);
    }
}
