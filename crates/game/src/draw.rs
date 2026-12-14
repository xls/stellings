//! Drawing of the world and the in-game interface.

use render::{Camera, Quad, Space};
use sim::{Job, Outcome, State, Walker, walker};

use crate::Game;
use crate::juice;
use crate::screens::wrap;
use crate::ui::*;

impl Game {
    // ---- drawing ----

    pub(crate) fn draw_world(&self, q: &mut Vec<Quad>, cam: &Camera) {
        let lv = &self.world.level;
        let tick = self.world.tick as u32;
        let (sx, sy) = (lv.spawn.0 as f32, lv.spawn.1 as f32);
        let e = lv.exit;
        let (ex, ey) = (e.x as f32 + e.w as f32 * 0.5, (e.y + e.h) as f32);

        self.draw_pits(q);
        if let Some(sp) = self.ambient_sprites.as_ref() {
            self.ambient.draw(q, sp);
        }
        // a glow ring under each spring pad, so it reads against busy terrain
        let pulse = (self.time as f32 * 3.0).sin() * 0.5 + 0.5;
        for s in &self.world.springs {
            let (x, y) = (s.x as f32 + 0.5, s.y as f32 + 1.0);
            let (w, h) = (17.0 + 2.0 * pulse, 7.0 + pulse);
            q.push(Quad::rounded(Space::World, x - w * 0.5, y - h * 0.6, w, h, h * 0.5, [1.0, 0.80, 0.30, 0.30 + 0.25 * pulse]));
            q.push(Quad::rounded(Space::World, x - 6.5, y - 2.2, 13.0, 3.6, 1.8, [1.0, 0.95, 0.70, 0.55]));
        }

        match self.sprites.as_ref() {
            None => self.draw_placeholders(q),
            Some(sp) => {
                // before the start the closed portal glows softly in place of its first frame, a dot
                let k = q.len();
                let portal_tick = if self.ready { 12 } else { tick };
                sp.draw(q, "entry_portal", portal_tick, sx, sy - walker::HEIGHT as f32 * 0.5, false);
                if self.ready {
                    let a = 0.55 + 0.15 * (self.time as f32 * std::f32::consts::PI).sin();
                    crate::anim::transform(&mut q[k..], sx, sy, 1.0, 1.0, 0.0, 0.0, a);
                }
                // the gate pulses while the player studies the level and just after the start
                let k = q.len();
                sp.draw(q, "exit_gate", tick, ex, ey, false);
                let g = self.goal_pulse();
                if g > 0.0 {
                    crate::anim::transform(&mut q[k..], ex, ey, 1.0 + 0.15 * g, 1.0 + 0.15 * g, 0.0, 0.0, 1.0);
                }
                // the gate flashes white when the quota is met: 150 ms full, then fading
                let ft = (self.time - self.quota_at) as f32;
                if (0.0..0.5).contains(&ft) {
                    let a = if ft < 0.15 { 0.75 } else { 0.75 * (1.0 - (ft - 0.15) / 0.35) };
                    let (gx, gy, gw, gh) = (e.x as f32 - 4.0, e.y as f32 - 4.0, e.w as f32 + 8.0, e.h as f32 + 8.0);
                    let grow = 10.0 * ft;
                    q.push(Quad::rounded(Space::World, gx - grow, gy - grow, gw + 2.0 * grow, gh + 2.0 * grow, 6.0 + grow, [GOOD[0], GOOD[1], GOOD[2], a * 0.5]));
                    q.push(Quad::rounded(Space::World, gx, gy, gw, gh, 6.0, [1.0, 1.0, 1.0, a]));
                }
                for s in &self.world.springs {
                    let since = s.last_launch.map(|t| (self.world.tick - t) as u32).unwrap_or(u32::MAX);
                    let done = sp.anim("spring_pad").is_none_or(|a| a.finished_at(since, sp.tick_rate));
                    sp.draw(q, "spring_pad", if done { 0 } else { since }, s.x as f32 + 0.5, s.y as f32 + 1.0, false);
                }
                // Stellars at work draw last, on top of the crowd: a Digger stays visible when
                // others drop into its hole, a Stopper in front of the ones it holds back
                let busy = |st: State| {
                    matches!(
                        st,
                        State::Digging { .. }
                            | State::Tunneling { .. }
                            | State::Building { .. }
                            | State::OutOfPlanks { .. }
                            | State::PlacingSpring { .. }
                            | State::Stopping
                            | State::Freezing { .. }
                            | State::Climbing { .. }
                            | State::ClimbOver { .. }
                    )
                };
                let mut order: Vec<usize> = (0..self.world.walkers.len()).collect();
                order.sort_by_key(|&i| busy(self.world.walkers[i].state));
                for i in order {
                    let w = &self.world.walkers[i];
                    let (x, y) = self.draw_pos(i);
                    if w.state == State::Frozen {
                        let (x, y) = (w.x as f32 + 0.5, w.y as f32 + 1.0);
                        if self.world.terrain.get(w.x, w.y - walker::CRYSTAL_H / 2) == sim::Material::Crystal {
                            sp.draw(q, "crystal_block", tick, x, y, false);
                        }
                        continue;
                    }
                    if let Some(id) = self.anim_id(w) {
                        let k = q.len();
                        sp.draw(q, id, w.age, x, y, w.dir < 0);
                        // a walker that just took a job squashes for a moment
                        if let Some((sx, sy)) = self.squash(i) {
                            crate::anim::transform(&mut q[k..], x, y, sx, sy, 0.0, 0.0, 1.0);
                        }
                    }
                }
            }
        }

        // water over the walkers, so drowning reads as sinking
        for r in &lv.water {
            q.push(Quad::water(r.x as f32, r.y as f32, r.w as f32, r.h as f32));
        }

        self.draw_particles(q);
        self.draw_plank_warnings(q, cam);

        // nuke countdown numbers
        if let Some(f) = self.bold_font() {
            let s = self.play_scale();
            for (i, w) in self.world.walkers.iter().enumerate() {
                let Some(fuse) = w.fuse else { continue };
                let n = fuse.div_ceil(30).to_string();
                let [l, t, r, _] = self.draw_bounds(i);
                let (cx, top) = Self::to_screen(cam, (l + r) * 0.5, t);
                let size = 18.0 * s;
                f.draw_shadowed(q, &n, cx - f.measure(&n, size) * 0.5, top - size - 2.0 * s, size, ACCENT);
            }
        }
    }

