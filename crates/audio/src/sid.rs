//! MOS 6581/8580 SID emulation.
//!
//! Written from the documented behaviour of the chip. The model is clocked
//! in small batches of `STEP` PAL cycles (4 cycles, so the internal rate is
//! about 246 kHz) instead of single cycles. Oscillators, sync, noise clocking
//! and the envelope rate counters are all exact at this granularity because
//! no oscillator bit 19 / bit 23 edge or envelope tick can happen twice in one
//! batch (the shortest envelope period is 9 cycles and the largest phase
//! increment per batch is below 2^19).
//!
//! Filter: an 8580-style filter. The cutoff curve is close to linear,
//! about 30 Hz at register value 0 up to about 12 kHz at 2047, and the
//! filter is a clean (non-distorting) two-pole state-variable filter. This
//! sounds like the later 8580 chip rather than the darker, distorting 6581.
//!
//! Output: `sample()` produces one f32 sample at the output rate given to
//! `Sid::new`. The internal 246 kHz signal passes through a 4th-order
//! Butterworth low-pass (two biquads) and is then box-averaged over each
//! output sample period before decimation.

/// PAL C64 system clock in Hz.
pub const PAL_CLOCK: u32 = 985_248;

/// PAL cycles per emulation batch.
const STEP: u32 = 4;

/// Envelope rate counter periods in cycles, indexed by the 4-bit rate value.
pub const RATE_PERIODS: [u32; 16] = [
    9, 32, 63, 95, 149, 220, 267, 313, 392, 977, 1954, 3126, 3907, 11720, 19532, 31251,
];

/// Control register bits.
pub mod ctrl {
    pub const GATE: u8 = 0x01;
    pub const SYNC: u8 = 0x02;
    pub const RING: u8 = 0x04;
    pub const TEST: u8 = 0x08;
    pub const TRI: u8 = 0x10;
    pub const SAW: u8 = 0x20;
    pub const PULSE: u8 = 0x40;
    pub const NOISE: u8 = 0x80;
}

/// Filter mode bits in register 0x18.
pub mod fmode {
    pub const LP: u8 = 0x10;
    pub const BP: u8 = 0x20;
    pub const HP: u8 = 0x40;
    pub const OFF3: u8 = 0x80;
}

const LFSR_INIT: u32 = 0x7f_fff8;
const LFSR_MASK: u32 = 0x7f_ffff;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EnvState {
    Attack,
    DecaySustain,
    Release,
}

#[derive(Clone, Debug)]
struct Voice {
    freq: u32,
    pw: u32,
    ctrl: u8,
    ad: u8,
    sr: u8,
    acc: u32,
    msb_rising: bool,
    lfsr: u32,
    env_level: u32,
    env_state: EnvState,
    rate_counter: u32,
    exp_counter: u32,
}

impl Voice {
    fn new() -> Self {
        Voice {
            freq: 0,
            pw: 0,
            ctrl: 0,
            ad: 0,
            sr: 0,
            acc: 0,
            msb_rising: false,
            lfsr: LFSR_INIT,
            env_level: 0,
            env_state: EnvState::Release,
            rate_counter: 0,
            exp_counter: 0,
        }
    }

    fn write_ctrl(&mut self, value: u8) {
        let old_gate = self.ctrl & ctrl::GATE;
        let new_gate = value & ctrl::GATE;
        if old_gate == 0 && new_gate != 0 {
            self.env_state = EnvState::Attack;
        } else if old_gate != 0 && new_gate == 0 {
            self.env_state = EnvState::Release;
        }
        if value & ctrl::TEST != 0 {
            self.acc = 0;
            // The real shift register refills with ones while TEST is held.
            self.lfsr = LFSR_MASK;
        }
        self.ctrl = value;
    }

    /// Advance the phase accumulator and the noise register by `n` cycles.
    #[inline]
    fn clock_osc(&mut self, n: u32) {
        if self.ctrl & ctrl::TEST != 0 {
            self.msb_rising = false;
            return;
        }
        let prev = self.acc;
        self.acc = (prev + self.freq * n) & 0xff_ffff;
        self.msb_rising = (prev & 0x80_0000) == 0 && (self.acc & 0x80_0000) != 0;
        // Noise LFSR is clocked on a rising edge of accumulator bit 19.
        if (prev & 0x08_0000) == 0 && (self.acc & 0x08_0000) != 0 {
            let fb = ((self.lfsr >> 22) ^ (self.lfsr >> 17)) & 1;
            self.lfsr = ((self.lfsr << 1) | fb) & LFSR_MASK;
        }
    }

