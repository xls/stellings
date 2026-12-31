//! Drawing of the world and the in-game interface.

use render::{Camera, Quad, Space, Symbol};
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

        q.extend_from_slice(&self.landscape.ledges);
        self.draw_shaft_dust(q);
        self.draw_pits(q);
        self.draw_plants(q);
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

        // Keep the arch planted on the floor. Signal arrivals with light,
        // without scaling the building or covering the walkers with a flash.
        let t = self.portal_time as f32;
        let mut birth = 0.0_f32;
        let mut light = 0.0_f32;
        if !self.settings.reduce_motion {
            if self.world.spawned > 0 {
                let last = (self.world.spawned - 1) as u64 * lv.spawn_interval.max(1) as u64;
                let age = self.world.tick.saturating_sub(last + 1) as f64 * crate::STEP_SECS + self.acc;
                birth = portal_pulse(age);
            }
            let rescue = self.save_stars.last().map_or(0.0, |s| portal_pulse(self.time - s.0));
            light = (rescue + 0.55 * self.goal_pulse() + 1.4 * portal_pulse(self.time - self.quota_at)).min(1.6);
        }
        q.push(Quad::vortex(Space::World, [sx, sy - walker::HEIGHT as f32 * 0.5], 38.0, t, birth));
        q.push(Quad::gate(Space::World, self.gate_page, [ex, ey], 30.0, t, light));

        match self.sprites.as_ref() {
            None => self.draw_placeholders(q),
            Some(sp) => {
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
        // the nearest scenery covers everything in the world, the gate and water included
        self.draw_foreground(q, Some(cam));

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

        let mut saved_at = None;
        if let Some(f) = font {
            saved_at = self.draw_score(q,&hud,running);
            // the hint until the first job is given, translucent at the top of the playfield
            if self.hint_open && !self.level.hint.is_empty() && !self.ready && !matches!(self.coach_step(), Some(crate::coach::CoachStep::Card | crate::coach::CoachStep::Spot)) {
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
            let slot = hud.cards.iter().position(|&(i, _)| i == job as usize).unwrap_or(0) + 1;
            let title = if self.touch_ui { job.name().to_string() } else { format!("{}  [{slot}]", job.name()) };
            let desc = job_description(job);
            let w = bold.unwrap_or(f).measure(&title, ts).max(f.measure(desc, ds)) + 24.0 * s;
            let h = ts + ds + 26.0 * s;
            let (l, rr) = (hud.view.x + MARGIN * s, hud.view.x + hud.view.w - MARGIN * s);
            let x = (r.x + r.w * 0.5 - w * 0.5).clamp(l, (rr - w).max(l));
            let y = hud.bar.y - h - 14.0 * s;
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
            let bob = if self.settings.reduce_motion { 0.0 } else { (self.portal_time as f32 * 4.0).sin() * 3.0 * s + 3.0 * s };
            arrow_down(q, gx, gy - 8.0 * s - bob, 22.0 * s, ACCENT);
        }

        self.draw_coach(q, cam, &hud);
        self.draw_hud_buttons(q);
        self.draw_result(q);
        self.draw_ready(q);
    }

    /// Keep the target in view. Full counts are available in the pause menu.
    fn draw_score(&self, q: &mut Vec<Quad>, hud: &crate::hud::Hud, running: bool) -> Option<(f32, f32)> {
        let f = self.bold_font()?;
        let s = hud.s;
        let a = self.safe_rect();
        let b = hud.chip_row;
        let (saved, quota) = (self.world.saved, self.level.quota);
        let col = match juice::saved_tint(saved, quota, juice::still_possible(&self.world), self.level.walker_count, running) {
            juice::Tint::Good => GOOD,
            juice::Tint::Warn => ACCENT,
            juice::Tint::Normal => IVORY,
        };
        let value = format!("Saved  {saved} / {quota}");
        let size = (20.0 * s).min((b.w - 51.0 * s).max(1.0) / f.measure(&value, 1.0));
        let r = hud.place_chips(&[f.measure(&value, size) + 50.0 * s]).first().copied()?;
        let cy = r.y + r.h * 0.5;
        let cx = r.x + 20.0 * s;
        let pop = self.saved_pop();
        q.push(Quad::enamel(r.x, r.y, r.w, r.h, r.h * 0.5, s, CARD, pop > 0.4));
        q.push(Quad::symbol(Symbol::Star, cx, cy, (27.0 + 7.0 * pop) * s, IVORY));
        f.draw_shadowed(q, &value, r.x + 38.0 * s, cy - f.line_height(size) * 0.5, size, col);
        let center = a.x + a.w * 0.5;
        let room = 2.0 * (center - r.x - r.w - 12.0 * s).min(b.x + b.w - center);
        let title = format!("{:02}   {}", self.level_index + 1 - self.map_first, self.level.name);
        let ts = 22.0 * s;
        let tw = f.measure(&title, ts);
        if tw <= room {
            f.draw_shadowed(q, &title, center - tw * 0.5, cy - f.line_height(ts) * 0.5, ts, IVORY);
            if tw + 118.0 * s <= room {
                for dir in [-1.0, 1.0] {
                    let x = center + dir * (tw * 0.5 + 21.0 * s);
                    q.push(Quad::symbol(Symbol::Star, x, cy, 12.0 * s, IVORY));
                    let start = if dir > 0.0 { x + 8.0 * s } else { x - 32.0 * s };
                    q.push(Quad::rounded(Space::Screen, start, cy - 0.7 * s, 24.0 * s, 1.4 * s, s, ACCENT));
                }
            }
        }
        Some((cx, cy))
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

    /// Tool silhouettes share the same stock badge on mouse and touch.
    fn draw_card(&self, q: &mut Vec<Quad>, i: usize, r: Rect, s: f32, _touch: bool, hover: bool) {
        let job = Job::ALL[i];
        let stock = self.world.job_stock[i];
        let active = job == self.selected && stock > 0;
        let face = if hover { CARD_HOVER } else { CARD };
        q.push(Quad::enamel(r.x, r.y, r.w, r.h, 0.23 * r.h, s, face, active));
        let icon = r.w.min(r.h) * 0.86;
        let x = r.x + (r.w - icon) * 0.5;
        let y = r.y + (r.h - icon) * 0.5;
        q.push(self.landscape.tool(job, x, y, icon, if stock == 0 { 0.3 } else { 1.0 }));
        let Some(f) = self.bold_font() else { return };
        let n = stock.to_string();
        let bs = 15.0 * s;
        let bh = bs * 1.36;
        let bw = (f.measure(&n, bs) + 8.0 * s).max(bh);
        let (bx, by) = (r.x + r.w - bw + 2.0 * s, r.y + r.h - bh + 2.0 * s);
        let bp = crate::anim::progress(self.time, self.stock_bump[i], 0.2);
        let color = if stock > 0 {
            IVORY
        } else if bp < 1.0 {
            BAD
        } else {
            MUTED
        };
        let start = q.len();
        q.push(Quad::enamel(bx, by, bw, bh, bh * 0.5, s * 0.68, PANEL, false));
        f.draw(q, &n, bx + (bw - f.measure(&n, bs)) * 0.5, by + (bh - f.line_height(bs)) * 0.5, bs, color);
        if bp < 1.0 && !self.settings.reduce_motion {
            let sc = 1.0 + 0.26 * (1.0 - crate::anim::ease_out_cubic(bp));
            crate::anim::transform(&mut q[start..], bx + bw * 0.5, by + bh * 0.5, sc, sc, 0.0, 0.0, 1.0);
        }
        if active {
            let pulse = if self.settings.reduce_motion { 0.5 } else { 0.5 + 0.5 * (self.time as f32 * 3.8).sin() };
            for (x, y, k) in [(r.x + 4.0 * s, r.y + 6.0 * s, pulse), (r.x + r.w - 4.0 * s, r.y + 6.0 * s, 1.0 - pulse)] {
                let d = (6.0 + 9.0 * k) * s;
                q.push(Quad::rounded(Space::Screen, x - d * 0.5, y - s, d, 2.0 * s, s, IVORY));
                q.push(Quad::rounded(Space::Screen, x - s, y - d * 0.5, 2.0 * s, d, s, IVORY));
            }
        }
    }

    /// Pause, speed, nuke or restart: a card in the bar with a mouse, a round button on touch.
    #[allow(clippy::too_many_arguments)]
    fn draw_ctrl(&self, q: &mut Vec<Quad>, c: Ctrl, r: Rect, s: f32, touch: bool, hover: bool) {
        let armed = self.time < self.nuke_armed_until;
        let card = if hover {
            CARD_HOVER
        } else if touch {
            PANEL
        } else {
            CARD
        };
        let active = match c {
            Ctrl::Pause => self.paused,
            Ctrl::Speed => self.speed > 1,
            Ctrl::Nuke => armed,
            _ => false,
        };
        let face = if c == Ctrl::Nuke && armed { BAD } else { card };
        q.push(Quad::enamel(r.x, r.y, r.w, r.h, r.h * 0.28, s, face, active));
        if touch {
            let label = self.draw_ctrl_icon(q, c, r.x + r.w * 0.5, r.y + r.h * 0.5, s * 0.82, armed);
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
        let (cx, cy) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
        let label = self.draw_ctrl_icon(q, c, cx, cy, s, armed);
        if (hover || (armed && c == Ctrl::Nuke))
            && let Some(f) = self.bold_font()
        {
            let size = 14.0 * s;
            let w = f.measure(label, size) + 14.0 * s;
            let x = (cx - w * 0.5).min(self.safe_rect().x + self.safe_rect().w - w);
            q.push(Quad::rounded(Space::Screen, x, r.y - 32.0 * s, w, 25.0 * s, 8.0 * s, PANEL));
            f.draw(q, label, x + 7.0 * s, r.y - 28.0 * s, size, IVORY);
        }
    }

    /// Draws a control's icon centered at (cx, cy) and returns its label.
    fn draw_ctrl_icon(&self, q: &mut Vec<Quad>, c: Ctrl, cx: f32, cy: f32, s: f32, armed: bool) -> &'static str {
        let font = self.bold_font();
        match c {
            Ctrl::Pause if self.paused => {
                q.push(Quad::symbol(Symbol::Play, cx, cy, 30.0 * s, TEXT));
                "Resume"
            }
            Ctrl::Pause => {
                q.push(Quad::rounded(Space::Screen, cx - 9.0 * s, cy - 11.0 * s, 6.0 * s, 22.0 * s, 2.0 * s, TEXT));
                q.push(Quad::rounded(Space::Screen, cx + 3.0 * s, cy - 11.0 * s, 6.0 * s, 22.0 * s, 2.0 * s, TEXT));
                "Pause"
            }
            Ctrl::Speed => {
                if let Some(f) = font {
                    // the current speed, as the player has set it
                    let t = ["1x", "2x", "3x"][usize::from(self.speed.clamp(1, 3) - 1)];
                    let ts = 15.0 * s;
                    for dx in [-6.0,6.0] {
                        q.push(Quad::symbol(Symbol::Play,cx+dx*s,cy-7.0*s,17.0*s,IVORY));
                    }
                    f.draw(q, t, cx - f.measure(t, ts) * 0.5, cy+0.6*s, ts, IVORY);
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
            Ctrl::Job(_) => unreachable!("job cards are drawn separately"),
            Ctrl::Restart => {
                q.push(Quad::symbol(Symbol::Restart, cx, cy, 30.0 * s, TEXT));
                "Restart"
            }
        }
    }
}

/// Short attack and a soft decay, sampled at display cadence.
fn portal_pulse(age: f64) -> f32 {
    let u = (age / 0.42).clamp(0.0, 1.0) as f32;
    (u * 8.0).min(1.0) * (1.0 - u).powi(2)
}

/// Small pointer with its tip at (x, y).
pub(crate) fn arrow(q: &mut Vec<Quad>, x: f32, y: f32, dir: i32, size: f32, color: [f32; 4]) {
    let symbol = if dir > 0 { Symbol::Right } else { Symbol::Left };
    q.push(Quad::symbol(symbol, x - dir.signum() as f32 * size * 0.5, y, size * 1.4, color));
}

pub(crate) fn arrow_down(q: &mut Vec<Quad>, x: f32, y: f32, size: f32, color: [f32; 4]) {
    q.push(Quad::symbol(Symbol::Down, x, y - size * 0.5, size * 1.4, color));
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