    pub(crate) fn draw_placeholders(&self, q: &mut Vec<Quad>) {
        let lv = &self.world.level;
        let (sx, sy) = lv.spawn;
        let e = lv.exit;
        q.push(Quad::new(Space::World, sx as f32 - 8.0, sy as f32 - 14.0, 16.0, 4.0, [0.5, 0.5, 0.9, 1.0]));
        q.push(Quad::new(Space::World, e.x as f32, e.y as f32, e.w as f32, e.h as f32, [0.95, 0.85, 0.3, 0.6]));
        for (i, _) in self.world.walkers.iter().enumerate().filter(|(_, w)| w.is_active() || matches!(w.state, State::Exiting { .. })) {
            let h = walker::HEIGHT as f32;
            let (x, y) = self.draw_pos(i);
            q.push(Quad::rounded(Space::World, x - 2.5, y - h, 4.0, h, 1.5, [0.35, 0.85, 0.95, 1.0]));
        }
        for s in &self.world.springs {
            q.push(Quad::new(Space::World, s.x as f32 - 3.0, s.y as f32 - 2.0, 6.0, 3.0, [0.9, 0.4, 0.5, 1.0]));
        }
    }

    /// Dark fill and light rims on narrow pits, which are hairline notches at a wide zoom.
    fn draw_pits(&self, q: &mut Vec<Quad>) {
        for &[x, y, w, d] in &self.pits {
            let (x, y, w, d) = (x as f32, y as f32, w as f32, d as f32);
            q.push(Quad::new(Space::World, x, y, w, d, [0.01, 0.01, 0.04, 0.55]));
            let rim = [1.0, 0.92, 0.70, 0.55];
            q.push(Quad::new(Space::World, x - 1.0, y - 0.5, 1.0, d.min(4.0) + 0.5, rim));
            q.push(Quad::new(Space::World, x + w, y - 0.5, 1.0, d.min(4.0) + 0.5, rim));
        }
    }