    /// Noise output: LFSR bits 20,18,14,11,9,5,2,0 become output bits 11..4.
    #[inline]
    fn noise_out(&self) -> u32 {
        let r = self.lfsr;
        (((r >> 20) & 1) << 11)
            | (((r >> 18) & 1) << 10)
            | (((r >> 14) & 1) << 9)
            | (((r >> 11) & 1) << 8)
            | (((r >> 9) & 1) << 7)
            | (((r >> 5) & 1) << 6)
            | (((r >> 2) & 1) << 5)
            | ((r & 1) << 4)
    }

    /// 12-bit waveform output. `ring_acc` is the accumulator of the
    /// ring-modulation source voice.
    #[inline]
    fn wave_out(&self, ring_acc: u32) -> u32 {
        let sel = self.ctrl & 0xf0;
        if sel == 0 {
            return 0x800;
        }
        let mut out = 0xfff;
        if sel & ctrl::TRI != 0 {
            let msb = if self.ctrl & ctrl::RING != 0 {
                (self.acc ^ ring_acc) & 0x80_0000
            } else {
                self.acc & 0x80_0000
            };
            let t = if msb != 0 { !self.acc } else { self.acc };
            out &= (t >> 11) & 0xfff;
        }
        if sel & ctrl::SAW != 0 {
            out &= self.acc >> 12;
        }
        if sel & ctrl::PULSE != 0 {
            let p = if self.ctrl & ctrl::TEST != 0 || (self.acc >> 12) >= self.pw {
                0xfff
            } else {
                0
            };
            out &= p;
        }
        if sel & ctrl::NOISE != 0 {
            out &= self.noise_out();
        }
        out
    }

    #[inline]
    fn exp_period(level: u32) -> u32 {
        if level > 0x5d {
            1
        } else if level > 0x36 {
            2
        } else if level > 0x1a {
            4
        } else if level > 0x0e {
            8
        } else if level > 0x06 {
            16
        } else if level > 0 {
            30
        } else {
            1
        }
    }

    /// Advance the envelope generator by `n` cycles (n <= 9).
    #[inline]
    fn clock_env(&mut self, n: u32) {
        let period = match self.env_state {
            EnvState::Attack => RATE_PERIODS[(self.ad >> 4) as usize],
            EnvState::DecaySustain => RATE_PERIODS[(self.ad & 0x0f) as usize],
            EnvState::Release => RATE_PERIODS[(self.sr & 0x0f) as usize],
        };
        self.rate_counter += n;
        if self.rate_counter < period {
            return;
        }
        self.rate_counter -= period;
        if self.rate_counter >= period {
            // Period was lowered below the counter. The real chip would wrap
            // through 0x7fff here (the "ADSR delay bug"); not modelled.
            self.rate_counter = 0;
        }
        match self.env_state {
            EnvState::Attack => {
                self.exp_counter = 0;
                self.env_level += 1;
                if self.env_level >= 0xff {
                    self.env_level = 0xff;
                    self.env_state = EnvState::DecaySustain;
                }
            }
            EnvState::DecaySustain | EnvState::Release => {
                self.exp_counter += 1;
                if self.exp_counter < Self::exp_period(self.env_level) {
                    return;
                }
                self.exp_counter = 0;
                if self.env_state == EnvState::DecaySustain {
                    let sustain = ((self.sr >> 4) as u32) * 0x11;
                    if self.env_level > sustain {
                        self.env_level -= 1;
                    }
                } else if self.env_level > 0 {
                    self.env_level -= 1;
                }
            }
        }
    }
}

