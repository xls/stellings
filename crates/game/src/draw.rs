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

        match self.sprites.as_ref() {
            None => self.draw_placeholders(q),
            Some(sp) => {
                sp.draw(q, "entry_portal", tick, sx, sy - walker::HEIGHT as f32 * 0.5, false);
                sp.draw(q, "exit_gate", tick, ex, ey, false);
                for s in &self.world.springs {
                    let since = s.last_launch.map(|t| (self.world.tick - t) as u32).unwrap_or(u32::MAX);
                    let done = sp.anim("spring_pad").is_none_or(|a| a.finished_at(since, sp.tick_rate));
                    sp.draw(q, "spring_pad", if done { 0 } else { since }, s.x as f32 + 0.5, s.y as f32 + 1.0, false);
                }
                for (i, w) in self.world.walkers.iter().enumerate() {
                    let (x, y) = self.draw_pos(i);
                    if w.state == State::Frozen {
                        let (x, y) = (w.x as f32 + 0.5, w.y as f32 + 1.0);
                        if self.world.terrain.get(w.x, w.y - walker::CRYSTAL_H / 2) == sim::Material::Crystal {
                            sp.draw(q, "crystal_block", tick, x, y, false);
                        }
                        continue;
                    }
                    if let Some(id) = self.anim_id(w) {
                        sp.draw(q, id, w.age, x, y, w.dir < 0);
                    }
                }
            }
        }

        // water over the walkers, so drowning reads as sinking
        for r in &lv.water {
            let (x, y, w, h) = (r.x as f32, r.y as f32, r.w as f32, r.h as f32);
            q.push(Quad::new(Space::World, x, y, w, h, [0.16, 0.42, 0.85, 0.62]));
            let wave = (self.time as f32 * 2.0).sin() * 0.5 + 0.5;
            q.push(Quad::new(Space::World, x, y + wave * 0.6, w, 1.2, [0.6, 0.85, 1.0, 0.75]));
        }

        self.draw_particles(q);
        self.draw_plank_warnings(q, cam);

        // nuke countdown numbers
        if let Some(f) = self.bold_font() {
            let s = self.layout().0;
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

    pub(crate) fn draw_ui(&self, q: &mut Vec<Quad>, cam: &Camera) {
        let (s, _) = self.layout();
        let (px, py) = self.pointer;
        let font = self.font.as_ref();
        let bold = self.bold_font();
        let [il, it, ir, _] = self.insets;
        let sw = cam.screen[0];

        // highlighted walker: under the mouse, or briefly at the last tap
        let show_highlight = !self.pointer_is_touch || self.time < self.tap_highlight_until;
        if show_highlight && py < self.bar_top() && self.world.outcome() == Outcome::Running {
            if let Some(i) = self.walker_at(px, py, self.pointer_is_touch) {
                let w = &self.world.walkers[i];
                let [l, t, r, b] = self.draw_bounds(i);
                let stopper = w.state == State::Stopping;
                let ok = if stopper { self.selected == Job::Stop } else { self.world.can_assign(i, self.selected) };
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
                if let Some(f) = font {
                    let label = if stopper && self.selected == Job::Stop { "Stopper - tap to release".to_string() } else if stopper { "Stopper - pick the Stopper card to release".to_string() } else { walker_label(w) };
                    let size = 15.0 * s;
                    let tw = f.measure(&label, size);
                    let (cx, top) = Self::to_screen(cam, (l + r) * 0.5, t);
                    let (bx, by) = (cx - tw * 0.5 - 8.0 * s, top - size - 18.0 * s);
                    q.push(Quad::rounded(Space::Screen, bx, by, tw + 16.0 * s, size + 10.0 * s, 8.0 * s, PANEL));
                    f.draw(q, &label, bx + 8.0 * s, by + 4.0 * s, size, if ok { TEXT } else { MUTED });
                }
            }
        }

        // top stats
        if let Some(f) = font {
            let size = 18.0 * s;
            let out = juice::out_count(&self.world);
            let to_come = if self.world.nuked { 0 } else { self.level.walker_count - self.world.spawned };
            let running = self.world.outcome() == Outcome::Running;
            let tint = juice::saved_tint(self.world.saved, self.level.quota, juice::still_possible(&self.world), self.level.walker_count, running);
            let saved_col = match tint {
                juice::Tint::Good => GOOD,
                juice::Tint::Warn => ACCENT,
                juice::Tint::Normal => TEXT,
            };
            let lost = juice::lost_count(&self.world);
            let lost_col = if lost > 0 { BAD } else { TEXT };
            let chips: [(&str, String, [f32; 4]); 5] = [
                ("Level", format!("{} / {}", self.level_index + 1, self.levels.len()), TEXT),
                ("Out", out.to_string(), TEXT),
                ("Saved", format!("{} / {}", self.world.saved, self.level.quota), saved_col),
                ("Lost", lost.to_string(), lost_col),
                ("To come", to_come.to_string(), TEXT),
            ];
            // Saved chip pop: 1 at the moment the count goes up, easing to 0
            let pop = (1.0 - (self.time - self.saved_pop_at) / juice::POP_SECS).clamp(0.0, 1.0) as f32;
            let pop = pop * pop;
            let mut x = il + MARGIN * s;
            let y = it + MARGIN * s;
            let chip_h = size + 16.0 * s;
            let right = self.hud_buttons().iter().map(|(_, r)| r.x).fold(sw - ir, f32::min) - GAP * s;
            for (name, value, col) in chips {
                let nw = f.measure(name, size * 0.8);
                let vw = f.measure(&value, size);
                let w = nw + vw + 30.0 * s;
                if x + w > right {
                    break;
                }
                let p = if name == "Saved" { pop } else { 0.0 };
                if p > 0.0 {
                    let g = Rect::new(x, y, w, chip_h).grow(5.0 * s * p);
                    q.push(Quad::rounded(Space::Screen, g.x, g.y, g.w, g.h, 10.0 * s + 5.0 * s * p, [GOOD[0], GOOD[1], GOOD[2], 0.55 * p]));
                }
                q.push(Quad::rounded(Space::Screen, x, y, w, chip_h, 10.0 * s, PANEL));
                f.draw(q, name, x + 10.0 * s, y + 8.0 * s + size * 0.12, size * 0.8, MUTED);
                // the value grows from its own center, so the chip layout does not move
                let vs = size * (1.0 + 0.3 * p);
                let vx = x + 20.0 * s + nw - (vs - size) * vw / size * 0.5;
                let vy = y + 8.0 * s - (vs - size) * 0.5;
                bold.unwrap_or(f).draw(q, &value, vx, vy, vs, col);
                x += w + GAP * s;
            }
            // level name left of the round buttons, then the hint until the first job is given
            let name = &self.level.name;
            let nw = f.measure(name, size);
            if x + nw + MARGIN * s < right {
                bold.unwrap_or(f).draw_shadowed(q, name, right - nw - MARGIN * s, y + 8.0 * s, size, MUTED);
            }
            if self.hint_open && !self.level.hint.is_empty() {
                let hs = 17.0 * s;
                let lines = wrap(f, &self.level.hint, hs, (sw - il - ir - 80.0 * s).min(760.0 * s));
                let lh = hs * 1.3;
                let hw = lines.iter().map(|l| f.measure(l, hs)).fold(0.0, f32::max);
                let hx = (sw - hw) * 0.5;
                let hy = y + chip_h.max(HUD_BTN * s) + GAP * s;
                let ph = lh * lines.len() as f32 + 12.0 * s;
                q.push(Quad::rounded(Space::Screen, hx - 14.0 * s, hy, hw + 28.0 * s, ph, 10.0 * s, PANEL));
                for (k, l) in lines.iter().enumerate() {
                    f.draw(q, l, hx, hy + 6.0 * s + k as f32 * lh, hs, ACCENT);
                }
            }
            if self.paused && !self.ready {
                let t = "Paused";
                let ps = 34.0 * s;
                let b = bold.unwrap_or(f);
                b.draw_shadowed(q, t, (sw - b.measure(t, ps)) * 0.5, it + 110.0 * s, ps, ACCENT);
            }
        }

        // bottom bar
        let bar = self.bar_rect();
        q.push(Quad::rounded(Space::Screen, bar.x, bar.y, bar.w, bar.h, RADIUS * 1.4 * s, PANEL));
        let mut tooltip = None;
        let armed = self.time < self.nuke_armed_until;
        for (c, r) in self.controls() {
            let hover = !self.pointer_is_touch && r.contains(px, py);
            let card = if hover { CARD_HOVER } else { CARD };
            match c {
                Ctrl::Job(i) => {
                    let job = Job::ALL[i];
                    let stock = self.world.job_stock[i];
                    if job == self.selected {
                        let g = r.grow(3.0 * s);
                        q.push(Quad::rounded(Space::Screen, g.x, g.y, g.w, g.h, (RADIUS + 3.0) * s, ACCENT));
                    }
                    q.push(Quad::rounded(Space::Screen, r.x, r.y, r.w, r.h, RADIUS * s, card));
                    let alpha = if stock > 0 { 1.0 } else { 0.3 };
                    let icon = self.sprites.as_ref().and_then(|sp| sp.icons.get(job_icon(job)));
                    let box_s = 54.0 * s;
                    let (ix, iy) = (r.x + (r.w - box_s) * 0.5, r.y + 6.0 * s);
                    match icon {
                        Some(f) => {
                            let k = box_s / f.w.max(f.h);
                            let (w, h) = (f.w * k, f.h * k);
                            q.push(Quad::sprite(
                                Space::Screen,
                                ix + (box_s - w) * 0.5,
                                iy + (box_s - h) * 0.5,
                                w,
                                h,
                                f.page,
                                f.uv,
                                [1.0, 1.0, 1.0, alpha],
                            ));
                        }
                        None => q.push(Quad::rounded(
                            Space::Screen,
                            ix + 13.0 * s,
                            iy + 13.0 * s,
                            28.0 * s,
                            28.0 * s,
                            8.0 * s,
                            [0.95, 0.6, 0.25, alpha],
                        )),
                    }
                    if let Some(f) = font {
                        let n = stock.to_string();
                        let bs = 17.0 * s;
                        let bw = (f.measure(&n, bs) + 14.0 * s).max(26.0 * s);
                        let (bx, by) = (r.x + r.w - bw + 6.0 * s, r.y - 8.0 * s);
                        let bcol = if stock > 0 { ACCENT } else { [0.35, 0.37, 0.45, 1.0] };
                        q.push(Quad::rounded(Space::Screen, bx, by, bw, 26.0 * s, 13.0 * s, bcol));
                        let b = bold.unwrap_or(f);
                        b.draw(q, &n, bx + (bw - b.measure(&n, bs)) * 0.5, by + 2.0 * s, bs, DARK);
                        if !self.touch_ui {
                            let key = (i + 1).to_string();
                            f.draw(q, &key, r.x + 7.0 * s, r.y + 4.0 * s, 13.0 * s, MUTED);
                        }
                        let label = job_short(job);
                        let ls = 14.0 * s;
                        let col = if stock > 0 { TEXT } else { MUTED };
                        f.draw(q, label, r.x + (r.w - f.measure(label, ls)) * 0.5, r.y + r.h - 23.0 * s, ls, col);
                    }
                    let held = self.long_press.is_some_and(|(_, j, t0)| j == i && self.time - t0 >= LONG_PRESS_SECS);
                    if hover || held {
                        tooltip = Some((r, job));
                    }
                }
                _ => {
                    let active = match c {
                        Ctrl::Pause => self.paused,
                        Ctrl::Speed => self.fast,
                        Ctrl::Nuke => armed,
                        _ => false,
                    };
                    if active {
                        let g = r.grow(3.0 * s);
                        let ring = if c == Ctrl::Nuke { BAD } else { ACCENT };
                        q.push(Quad::rounded(Space::Screen, g.x, g.y, g.w, g.h, (RADIUS + 3.0) * s, ring));
                    }
                    q.push(Quad::rounded(Space::Screen, r.x, r.y, r.w, r.h, RADIUS * s, card));
                    let (cx, cy) = (r.x + r.w * 0.5, r.y + (r.h - 18.0 * s) * 0.45);
                    let label = self.draw_ctrl_icon(q, c, cx, cy, s, card, armed);
                    if let Some(f) = font {
                        let ts = 13.0 * s;
                        f.draw(q, label, cx - f.measure(label, ts) * 0.5, r.y + r.h - 20.0 * s, ts, if active { TEXT } else { MUTED });
                    }
                }
            }
        }

        // job tooltip
        if let (Some((r, job)), Some(f)) = (tooltip, font) {
            let (ts, ds) = (17.0 * s, 14.0 * s);
            let title = if self.touch_ui { job.name().to_string() } else { format!("{}  [{}]", job.name(), job as usize + 1) };
            let desc = job_description(job);
            let w = bold.unwrap_or(f).measure(&title, ts).max(f.measure(desc, ds)) + 24.0 * s;
            let h = ts + ds + 26.0 * s;
            let x = (r.x + r.w * 0.5 - w * 0.5).clamp(il + MARGIN * s, (sw - ir - w - MARGIN * s).max(il + MARGIN * s));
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
            let ts = 24.0 * s;
            f.draw(q, t, r.x + (r.w - f.measure(t, ts)) * 0.5, r.y + (r.h - ts * 1.2) * 0.5, ts, DARK);
        }

        self.draw_hud_buttons(q);
        self.draw_result(q);
        self.draw_ready(q);
    }

    /// Draws a control's icon centered at (cx, cy) and returns its label.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_ctrl_icon(&self, q: &mut Vec<Quad>, c: Ctrl, cx: f32, cy: f32, s: f32, card: [f32; 4], armed: bool) -> &'static str {
        let font = self.bold_font();
        match c {
            Ctrl::Pause if self.paused => {
                for k in 0..5 {
                    let hgt = (22.0 - k as f32 * 4.4) * s;
                    q.push(Quad::rounded(Space::Screen, cx - 9.0 * s + k as f32 * 4.4 * s, cy - hgt * 0.5, 4.4 * s, hgt, 1.0 * s, TEXT));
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
        Job::Climb => "Scales vertical walls. Stays with the walker.",
        Job::Glide => "Opens a leaf cape on long falls. Stays with the walker.",
        Job::Dig => "Digs straight down through soil.",
        Job::Tunnel => "Drills sideways through soil.",
        Job::Ramp => "Builds a rising ramp of 12 planks.",
        Job::Spring => "Places a pad that launches other walkers.",
        Job::Stop => "Turns walkers back. Tap it again to release.",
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
        _ => "Walker",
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