    pub(crate) fn draw_ui(&self, q: &mut Vec<Quad>, cam: &Camera) {
        let hud = self.hud();
        let s = hud.s;
        let (px, py) = self.pointer;
        let font = self.font.as_ref();
        let bold = self.bold_font();
        let running = self.shown_outcome() == Outcome::Running;
        let verb = if self.touch_ui { "tap" } else { "click" };

        // highlighted walker: under the mouse, or briefly at the last tap
        let show_highlight = !self.pointer_is_touch || self.time < self.tap_highlight_until;
        // right after a job is given, the highlight stays on that walker and stays good
        let fresh = |e: Option<(usize, f64)>| e.filter(|(_, t0)| self.time - t0 < 0.5).map(|(i, _)| i);
        let just_assigned = fresh(self.last_assign).filter(|_| self.pointer_is_touch);
        let hover = if !show_highlight || py >= hud.band_top || !running {
            None
        } else if just_assigned.is_some() {
            just_assigned
        } else {
            self.walker_at(px, py, self.pointer_is_touch)
        };
        if let Some(i) = hover.filter(|&i| i < self.world.walkers.len()) {
            let w = &self.world.walkers[i];
            let [l, t, r, b] = self.draw_bounds(i);
            let stopper = w.state == State::Stopping;
            let ok = just_assigned == Some(i) || stopper || self.world.can_assign(i, self.selected);
            let shaking = fresh(self.denied).filter(|&d| d == i).map(|_| (self.time - self.denied.map_or(0.0, |d| d.1)) as f32);
            let ok = ok && shaking.is_none();
            // a refused tap shakes the box sideways: 4 px, 3 cycles in 0.18 s
            let shake = shaking.filter(|t| *t < 0.18).map_or(0.0, |t| (t / 0.18 * 3.0 * std::f32::consts::TAU).sin() * 4.0 * s * (1.0 - t / 0.18)) / cam.zoom;
            let (l, r) = (l + shake, r + shake);
            let c = if ok { GOOD } else { BAD };
            let pad = 1.5;
            let (wl, wt, ww, wh) = (l - pad, t - pad, r - l + 2.0 * pad, b - t + 2.0 * pad);
            let edge = (2.0 / cam.zoom).max(0.2);
            q.push(Quad::rounded(Space::World, wl - edge, wt - edge, ww + 2.0 * edge, wh + 2.0 * edge, 3.0, [c[0], c[1], c[2], 0.9]));
            q.push(Quad::rounded(Space::World, wl, wt, ww, wh, 3.0 - edge, [0.05, 0.06, 0.11, 0.55]));
            if let (Some(sp), Some(id)) = (self.sprites.as_ref(), self.anim_id(w)) {
                let (x, y) = self.draw_pos(i);
                sp.draw(q, id, w.age, x, y, w.dir < 0);
            }
            // facing arrow beside the box, so the player sees which way the picked walker goes
            if !stopper {
                let (ax, ay) = Self::to_screen(cam, if w.dir > 0 { r + pad + edge } else { l - pad - edge }, (t + b) * 0.5);
                arrow(q, ax + w.dir as f32 * 15.0 * s, ay, w.dir, 11.0 * s, c);
            }
            if let Some(f) = font {
                let asked = self.release_ask.is_some_and(|(j, t0)| j == i && self.time - t0 < RELEASE_ASK_SECS);
                let label = if just_assigned == Some(i) {
                    // the job icon pops over the head now
                    String::new()
                } else if stopper && self.selected == Job::Stop {
                    format!("Stopper - {verb} to release")
                } else if stopper && !asked {
                    format!("Stopper - {verb} twice to release")
                } else if stopper {
                    String::new()
                } else {
                    walker_label(w)
                };
                if !label.is_empty() {
                    let size = 15.0 * s;
                    let tw = f.measure(&label, size);
                    let (cx, top) = Self::to_screen(cam, (l + r) * 0.5, t);
                    let (bx, by) = (cx - tw * 0.5 - 8.0 * s, top - size - 18.0 * s);
                    q.push(Quad::rounded(Space::Screen, bx, by, tw + 16.0 * s, size + 10.0 * s, 8.0 * s, PANEL));
                    f.draw(q, &label, bx + 8.0 * s, by + 4.0 * s, size, if ok { TEXT } else { MUTED });
                }
            }
        }

        self.draw_marks(q, cam);

        // top stats; `saved_at` is where flying stars land
        let mut saved_at = None;
        if let (Some(f), true) = (font, hud.touch) {
            self.draw_touch_stats(q, &hud, f);
        }
        if let Some(f) = font {
            let size = hud.chip_font();
            let out = juice::out_count(&self.world);
            let to_come = if self.world.nuked { 0 } else { self.level.walker_count - self.world.spawned };
            let tint = juice::saved_tint(self.world.saved, self.level.quota, juice::still_possible(&self.world), self.level.walker_count, running);
            let saved_col = match tint {
                juice::Tint::Good => GOOD,
                juice::Tint::Warn => ACCENT,
                juice::Tint::Normal => TEXT,
            };
            let lost = juice::lost_count(&self.world);
            let lost_col = if lost > 0 { BAD } else { TEXT };
            let level = ("Level", format!("{} / {}", self.level_index + 1, self.levels.len()), TEXT);
            let rest = [
                ("Saved", format!("{} / {}", self.world.saved, self.level.quota), saved_col),
                ("Out", out.to_string(), TEXT),
                ("Lost", lost.to_string(), lost_col),
                ("To come", to_come.to_string(), TEXT),
            ];
            // touch screens show the most important chips first, the level number last
            let chips: Vec<(&str, String, [f32; 4])> =
                if hud.touch { rest.into_iter().chain([level]).collect() } else { [level].into_iter().chain(rest).collect() };
            let widths: Vec<f32> = chips.iter().map(|(n, v, _)| f.measure(n, size * 0.8) + f.measure(v, size) + 30.0 * s).collect();
            let rects = if hud.touch { Vec::new() } else { hud.place_chips(&widths) };
            // Saved chip pop: 1 at the moment the count goes up, easing to 0
            let pop = (1.0 - (self.time - self.saved_pop_at) / juice::POP_SECS).clamp(0.0, 1.0) as f32;
            let pop = pop * pop;
            let mut chips_right = hud.chip_row.x;
            for ((name, value, col), r) in chips.iter().zip(&rects) {
                if *name == "Saved" {
                    saved_at = Some((r.x + r.w * 0.6, r.y + r.h * 0.5));
                }
                let nw = f.measure(name, size * 0.8);
                let vw = f.measure(value, size);
                let p = if *name == "Saved" { pop } else { 0.0 };
                if p > 0.0 {
                    let g = r.grow(5.0 * s * p);
                    q.push(Quad::rounded(Space::Screen, g.x, g.y, g.w, g.h, 10.0 * s + 5.0 * s * p, [GOOD[0], GOOD[1], GOOD[2], 0.55 * p]));
                }
                q.push(Quad::rounded(Space::Screen, r.x, r.y, r.w, r.h, 10.0 * s, PANEL));
                let ty = r.y + (r.h - size * 1.2) * 0.5;
                f.draw(q, name, r.x + 10.0 * s, ty + size * 0.12, size * 0.8, MUTED);
                // the value grows from its own center, so the chip layout does not move
                let vs = size * (1.0 + 0.3 * p);
                let vx = r.x + 20.0 * s + nw - (vs - size) * vw / size * 0.5;
                let vy = ty - (vs - size) * 0.5;
                bold.unwrap_or(f).draw(q, value, vx, vy, vs, *col);
                chips_right = r.x + r.w;
            }
            // level name left of the round buttons
            let name = &self.level.name;
            let nw = f.measure(name, size);
            let right = hud.chip_row.x + hud.chip_row.w;
            if !hud.touch && chips_right + nw + 2.0 * MARGIN * s < right {
                let y = hud.chip_row.y + (hud.chip_row.h - size * 1.2) * 0.5;
                bold.unwrap_or(f).draw_shadowed(q, name, right - nw - MARGIN * s, y, size, MUTED);
            }
            // the hint until the first job is given, translucent at the top of the playfield
            if self.hint_open && !self.level.hint.is_empty() && !(hud.touch && self.ready) && !matches!(self.coach_step(), Some(crate::coach::CoachStep::Card | crate::coach::CoachStep::Spot)) {
                let hs = (if hud.touch { 14.0 } else { 17.0 }) * s;
                let lines = wrap(f, &self.level.hint, hs, hud.hint_max_w());
                let lh = hs * 1.3;
                let hw = lines.iter().map(|l| f.measure(l, hs)).fold(0.0, f32::max);
                let r = hud.hint_rect(hw, lh * lines.len() as f32);
                q.push(Quad::rounded(Space::Screen, r.x, r.y, r.w, r.h, 10.0 * s, [PANEL[0], PANEL[1], PANEL[2], 0.78]));
                let hx = r.x + (r.w - hw) * 0.5;
                for (k, l) in lines.iter().enumerate() {
                    f.draw(q, l, hx, r.y + 5.0 * s + k as f32 * lh, hs, ACCENT);
                }
            }
            // the coach label over the job card sits where the Paused text would
            if self.paused && !self.ready && self.coach_step() != Some(crate::coach::CoachStep::Card) {
                let t = "Paused";
                let ps = (if hud.touch { 26.0 } else { 34.0 }) * s;
                let b = bold.unwrap_or(f);
                // bottom left of the playfield, clear of the hint, the finish button and walker labels above
                b.draw_shadowed(q, t, hud.view.x + 2.0 * MARGIN * s, hud.band_top - ps * 1.25 - 10.0 * s, ps, ACCENT);
            }
        }

        if hud.touch {
            saved_at = self.touch_stat_rects(&hud).first().map(|r| (r.x + 24.0 * s, r.y + r.h * 0.5));
        }
        // stars fly from the gate to the Saved count on an arc, shrinking as they land
        if let Some((tx, ty)) = saved_at {
            for &(t0, wx, wy) in &self.save_stars {
                let p = crate::anim::ease_in_out_cubic(((self.time - t0) / juice::STAR_FLY_SECS).clamp(0.0, 1.0) as f32);
                let (sx, sy) = Self::to_screen(cam, wx, wy);
                let arc = (p * std::f32::consts::PI).sin() * 50.0 * s;
                let (x, y) = (crate::anim::lerp(sx, tx, p), crate::anim::lerp(sy, ty, p) - arc);
                crate::screens::star(q, x, y, crate::anim::lerp(18.0, 11.0, p) * s, ACCENT);
            }
        }

        // release bubble over a stopper that waits for its second tap
        if let (Some((i, t0)), Some(f)) = (self.release_ask, bold)
            && self.time - t0 < RELEASE_ASK_SECS
            && self.world.walkers.get(i).is_some_and(|w| w.state == State::Stopping)
        {
            let [l, t, r, _] = self.draw_bounds(i);
            let (cx, top) = Self::to_screen(cam, (l + r) * 0.5, t);
            let label = "Release?";
            let size = 16.0 * s;
            let tw = f.measure(label, size);
            let (bw, bh) = (tw + 20.0 * s, size + 12.0 * s);
            let (bx, by) = (cx - bw * 0.5, top - bh - 12.0 * s);
            q.push(Quad::rounded(Space::Screen, bx - 2.0 * s, by - 2.0 * s, bw + 4.0 * s, bh + 4.0 * s, bh * 0.5 + 2.0 * s, ACCENT));
            q.push(Quad::rounded(Space::Screen, bx, by, bw, bh, bh * 0.5, PANEL));
            q.push(Quad::rounded(Space::Screen, cx - 4.0 * s, by + bh, 8.0 * s, 6.0 * s, 2.0 * s, ACCENT));
            f.draw(q, label, bx + 10.0 * s, by + 5.0 * s, size, ACCENT);
        }

        // bottom bar
        let bar = hud.bar;
        if hud.touch {
            // a rounded tray that hugs its cards, with a thin rim
            let g = bar.grow(1.0 * s);
            q.push(Quad::rounded(Space::Screen, g.x, g.y, g.w, g.h, 17.0 * s, [0.30, 0.33, 0.50, 0.9]));
            q.push(Quad::rounded(Space::Screen, bar.x, bar.y, bar.w, bar.h, 16.0 * s, PANEL));
        } else {
            q.push(Quad::rounded(Space::Screen, bar.x, bar.y, bar.w, bar.h, RADIUS * 1.4 * s, PANEL));
        }
        self.draw_coach_under(q, &hud);
        let mut tooltip = None;
        for (c, r) in self.controls() {
            let hover = !self.pointer_is_touch && r.contains(px, py);
            match c {
                Ctrl::Job(i) => {
                    self.draw_card(q, i, r, s, hud.touch, hover);
                    let held = self.long_press.is_some_and(|(_, j, t0)| j == i && self.time - t0 >= LONG_PRESS_SECS);
                    if hover || held {
                        tooltip = Some((r, Job::ALL[i]));
                    }
                }
                _ => self.draw_ctrl(q, c, r, s, hud.touch, hover),
            }
        }

        // job tooltip
        if let (Some((r, job)), Some(f)) = (tooltip, font) {
            let (ts, ds) = (17.0 * s, 14.0 * s);
            let title = if self.touch_ui { job.name().to_string() } else { format!("{}  [{}]", job.name(), job as usize + 1) };
            let desc = job_description(job);
            let w = bold.unwrap_or(f).measure(&title, ts).max(f.measure(desc, ds)) + 24.0 * s;
            let h = ts + ds + 26.0 * s;
            let (l, rr) = (hud.view.x + MARGIN * s, hud.view.x + hud.view.w - MARGIN * s);
            let x = (r.x + r.w * 0.5 - w * 0.5).clamp(l, (rr - w).max(l));
            let y = bar.y - h - 14.0 * s;
            q.push(Quad::rounded(Space::Screen, x, y, w, h, 10.0 * s, PANEL));
            bold.unwrap_or(f).draw(q, &title, x + 12.0 * s, y + 8.0 * s, ts, ACCENT);
            f.draw(q, desc, x + 12.0 * s, y + 14.0 * s + ts, ds, TEXT);
        }

        // finish button
        if let (Some(r), Some(f)) = (self.finish_rect(), bold) {
            let pulse = (self.time as f32 * 3.0).sin() * 0.5 + 0.5;
            let g = r.grow(3.0 * s * pulse);
            q.push(Quad::rounded(Space::Screen, g.x, g.y, g.w, g.h, g.h * 0.5, [GOOD[0], GOOD[1], GOOD[2], 0.35]));
            let hover = !self.pointer_is_touch && r.contains(px, py);
            let col = if hover { [0.48, 0.95, 0.62, 1.0] } else { GOOD };
            q.push(Quad::rounded(Space::Screen, r.x, r.y, r.w, r.h, r.h * 0.5, col));
            let t = "Finish level";
            let ts = r.h * 0.43;
            f.draw(q, t, r.x + (r.w - f.measure(t, ts)) * 0.5, r.y + (r.h - ts * 1.2) * 0.5, ts, DARK);
        }

        // a bouncing arrow over the gate shows the goal
        if self.goal_shown() && running {
            let e = self.world.level.exit;
            let (gx, gy) = Self::to_screen(cam, e.x as f32 + e.w as f32 * 0.5, e.y as f32 - 8.0);
            let bob = (self.time as f32 * 2.0 * std::f32::consts::TAU).sin().abs() * 6.0 * s;
            arrow_down(q, gx, gy - 8.0 * s - bob, 22.0 * s, ACCENT);
        }

        self.draw_coach(q, cam, &hud);
        self.draw_hud_buttons(q);
        self.draw_result(q);
        self.draw_ready(q);
    }

