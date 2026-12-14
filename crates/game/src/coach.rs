//! Coach marks on tutorial levels. The first job step of the level's stored solution is taught in
//! three steps: press the job card, tap a Stellar at the marked spot, then a short "Nice!".
//! Any successful use of the taught job ends the coaching, so a player who finds another way is never blocked.

use render::{Camera, Quad, Space};
use sim::{Job, State, walker};

use crate::Game;
use crate::draw::arrow_down;
use crate::hud::Hud;
use crate::ui::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CoachStep {
    /// The play area dims and the job card pulses.
    Card,
    /// The target spot is marked and the world slows near it.
    Spot,
    /// "Nice!" after the job was given.
    Nice,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Coach {
    pub step: CoachStep,
    pub since: f64,
    /// Walkers that walked past the spot without the job in this step.
    pub misses: u32,
    /// Enough misses: the game pauses when the next Stellar reaches the spot.
    pub armed: bool,
    pub job: Job,
    pub x: i32,
    pub y: i32,
    pub dir: Option<i32>,
    /// Half width of the zone around the spot, in world pixels.
    pub zone: i32,
    /// World point where "Nice!" shows.
    pub at: (f32, f32),
}

/// How long "Nice!" shows.
pub(crate) const NICE_SECS: f64 = 0.8;
/// Walkers that pass the spot before the game pauses and shows the step again.
const MISSES: u32 = 2;
/// World speed while a walker is near the spot.
const SLOW: f64 = 0.5;

fn tip_key(level: &str) -> String {
    format!("coach:{level}")
}

impl Game {
    /// Prepares coaching for the current level: tutorial levels the player has not been coached on.
    pub(crate) fn setup_coach(&mut self) {
        self.coach = None;
        // a level already cleared counts as coached, also for saves from before coach marks
        if !self.level.tutorial || self.cleared(self.level_index) || self.progress.tips.iter().any(|t| *t == tip_key(&self.level.name)) {
            return;
        }
        let Some(st) = self.level.solution.iter().find(|s| s.job.is_some()) else { return };
        self.coach = Some(Coach {
            step: CoachStep::Card,
            since: self.time,
            misses: 0,
            armed: false,
            job: st.job.unwrap_or(Job::Dig),
            x: st.x,
            y: st.y,
            dir: st.dir,
            zone: (st.tol * 4).max(14),
            at: (st.x as f32, st.y as f32),
        });
    }

    /// Stores that the current level's coaching ran, so it shows once.
    fn coach_done(&mut self) {
        let key = tip_key(&self.level.name);
        if !self.progress.tips.contains(&key) {
            self.progress.tips.push(key);
            self.save_progress();
        }
    }

    /// The coach step that shows now, if any. Card and Spot wait for the start, the camera ease
    /// and the first Stellar on the ground.
    pub(crate) fn coach_step(&self) -> Option<CoachStep> {
        let c = self.coach.as_ref()?;
        if self.ready || self.overlay.is_some() || self.screen != Screen::Playing {
            return None;
        }
        if c.step == CoachStep::Nice {
            return Some(c.step);
        }
        if self.shown_outcome() != sim::Outcome::Running || self.time - self.intro_at < crate::camera::INTRO_SECS {
            return None;
        }
        self.world.walkers.iter().any(|w| w.state == State::Walking).then_some(c.step)
    }

    /// A press on job card `job`: the Card step moves on to the Spot step.
    pub(crate) fn coach_card(&mut self, job: Job) {
        let shown = self.coach_step() == Some(CoachStep::Card);
        if let Some(c) = self.coach.as_mut().filter(|c| shown && c.job == job) {
            c.step = CoachStep::Spot;
            c.since = self.time;
            c.misses = 0;
        }
    }

    /// Walker `i` took `job`: the taught job ends the coaching with "Nice!".
    pub(crate) fn coach_assigned(&mut self, i: usize, job: Job) {
        let Some(c) = self.coach.as_mut() else { return };
        if c.job != job || c.step == CoachStep::Nice {
            return;
        }
        let w = &self.world.walkers[i];
        c.step = CoachStep::Nice;
        c.since = self.time;
        c.at = (w.x as f32, w.y as f32 - walker::HEIGHT as f32);
        self.coach_done();
    }

    /// Ends "Nice!" after its time, and the coaching when the level ends.
    pub(crate) fn update_coach(&mut self) {
        let Some(c) = self.coach else { return };
        if c.step == CoachStep::Nice && self.time - c.since >= NICE_SECS {
            self.coach = None;
        } else if c.step != CoachStep::Nice
            && (self.shown_outcome() == sim::Outcome::Won || self.world.job_stock[c.job as usize] < self.level.job_stock[c.job as usize])
        {
            // the level was won, or the job was given some other way
            self.coach = None;
            self.coach_done();
        }
    }

    /// World speed factor: slow while a Stellar walks near the marked spot.
    pub(crate) fn coach_speed(&self) -> f64 {
        let Some(c) = self.coach.as_ref().filter(|c| c.step == CoachStep::Spot) else { return 1.0 };
        if self.coach_step() != Some(CoachStep::Spot) {
            return 1.0;
        }
        let near = self.world.walkers.iter().any(|w| {
            w.is_active() && (w.x - c.x).abs() <= c.zone * 2 && (w.y - c.y).abs() <= 8 && c.dir.is_none_or(|d| d == w.dir)
        });
        if near { SLOW } else { 1.0 }
    }

    /// Counts walkers that walk past the spot while a step shows. After `MISSES`, the game
    /// pauses and the step shows again from its start.
    pub(crate) fn coach_watch(&mut self, old_x: i32, x: i32, y: i32, dir: i32, state: State) {
        let shown = matches!(self.coach_step(), Some(CoachStep::Card | CoachStep::Spot));
        let Some(c) = self.coach.as_mut().filter(|_| shown) else { return };
        if state != State::Walking || (y - c.y).abs() > 8 || c.dir.is_some_and(|d| d != dir) {
            return;
        }
        // after the misses, pause as the next Stellar steps onto the spot, so there is one to tap
        let at = c.x - dir * 2;
        if c.armed && (old_x - at) * dir < 0 && (x - at) * dir >= 0 {
            c.armed = false;
            c.misses = 0;
            c.since = self.time;
            self.paused = true;
            return;
        }
        let line = c.x + dir * c.zone;
        let crossed = (old_x - line) * dir < 0 && (x - line) * dir >= 0;
        if crossed {
            c.misses += 1;
            c.armed |= c.misses >= MISSES;
        }
    }

    /// Dim and the pulse behind the job card. Drawn after the bar panel, before the cards.
    pub(crate) fn draw_coach_under(&self, q: &mut Vec<Quad>, hud: &Hud) {
        let Some(step) = self.coach_step() else { return };
        let Some(c) = self.coach.as_ref() else { return };
        let s = hud.s;
        if step == CoachStep::Card
            && let Some((_, r)) = hud.cards.iter().find(|(i, _)| *i == c.job as usize)
        {
            // a ring that grows from the card to 130 percent and fades, 1.2 times a second
            let p = ((self.time - c.since) as f32 * 1.2).fract();
            let g = r.grow(r.w * 0.15 * p + 3.0 * s);
            q.push(Quad::rounded(Space::Screen, g.x, g.y, g.w, g.h, 12.0 * s + r.w * 0.15 * p, [ACCENT[0], ACCENT[1], ACCENT[2], 0.75 * (1.0 - p)]));
            let g = r.grow(4.0 * s);
            q.push(Quad::rounded(Space::Screen, g.x, g.y, g.w, g.h, 14.0 * s, ACCENT));
        }
    }

    /// Dim over the playfield in the Card step, the spot marker and the labels.
    pub(crate) fn draw_coach(&self, q: &mut Vec<Quad>, cam: &Camera, hud: &Hud) {
        let Some(step) = self.coach_step() else { return };
        let Some(c) = self.coach.as_ref() else { return };
        let s = hud.s;
        let t = (self.time - c.since) as f32;
        let bold = self.bold_font();
        let label = |q: &mut Vec<Quad>, text: &str, cx: f32, bottom: f32, size: f32| {
            let Some(f) = bold else { return };
            let tw = f.measure(text, size);
            let (bw, bh) = (tw + 28.0 * s, size * 1.25 + 14.0 * s);
            let v = hud.view;
            let x = (cx - bw * 0.5).clamp(v.x + 8.0 * s, (v.x + v.w - bw - 8.0 * s).max(v.x));
            let y = (bottom - bh).max(v.y + 4.0 * s);
            q.push(Quad::rounded(Space::Screen, x - 2.0 * s, y - 2.0 * s, bw + 4.0 * s, bh + 4.0 * s, bh * 0.5 + 2.0 * s, ACCENT));
            q.push(Quad::rounded(Space::Screen, x, y, bw, bh, bh * 0.5, PANEL));
            f.draw(q, text, x + 14.0 * s, y + 7.0 * s, size, ACCENT);
        };
        match step {
            CoachStep::Card => {
                let v = hud.view;
                q.push(Quad::new(Space::Screen, 0.0, v.y, self.renderer.size().0 as f32, hud.band_top - v.y, [0.0, 0.0, 0.0, 0.35]));
                if let Some((_, r)) = hud.cards.iter().find(|(i, _)| *i == c.job as usize) {
                    let bob = (t * 2.0 * std::f32::consts::TAU).sin().abs() * 5.0 * s;
                    let tip = r.y - 10.0 * s - bob;
                    arrow_down(q, r.x + r.w * 0.5, tip, 20.0 * s, ACCENT);
                    label(q, &format!("Tap {}", crate::draw::job_short(c.job)), r.x + r.w * 0.5, tip - 26.0 * s, 20.0 * s);
                }
            }
            CoachStep::Spot => {
                // a dashed outline the size of a Stellar on the spot, with a bouncing arrow over it
                let h = walker::HEIGHT as f32;
                let (l, top) = Self::to_screen(cam, c.x as f32 - h * 0.3, c.y as f32 - h);
                let (rr, b) = Self::to_screen(cam, c.x as f32 + h * 0.3, c.y as f32 + 1.0);
                dashed(q, Rect::new(l, top, rr - l, b - top), 2.5 * s, 7.0 * s, 5.0 * s, t, ACCENT);
                let bob = (t * 2.0 * std::f32::consts::TAU).sin().abs() * 6.0 * s;
                let tip = top - 6.0 * s - bob;
                arrow_down(q, (l + rr) * 0.5, tip, 20.0 * s, ACCENT);
                label(q, "Now tap a Stellar here", (l + rr) * 0.5, tip - 26.0 * s, 18.0 * s);
            }
            CoachStep::Nice => {
                let Some(f) = bold else { return };
                let p = (t / NICE_SECS as f32).clamp(0.0, 1.0);
                let (x, y) = Self::to_screen(cam, c.at.0, c.at.1);
                let size = 30.0 * s * (1.0 + 0.25 * (1.0 - crate::anim::ease_out_back((p * 4.0).min(1.0))));
                let a = if p > 0.7 { (1.0 - p) / 0.3 } else { 1.0 };
                let text = "Nice!";
                let k = q.len();
                f.draw_shadowed(q, text, x - f.measure(text, size) * 0.5, y - size * 1.4 - 20.0 * s * p, size, GOOD);
                crate::anim::fade(&mut q[k..], a);
            }
        }
    }
}

/// Dashed rectangle outline; the dashes crawl along the edges over time `t`.
fn dashed(q: &mut Vec<Quad>, r: Rect, th: f32, dash: f32, gap: f32, t: f32, color: [f32; 4]) {
    let period = dash + gap;
    let shift = (t * 20.0) % period;
    let mut edge = |x0: f32, y0: f32, len: f32, horizontal: bool| {
        let mut p = -shift;
        while p < len {
            let a = p.max(0.0);
            let b = (p + dash).min(len);
            if b > a {
                if horizontal {
                    q.push(Quad::new(Space::Screen, x0 + a, y0, b - a, th, color));
                } else {
                    q.push(Quad::new(Space::Screen, x0, y0 + a, th, b - a, color));
                }
            }
            p += period;
        }
    };
    edge(r.x, r.y, r.w, true);
    edge(r.x, r.y + r.h - th, r.w, true);
    edge(r.x, r.y, r.h, false);
    edge(r.x + r.w - th, r.y, r.h, false);
}