/// One biquad section in transposed direct form II.
#[derive(Clone, Copy, Debug, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    fn lowpass(fs: f32, fc: f32, q: f32) -> Self {
        let w0 = 2.0 * std::f32::consts::PI * fc / fs;
        let (s, c) = w0.sin_cos();
        let alpha = s / (2.0 * q);
        let a0 = 1.0 + alpha;
        Biquad {
            b0: (1.0 - c) / 2.0 / a0,
            b1: (1.0 - c) / a0,
            b2: (1.0 - c) / 2.0 / a0,
            a1: -2.0 * c / a0,
            a2: (1.0 - alpha) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

/// Zero-delay-feedback state-variable filter (unconditionally stable).
#[derive(Clone, Debug)]
struct Filter {
    fc: u32,
    res: u32,
    routing: u8,
    mode: u8,
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
    ic1: f32,
    ic2: f32,
}

impl Filter {
    fn new() -> Self {
        let mut f = Filter {
            fc: 0,
            res: 0,
            routing: 0,
            mode: 0,
            a1: 0.0,
            a2: 0.0,
            a3: 0.0,
            k: 1.0,
            ic1: 0.0,
            ic2: 0.0,
        };
        f.update();
        f
    }

    /// 8580-style curve: roughly linear from 30 Hz to 12 kHz.
    fn cutoff_hz(fc: u32) -> f32 {
        30.0 + fc as f32 * (11_970.0 / 2047.0)
    }

    fn update(&mut self) {
        let fs = (PAL_CLOCK / STEP) as f32;
        let fc = Self::cutoff_hz(self.fc);
        let g = (std::f32::consts::PI * fc / fs).tan();
        // Resonance 0..15 maps to Q 0.707..2.9.
        let q = 0.707 + self.res as f32 * (2.2 / 15.0);
        self.k = 1.0 / q;
        self.a1 = 1.0 / (1.0 + g * (g + self.k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
    }

    #[inline]
    fn process(&mut self, v0: f32) -> f32 {
        let v3 = v0 - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        let mut out = 0.0;
        if self.mode & fmode::LP != 0 {
            out += v2;
        }
        if self.mode & fmode::BP != 0 {
            out += v1;
        }
        if self.mode & fmode::HP != 0 {
            out += v0 - self.k * v1 - v2;
        }
        out
    }
}

/// A complete SID chip with a resampling output stage.
#[derive(Clone, Debug)]
pub struct Sid {
    voices: [Voice; 3],
    filter: Filter,
    volume: u32,
    regs: [u8; 0x19],
    sample_rate: u32,
    cycles_per_sample: f64,
    pending: f64,
    aa: [Biquad; 2],
    last_out: f32,
}

impl Sid {
    /// Create a SID producing samples at `sample_rate` Hz.
    pub fn new(sample_rate: u32) -> Self {
        let mut s = Sid {
            voices: [Voice::new(), Voice::new(), Voice::new()],
            filter: Filter::new(),
            volume: 0,
            regs: [0; 0x19],
            sample_rate,
            cycles_per_sample: 0.0,
            pending: 0.0,
            aa: [Biquad::default(); 2],
            last_out: 0.0,
        };
        s.set_sample_rate(sample_rate);
        s
    }

    /// Change the output sample rate. Chip state is kept.
    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        let sr = sample_rate.max(8000);
        self.sample_rate = sr;
        self.cycles_per_sample = PAL_CLOCK as f64 / sr as f64;
        let fs = (PAL_CLOCK / STEP) as f32;
        let fc = (sr as f32 * 0.45).min(20_000.0);
        // 4th-order Butterworth: Q values 0.5412 and 1.3066.
        self.aa = [Biquad::lowpass(fs, fc, 0.5412), Biquad::lowpass(fs, fc, 1.3066)];
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Reset all registers and internal state (keeps the sample rate).
    pub fn reset(&mut self) {
        *self = Sid::new(self.sample_rate);
    }

    /// Write a register in the standard 0x00-0x18 map. Other addresses are ignored.
    pub fn write(&mut self, reg: u8, value: u8) {
        let r = reg as usize;
        if r > 0x18 {
            return;
        }
        self.regs[r] = value;
        if r < 0x15 {
            let v = &mut self.voices[r / 7];
            match r % 7 {
                0 => v.freq = (v.freq & 0xff00) | value as u32,
                1 => v.freq = (v.freq & 0x00ff) | ((value as u32) << 8),
                2 => v.pw = (v.pw & 0xf00) | value as u32,
                3 => v.pw = (v.pw & 0x0ff) | (((value & 0x0f) as u32) << 8),
                4 => v.write_ctrl(value),
                5 => v.ad = value,
                _ => v.sr = value,
            }
            return;
        }
        match r {
            0x15 => {
                self.filter.fc = (self.filter.fc & 0x7f8) | (value & 7) as u32;
                self.filter.update();
            }
            0x16 => {
                self.filter.fc = (self.filter.fc & 7) | ((value as u32) << 3);
                self.filter.update();
            }
            0x17 => {
                self.filter.res = (value >> 4) as u32;
                self.filter.routing = value & 0x0f;
                self.filter.update();
            }
            _ => {
                self.filter.mode = value & 0xf0;
                self.volume = (value & 0x0f) as u32;
            }
        }
    }

    /// Read a register. 0x1b returns the voice 3 oscillator (upper 8 bits),
    /// 0x1c the voice 3 envelope. Write-only registers return the last value written.
    pub fn read(&self, reg: u8) -> u8 {
        match reg {
            0x1b => {
                let v3 = &self.voices[2];
                (v3.wave_out(self.voices[1].acc) >> 4) as u8
            }
            0x1c => self.voices[2].env_level as u8,
            r if (r as usize) < self.regs.len() => self.regs[r as usize],
            _ => 0,
        }
    }

    /// Current envelope level (0-255) of a voice.
    pub fn env_level(&self, voice: usize) -> u8 {
        self.voices[voice].env_level as u8
    }

    pub fn env_state(&self, voice: usize) -> EnvState {
        self.voices[voice].env_state
    }

    /// Current 24-bit phase accumulator of a voice.
    pub fn accumulator(&self, voice: usize) -> u32 {
        self.voices[voice].acc
    }

    /// True when all envelopes are at zero and the filter has settled.
    pub fn is_silent(&self) -> bool {
        self.voices.iter().all(|v| v.env_level == 0 && v.env_state == EnvState::Release)
            && self.filter.ic1.abs() < 1e-4
            && self.filter.ic2.abs() < 1e-4
            && self.last_out.abs() < 1e-4
    }

    /// One emulation batch of `n` cycles. Returns the analogue output.
    #[inline]
    fn step(&mut self, n: u32) -> f32 {
        for v in self.voices.iter_mut() {
            v.clock_osc(n);
            v.clock_env(n);
        }
        // Hard sync: voice 1 by voice 3, voice 2 by voice 1, voice 3 by voice 2.
        // The synced oscillator is reset at the exact cycle of the source edge.
        for i in 0..3 {
            let src = (i + 2) % 3;
            if self.voices[i].ctrl & ctrl::SYNC != 0 && self.voices[src].msb_rising {
                let s = &self.voices[src];
                let since = if s.freq > 0 {
                    ((s.acc & 0x7f_ffff) / s.freq).min(n)
                } else {
                    0
                };
                let v = &mut self.voices[i];
                if v.ctrl & ctrl::TEST == 0 {
                    v.acc = (v.freq * since) & 0xff_ffff;
                }
            }
        }

        let mut direct = 0.0f32;
        let mut filt_in = 0.0f32;
        for i in 0..3 {
            let src = (i + 2) % 3;
            let v = &self.voices[i];
            if v.env_level == 0 {
                continue;
            }
            let w = v.wave_out(self.voices[src].acc) as i32 - 0x800;
            let out = w as f32 * v.env_level as f32 * (1.0 / (2048.0 * 255.0));
            if self.filter.routing & (1 << i) != 0 {
                filt_in += out;
            } else if !(i == 2 && self.filter.mode & fmode::OFF3 != 0) {
                direct += out;
            }
        }
        let f = self.filter.process(filt_in);
        (direct + f) * self.volume as f32 * (1.0 / (15.0 * 3.0))
    }

    /// Advance the chip by `cycles` PAL cycles without producing output.
    pub fn clock(&mut self, cycles: u32) {
        self.pending += cycles as f64;
        while self.pending >= STEP as f64 {
            let x = self.step(STEP);
            let y = self.aa[0].process(x);
            self.last_out = self.aa[1].process(y);
            self.pending -= STEP as f64;
        }
    }

    /// Produce one output sample at the configured sample rate.
    #[inline]
    pub fn sample(&mut self) -> f32 {
        self.pending += self.cycles_per_sample;
        let mut sum = 0.0f32;
        let mut count = 0u32;
        while self.pending >= STEP as f64 {
            let x = self.step(STEP);
            let y = self.aa[0].process(x);
            sum += self.aa[1].process(y);
            count += 1;
            self.pending -= STEP as f64;
        }
        if count > 0 {
            self.last_out = sum / count as f32;
        }
        self.last_out
    }

    /// Fill `out` with mono samples.
    pub fn render(&mut self, out: &mut [f32]) {
        for s in out.iter_mut() {
            *s = self.sample();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lfsr_full_period() {
        let mut v = Voice::new();
        let start = v.lfsr;
        let mut n: u32 = 0;
        loop {
            let fb = ((v.lfsr >> 22) ^ (v.lfsr >> 17)) & 1;
            v.lfsr = ((v.lfsr << 1) | fb) & LFSR_MASK;
            n += 1;
            if v.lfsr == start || n > (1 << 23) {
                break;
            }
        }
        assert_eq!(n, (1 << 23) - 1, "23-bit LFSR must have maximal period");
    }

    #[test]
    fn noise_output_varies() {
        let mut s = Sid::new(44_100);
        s.write(0x00, 0x00);
        s.write(0x01, 0x40);
        s.write(0x05, 0x00);
        s.write(0x06, 0xf0);
        s.write(0x04, 0x81);
        s.write(0x18, 0x0f);
        let mut vals = std::collections::HashSet::new();
        for _ in 0..2000 {
            s.clock(50);
            vals.insert(s.voices[0].noise_out());
        }
        assert!(vals.len() > 100, "noise produced only {} values", vals.len());
    }

    fn attack_cycles(rate: u8) -> u32 {
        let mut s = Sid::new(44_100);
        s.write(0x05, rate << 4);
        s.write(0x06, 0xf0);
        s.write(0x04, 0x11);
        let mut c = 0;
        while s.env_level(0) < 0xff {
            s.clock(4);
            c += 4;
        }
        c
    }

    #[test]
    fn attack_times_match_datasheet() {
        let ms = |c: u32| c as f64 * 1000.0 / PAL_CLOCK as f64;
        let t0 = ms(attack_cycles(0));
        let t8 = ms(attack_cycles(8));
        let t15 = ms(attack_cycles(15));
        assert!((1.8..3.0).contains(&t0), "rate 0 attack {t0} ms, expected about 2 ms");
        assert!((90.0..115.0).contains(&t8), "rate 8 attack {t8} ms, expected about 100 ms");
        assert!((7500.0..8500.0).contains(&t15), "rate 15 attack {t15} ms, expected about 8 s");
    }

    #[test]
    fn envelope_reaches_sustain() {
        let mut s = Sid::new(44_100);
        s.write(0x05, 0x22); // attack 2, decay 2
        s.write(0x06, 0x80); // sustain 8
        s.write(0x04, 0x21);
        s.clock(PAL_CLOCK / 2);
        assert_eq!(s.env_state(0), EnvState::DecaySustain);
        assert_eq!(s.env_level(0), 0x88);
        s.write(0x04, 0x20);
        s.clock(PAL_CLOCK / 2);
        assert_eq!(s.env_level(0), 0);
    }

    #[test]
    fn decay_slows_at_low_levels() {
        let mut s = Sid::new(44_100);
        s.write(0x05, 0x04);
        s.write(0x06, 0x00);
        s.write(0x04, 0x21);
        while s.env_state(0) != EnvState::DecaySustain {
            s.clock(4);
        }
        let count_steps = |s: &mut Sid, from: u8, to: u8| {
            while s.env_level(0) > from {
                s.clock(4);
            }
            let mut c = 0;
            while s.env_level(0) > to {
                s.clock(4);
                c += 4;
            }
            c
        };
        let high = count_steps(&mut s, 0xf0, 0xe0); // 16 steps at period 1
        let low = count_steps(&mut s, 0x14, 0x10); // 4 steps at period 8
        let per_high = high as f64 / 16.0;
        let per_low = low as f64 / 4.0;
        assert!(per_low > per_high * 6.0, "high {per_high} low {per_low}");
    }

    #[test]
    fn oscillator_frequency_accuracy() {
        // Saw at 440 Hz: freq register = 440 * 2^24 / clock.
        let sr = 48_000;
        let mut s = Sid::new(sr);
        let reg = (440.0 * 16_777_216.0 / PAL_CLOCK as f64).round() as u32;
        s.write(0x00, (reg & 0xff) as u8);
        s.write(0x01, (reg >> 8) as u8);
        s.write(0x05, 0x00);
        s.write(0x06, 0xf0);
        s.write(0x04, 0x21);
        s.write(0x18, 0x0f);
        // Let the attack finish.
        for _ in 0..sr / 10 {
            s.sample();
        }
        let n = sr as usize; // one second
        let mut prev = s.sample();
        let mut crossings = 0;
        for _ in 0..n {
            let x = s.sample();
            // Saw falls sharply once per period; count downward crossings.
            if prev > 0.0 && x <= 0.0 {
                crossings += 1;
            }
            prev = x;
        }
        let err = (crossings as f64 - 440.0).abs() / 440.0;
        assert!(err < 0.01, "measured {crossings} Hz");
    }

    fn rms_filtered(freq_hz: f64) -> f64 {
        let sr = 48_000;
        let mut s = Sid::new(sr);
        let reg = (freq_hz * 16_777_216.0 / PAL_CLOCK as f64).round() as u32;
        s.write(0x00, (reg & 0xff) as u8);
        s.write(0x01, (reg >> 8) as u8);
        s.write(0x05, 0x00);
        s.write(0x06, 0xf0);
        s.write(0x04, 0x11); // triangle
        // Cutoff register for about 500 Hz, low-pass, voice 1 routed.
        s.write(0x15, 0x00);
        s.write(0x16, 10);
        s.write(0x17, 0x01);
        s.write(0x18, fmode::LP | 0x0f);
        for _ in 0..sr / 10 {
            s.sample();
        }
        let mut acc = 0.0;
        for _ in 0..sr / 2 {
            let x = s.sample() as f64;
            acc += x * x;
        }
        (acc / (sr / 2) as f64).sqrt()
    }

    #[test]
    fn lowpass_attenuates_high_frequencies() {
        let low = rms_filtered(100.0);
        let high = rms_filtered(3000.0);
        assert!(high < low * 0.1, "low {low} high {high}");
    }

    #[test]
    fn filter_stable_at_max_settings() {
        let mut s = Sid::new(44_100);
        s.write(0x01, 0xff);
        s.write(0x05, 0x00);
        s.write(0x06, 0xf0);
        s.write(0x04, 0x81);
        s.write(0x08, 0x20);
        s.write(0x0c, 0x00);
        s.write(0x0d, 0xf0);
        s.write(0x0b, 0x41);
        s.write(0x0a, 0x08);
        s.write(0x15, 0x07);
        s.write(0x16, 0xff);
        s.write(0x17, 0xf3);
        s.write(0x18, 0x7f);
        let mut peak = 0.0f32;
        for i in 0..44_100 {
            if i == 22_050 {
                s.write(0x16, 0x00);
            }
            let x = s.sample();
            assert!(x.is_finite());
            peak = peak.max(x.abs());
        }
        assert!(peak < 2.0, "peak {peak}");
    }

    #[test]
    fn ring_and_sync_change_output() {
        let run = |c1: u8| {
            let mut s = Sid::new(44_100);
            s.write(0x01, 0x10);
            s.write(0x05, 0x00);
            s.write(0x06, 0xf0);
            s.write(0x0f, 0x07);
            s.write(0x13, 0x00);
            s.write(0x14, 0xf0);
            s.write(0x12, 0x10); // voice 3 tri, no gate needed as a modulator
            s.write(0x04, c1);
            s.write(0x18, 0x0f);
            let mut v = Vec::new();
            for _ in 0..2000 {
                v.push(s.sample());
            }
            v
        };
        let plain = run(0x11);
        let ring = run(0x15);
        let sync = run(0x13);
        let diff = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>();
        assert!(diff(&plain, &ring) > 1.0);
        assert!(diff(&plain, &sync) > 1.0);
    }
}