    /// Goal pill, Out and Lost counters on touch. Lost shows once a Stellar is lost.
    pub(crate) fn touch_stat_rects(&self, hud: &crate::hud::Hud) -> Vec<Rect> {
        let Some(f) = self.font.as_ref() else { return Vec::new() };
        let b = self.bold_font().unwrap_or(f);
        let s = hud.s;
        let value = format!("{} / {}", self.world.saved, self.level.quota);
        let goal = 12.0 * s + 24.0 * s + 8.0 * s + b.measure(&value, 20.0 * s) + 10.0 * s + crate::hud::GOAL_BAR_W * s + 14.0 * s;
        let small = |n: u32| 10.0 * s + 18.0 * s + 6.0 * s + b.measure(&n.to_string(), 16.0 * s) + 12.0 * s;
        let mut widths = vec![goal, small(self.walkers_left())];
        let lost = juice::lost_count(&self.world);
        if lost > 0 {
            widths.push(small(lost));
        }
        hud.place_chips(&widths)
    }

    /// Stellars out on the field plus those still to come.
    fn walkers_left(&self) -> u32 {
        let to_come = if self.world.nuked { 0 } else { self.level.walker_count - self.world.spawned };
        juice::out_count(&self.world) + to_come
    }

    /// Draws sprite animation `id`, first frame, fitted into a square of `size` centered at (cx, cy).
    pub(crate) fn draw_icon_frame(&self, q: &mut Vec<Quad>, id: &str, cx: f32, cy: f32, size: f32, tint: [f32; 4]) {
        let Some(fr) = self.sprites.as_ref().and_then(|sp| sp.anims.get(id)).and_then(|a| a.frames.first()) else {
            q.push(Quad::rounded(Space::Screen, cx - size * 0.25, cy - size * 0.5, size * 0.5, size, size * 0.25, [0.35, 0.85, 0.95, tint[3]]));
            return;
        };
        let k = size / fr.w.max(fr.h);
        let (w, h) = (fr.w * k, fr.h * k);
        q.push(Quad::sprite(Space::Screen, cx - w * 0.5, cy - h * 0.5, w, h, fr.page, fr.uv, tint));
    }

    /// Touch top stats: one goal pill (head, saved of quota, a bar that turns green at the quota),
    /// then small counters for the Stellars still in play and the lost ones.
    fn draw_touch_stats(&self, q: &mut Vec<Quad>, hud: &crate::hud::Hud, f: &crate::text::Font) {
        let s = hud.s;
        let b = self.bold_font().unwrap_or(f);
        let rects = self.touch_stat_rects(hud);
        let running = self.shown_outcome() == Outcome::Running;
        let (saved, quota) = (self.world.saved, self.level.quota);
        let met = saved >= quota;
        let tint = juice::saved_tint(saved, quota, juice::still_possible(&self.world), self.level.walker_count, running);
        let col = match tint {
            juice::Tint::Good => GOOD,
            juice::Tint::Warn => ACCENT,
            juice::Tint::Normal => TEXT,
        };
        let pop = self.saved_pop();
        for (k, r) in rects.iter().enumerate() {
            let k0 = q.len();
            let cy = r.y + r.h * 0.5;
            if k == 0 && pop > 0.0 {
                let g = r.grow(5.0 * s * pop);
                q.push(Quad::rounded(Space::Screen, g.x, g.y, g.w, g.h, g.h * 0.5, [GOOD[0], GOOD[1], GOOD[2], 0.55 * pop]));
            }
            q.push(Quad::rounded(Space::Screen, r.x, r.y, r.w, r.h, r.h * 0.5, PANEL));
            if k == 0 && met {
                // a green rim once the quota is met
                let g = r.grow(1.5 * s);
                q.insert(q.len() - 1, Quad::rounded(Space::Screen, g.x, g.y, g.w, g.h, g.h * 0.5, GOOD));
            }
            match k {
                0 => {
                    self.draw_icon_frame(q, "walk", r.x + 12.0 * s + 12.0 * s, cy + 2.0 * s, 44.0 * s, [1.0; 4]);
                    let value = format!("{saved} / {quota}");
                    let vs = 20.0 * s;
                    let x = r.x + 12.0 * s + 24.0 * s + 8.0 * s;
                    b.draw(q, &value, x, cy - b.line_height(vs) * 0.5, vs, col);
                    let bx = x + b.measure(&value, vs) + 10.0 * s;
                    let (bw, bh) = (crate::hud::GOAL_BAR_W * s, 8.0 * s);
                    q.push(Quad::rounded(Space::Screen, bx, cy - bh * 0.5, bw, bh, bh * 0.5, [0.25, 0.27, 0.38, 1.0]));
                    let p = (saved as f32 / quota.max(1) as f32).min(1.0);
                    if p > 0.0 {
                        let fill = if met { GOOD } else { ACCENT };
                        q.push(Quad::rounded(Space::Screen, bx, cy - bh * 0.5, (bw * p).max(bh), bh, bh * 0.5, fill));
                    }
                }
                _ => {
                    let lost = k == 2;
                    let n = if lost { juice::lost_count(&self.world) } else { self.walkers_left() };
                    let tint = if lost { [0.55, 0.55, 0.65, 0.6] } else { [1.0; 4] };
                    self.draw_icon_frame(q, if lost { "fall_panic" } else { "walk" }, r.x + 10.0 * s + 9.0 * s, cy + 2.0 * s, 34.0 * s, tint);
                    let vs = 16.0 * s;
                    let t = n.to_string();
                    b.draw(q, &t, r.x + 10.0 * s + 18.0 * s + 6.0 * s, cy - b.line_height(vs) * 0.5, vs, if lost { BAD } else { TEXT });
                }
            }
            if k == 0 && pop > 0.0 {
                let sc = 1.0 + 0.12 * pop;
                crate::anim::transform(&mut q[k0..], r.x + r.w * 0.5, cy, sc, sc, 0.0, 0.0, 1.0);
            }
        }
    }

    /// Saved pill pop: 1 when a saved Stellar arrives, easing to 0.
    pub(crate) fn saved_pop(&self) -> f32 {
        let p = (1.0 - (self.time - self.saved_pop_at) / juice::POP_SECS).clamp(0.0, 1.0) as f32;
        p * p
    }

    /// True while the goal arrow shows: before the start and for a moment after it.
    fn goal_shown(&self) -> bool {
        self.ready || self.time - self.intro_at < 1.2
    }

    /// Gate pulse 0..1: a beat every 1.2 s while the goal shows.
    pub(crate) fn goal_pulse(&self) -> f32 {
        if !self.goal_shown() {
            return 0.0;
        }
        let ph = (self.time as f32 / 0.6) % 2.0;
        if ph < 1.0 { (ph * std::f32::consts::PI).sin() } else { 0.0 }
    }

    /// Job card: icon, stock badge, short name, and the key number with a mouse.
    fn draw_card(&self, q: &mut Vec<Quad>, i: usize, r: Rect, s: f32, touch: bool, hover: bool) {
        let font = self.font.as_ref();
        let bold = self.bold_font();
        let job = Job::ALL[i];
        let stock = self.world.job_stock[i];
        let card = if hover { CARD_HOVER } else { CARD };
        let radius = if touch { 10.0 * s } else { RADIUS * s };
        if job == self.selected {
            let g = r.grow(3.0 * s);
            q.push(Quad::rounded(Space::Screen, g.x, g.y, g.w, g.h, radius + 3.0 * s, ACCENT));
        }
        q.push(Quad::rounded(Space::Screen, r.x, r.y, r.w, r.h, radius, card));
        let alpha = if stock > 0 { 1.0 } else { 0.3 };
        let icon = self.sprites.as_ref().and_then(|sp| sp.icons.get(job_icon(job)));
        let box_s = if touch { r.h.min(r.w) - 12.0 * s } else { 54.0 * s };
        let (ix, iy) = (r.x + (r.w - box_s) * 0.5, r.y + if touch { (r.h - box_s) * 0.5 } else { 6.0 * s });
        match icon {
            Some(f) => {
                let k = box_s / f.w.max(f.h);
                let (w, h) = (f.w * k, f.h * k);
                q.push(Quad::sprite(Space::Screen, ix + (box_s - w) * 0.5, iy + (box_s - h) * 0.5, w, h, f.page, f.uv, [1.0, 1.0, 1.0, alpha]));
            }
            None => {
                let d = box_s * 0.52;
                q.push(Quad::rounded(Space::Screen, ix + (box_s - d) * 0.5, iy + (box_s - d) * 0.5, d, d, d * 0.28, [0.95, 0.6, 0.25, alpha]));
            }
        }
        let Some(f) = font else { return };
        let n = stock.to_string();
        let (bs, bh) = if touch { (15.0 * s, 22.0 * s) } else { (17.0 * s, 26.0 * s) };
        let bw = (f.measure(&n, bs) + 12.0 * s).max(bh);
        // the badge stays inside the bar on touch, where the bar is slim
        let (bx, by) = if touch { (r.x + r.w - bw + 4.0 * s, r.y - 4.0 * s) } else { (r.x + r.w - bw + 6.0 * s, r.y - 8.0 * s) };
        // the badge bumps when its count changes, and flashes red when it runs out
        let bp = crate::anim::progress(self.time, self.stock_bump[i], 0.2);
        let flash = if stock == 0 { 1.0 - crate::anim::progress(self.time, self.stock_bump[i], 0.3) } else { 0.0 };
        let grey = [0.35, 0.37, 0.45, 1.0];
        let bcol = if stock > 0 { ACCENT } else { std::array::from_fn(|k| grey[k] + (BAD[k] - grey[k]) * flash) };
        let kb = q.len();
        q.push(Quad::rounded(Space::Screen, bx, by, bw, bh, bh * 0.5, bcol));
        let b = bold.unwrap_or(f);
        b.draw(q, &n, bx + (bw - b.measure(&n, bs)) * 0.5, by + (bh - bs * 1.2) * 0.5, bs, DARK);
        if bp < 1.0 {
            let sc = 1.0 + 0.3 * (1.0 - crate::anim::ease_out_cubic(bp));
            crate::anim::transform(&mut q[kb..], bx + bw * 0.5, by + bh * 0.5, sc, sc, 0.0, 0.0, 1.0);
        }
        if !self.touch_ui {
            let slot = crate::hud::stocked_jobs(&self.level.job_stock).iter().position(|&j| j == i).unwrap_or(0);
            f.draw(q, &(slot + 1).to_string(), r.x + 7.0 * s, r.y + 4.0 * s, 13.0 * s, MUTED);
        }
        // touch cards show only the icon; a long press shows the name
        if touch {
            return;
        }
        let label = job_short(job);
        let ls = if touch { 11.5 * s } else { 14.0 * s };
        let col = if stock > 0 { TEXT } else { MUTED };
        let ly = if touch { r.y + r.h - 14.0 * s } else { r.y + r.h - 23.0 * s };
        f.draw(q, label, r.x + (r.w - f.measure(label, ls)) * 0.5, ly, ls, col);
    }

    /// Pause, speed, nuke or restart: a card in the bar with a mouse, a round button on touch.
    #[allow(clippy::too_many_arguments)]
    fn draw_ctrl(&self, q: &mut Vec<Quad>, c: Ctrl, r: Rect, s: f32, touch: bool, hover: bool) {
        let armed = self.time < self.nuke_armed_until;
        let card = if hover { CARD_HOVER } else if touch { PANEL } else { CARD };
        let active = match c {
            Ctrl::Pause => self.paused,
            Ctrl::Speed => self.fast,
            Ctrl::Nuke => armed,
            _ => false,
        };
        let radius = if touch { r.w * 0.5 } else { RADIUS * s };
        if active {
            let g = r.grow(3.0 * s);
            let ring = if c == Ctrl::Nuke { BAD } else { ACCENT };
            q.push(Quad::rounded(Space::Screen, g.x, g.y, g.w, g.h, radius + 3.0 * s, ring));
        }
        q.push(Quad::rounded(Space::Screen, r.x, r.y, r.w, r.h, radius, card));
        if touch {
            let label = self.draw_ctrl_icon(q, c, r.x + r.w * 0.5, r.y + r.h * 0.5, s * 0.82, card, armed);
            // the armed nuke asks for the second press under its button
            if let (true, Some(f)) = (c == Ctrl::Nuke && armed, self.bold_font()) {
                let ts = 14.0 * s;
                let tw = f.measure(label, ts);
                let (bx, by) = (r.x + (r.w - tw) * 0.5 - 8.0 * s, r.y + r.h + 6.0 * s);
                q.push(Quad::rounded(Space::Screen, bx, by, tw + 16.0 * s, ts + 10.0 * s, 8.0 * s, BAD));
                f.draw(q, label, bx + 8.0 * s, by + 4.0 * s, ts, TEXT);
            }
            return;
        }
        let (cx, cy) = (r.x + r.w * 0.5, r.y + (r.h - 18.0 * s) * 0.45);
        let label = self.draw_ctrl_icon(q, c, cx, cy, s, card, armed);
        if let Some(f) = self.font.as_ref() {
            let ts = 13.0 * s;
            f.draw(q, label, cx - f.measure(label, ts) * 0.5, r.y + r.h - 20.0 * s, ts, if active { TEXT } else { MUTED });
        }
    }

    /// Draws a control's icon centered at (cx, cy) and returns its label.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_ctrl_icon(&self, q: &mut Vec<Quad>, c: Ctrl, cx: f32, cy: f32, s: f32, card: [f32; 4], armed: bool) -> &'static str {
        let font = self.bold_font();
        match c {
            Ctrl::Pause if self.paused => {
                // a plain play triangle, from thin bars that shrink to the tip
                let (w, h, n) = (20.0 * s, 24.0 * s, 16);
                let bw = w / n as f32;
                for k in 0..n {
                    let hgt = h * (1.0 - k as f32 / n as f32);
                    q.push(Quad::new(Space::Screen, cx - w * 0.4 + k as f32 * bw, cy - hgt * 0.5, bw + 0.5, hgt, TEXT));
                }
                "Resume"
            }
            Ctrl::Pause => {
                q.push(Quad::rounded(Space::Screen, cx - 9.0 * s, cy - 11.0 * s, 6.0 * s, 22.0 * s, 2.0 * s, TEXT));
                q.push(Quad::rounded(Space::Screen, cx + 3.0 * s, cy - 11.0 * s, 6.0 * s, 22.0 * s, 2.0 * s, TEXT));
                "Pause"
            }
            Ctrl::Speed => {
                if let Some(f) = font {
                    let t = if self.fast { "3x" } else { "1x" };
                    let ts = 24.0 * s;
                    f.draw(q, t, cx - f.measure(t, ts) * 0.5, cy - ts * 0.62, ts, TEXT);
                }
                "Speed"
            }
            Ctrl::Nuke => {
                // cartoon bomb: dark body with rim and shine, metal cap, curved fuse, flickering spark
                let d = 26.0 * s;
                let (bx, by) = (cx - 2.0 * s, cy + 3.0 * s);
                let pulse = (self.time as f32 * 10.0).sin() * 0.5 + 0.5;
                let rim = if armed { [0.95, 0.30 + 0.2 * pulse, 0.25, 1.0] } else { [0.55, 0.58, 0.70, 1.0] };
                let body = if armed { [0.45 + 0.25 * pulse, 0.08, 0.10, 1.0] } else { [0.13, 0.14, 0.20, 1.0] };
                let r = 1.5 * s;
                q.push(Quad::rounded(Space::Screen, bx - d * 0.5 - r, by - d * 0.5 - r, d + 2.0 * r, d + 2.0 * r, d * 0.5 + r, rim));
                q.push(Quad::rounded(Space::Screen, bx - d * 0.5, by - d * 0.5, d, d, d * 0.5, body));
                let hl = d * 0.28;
                q.push(Quad::rounded(Space::Screen, bx - d * 0.30, by - d * 0.30, hl, hl * 0.8, hl * 0.4, [1.0, 1.0, 1.0, 0.45]));
                // cap on the upper right of the body
                let (kx, ky) = (bx + d * 0.26, by - d * 0.44);
                q.push(Quad::rounded(Space::Screen, kx - 4.0 * s, ky - 3.0 * s, 8.0 * s, 6.0 * s, 1.5 * s, rim));
                // fuse: small segments curving up and to the right
                let fuse = [(1.0, -4.0), (3.0, -7.0), (6.0, -9.0), (9.0, -10.0)];
                for (fx, fy) in fuse {
                    q.push(Quad::rounded(Space::Screen, kx + fx * s - 1.5 * s, ky + fy * s - 1.5 * s, 3.0 * s, 3.0 * s, 1.5 * s, [0.85, 0.75, 0.55, 1.0]));
                }
                // spark: glow, cross and core
                let (sx, sy) = (kx + 10.0 * s, ky - 11.0 * s);
                let flick = 0.75 + 0.25 * (self.time as f32 * 23.0).sin();
                let g = 11.0 * s * flick;
                q.push(Quad::rounded(Space::Screen, sx - g * 0.5, sy - g * 0.5, g, g, g * 0.5, [1.0, 0.55, 0.15, 0.45]));
                let l = 10.0 * s * flick;
                q.push(Quad::rounded(Space::Screen, sx - l * 0.5, sy - 1.0 * s, l, 2.0 * s, 1.0 * s, ACCENT));
                q.push(Quad::rounded(Space::Screen, sx - 1.0 * s, sy - l * 0.5, 2.0 * s, l, 1.0 * s, ACCENT));
                q.push(Quad::rounded(Space::Screen, sx - 2.0 * s, sy - 2.0 * s, 4.0 * s, 4.0 * s, 2.0 * s, [1.0, 1.0, 0.9, 1.0]));
                if armed { "Again!" } else { "Nuke" }
            }
            _ => {
                let (o, i) = (24.0 * s, 14.0 * s);
                q.push(Quad::rounded(Space::Screen, cx - o * 0.5, cy - o * 0.5, o, o, o * 0.5, TEXT));
                q.push(Quad::rounded(Space::Screen, cx - i * 0.5, cy - i * 0.5, i, i, i * 0.5, card));
                q.push(Quad::new(Space::Screen, cx, cy - o * 0.5 - 1.0, o * 0.5 + 1.0, o * 0.5, card));
                q.push(Quad::rounded(Space::Screen, cx - 1.0 * s, cy - o * 0.5 - 3.0 * s, 8.0 * s, 8.0 * s, 1.5 * s, TEXT));
                "Restart"
            }
        }
    }
}

/// Small arrow pointing in direction `dir` (1 right, -1 left), its tip at (x, y), built from bars.
pub(crate) fn arrow(q: &mut Vec<Quad>, x: f32, y: f32, dir: i32, size: f32, color: [f32; 4]) {
    let d = dir.signum() as f32;
    let n = 5;
    let bw = size / n as f32;
    // dark outline first, then the colored head
    for (grow, col) in [(bw * 0.6, [0.03, 0.03, 0.06, 0.85]), (0.0, color)] {
        for k in 0..n {
            let h = size * (k as f32 + 1.0) / n as f32 + grow;
            let bx = if d > 0.0 { x - (k as f32 + 1.0) * bw } else { x + k as f32 * bw };
            q.push(Quad::new(Space::Screen, bx - grow * 0.25, y - h * 0.5, bw + grow * 0.5, h, col));
        }
    }
}

/// Arrow pointing down with its tip at (x, y), built from bars, with a dark outline.
pub(crate) fn arrow_down(q: &mut Vec<Quad>, x: f32, y: f32, size: f32, color: [f32; 4]) {
    let n = 6;
    let bh = size * 0.6 / n as f32;
    for (grow, col) in [(bh * 0.7, [0.03, 0.03, 0.06, 0.85]), (0.0, color)] {
        for k in 0..n {
            let w = size * (k as f32 + 1.0) / n as f32 + grow;
            q.push(Quad::new(Space::Screen, x - w * 0.5, y - (k as f32 + 1.0) * bh - grow * 0.25, w, bh + grow * 0.5, col));
        }
        // the shaft
        let sw = size * 0.36 + grow;
        q.push(Quad::new(Space::Screen, x - sw * 0.5, y - size - grow * 0.5, sw, size * 0.42 + grow, col));
    }
}

pub(crate) fn job_icon(job: Job) -> &'static str {
    match job {
        Job::Climb => "climber",
        Job::Glide => "glider",
        Job::Dig => "digger",
        Job::Tunnel => "tunneler",
        Job::Ramp => "rampbuilder",
        Job::Spring => "spring",
        Job::Stop => "stop",
        Job::Freeze => "freezer",
    }
}

/// Short name printed under the job icon.
pub(crate) fn job_short(job: Job) -> &'static str {
    match job {
        Job::Climb => "Climb",
        Job::Glide => "Glide",
        Job::Dig => "Dig",
        Job::Tunnel => "Tunnel",
        Job::Ramp => "Ramp",
        Job::Spring => "Spring",
        Job::Stop => "Stop",
        Job::Freeze => "Freeze",
    }
}

pub(crate) fn job_description(job: Job) -> &'static str {
    match job {
        Job::Climb => "Scales vertical walls. Stays with the Stellar.",
        Job::Glide => "Opens a leaf cape on long falls. Stays with the Stellar.",
        Job::Dig => "Digs straight down through soil.",
        Job::Tunnel => "Drills sideways through soil.",
        Job::Ramp => "Builds a rising ramp of 12 planks.",
        Job::Spring => "Places a pad that launches other Stellars.",
        Job::Stop => "Turns Stellars back. Tap it again to release.",
        Job::Freeze => "Turns into a solid crystal block.",
    }
}

fn walker_label(w: &Walker) -> String {
    let doing = match w.state {
        State::Falling { .. } | State::Launched { .. } => "Falling",
        State::Gliding => "Gliding",
        State::Climbing { .. } | State::ClimbOver { .. } => "Climbing",
        State::Digging { .. } => "Digger",
        State::Tunneling { .. } => "Tunneler",
        State::Building { .. } | State::OutOfPlanks { .. } => "Ramp builder",
        State::PlacingSpring { .. } => "Spring pad",
        State::Stopping => "Stopper",
        _ => "Stellar",
    };
    let mut s = doing.to_string();
    if w.climber {
        s.push_str(" + Climber");
    }
    if w.glider {
        s.push_str(" + Glider");
    }
    s
}
