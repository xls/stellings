//! Drawing of the title screen, level select, menus, panels, result banner and ready prompt.

use render::{Quad, Space};
use sim::{Outcome, walker};

use crate::draw::{job_description, job_icon};
use crate::sprites::push_frame;
use crate::text::Font;
use crate::ui::*;
use crate::Game;
use crate::anim::{self, CARD_IN_SECS, DIM_SECS, FADE_IN_SECS, FADE_OUT_SECS, PANEL_IN_SECS, SPRING_SECS, STAGGER_SECS};

const BACKDROP: [f32; 4] = [0.05, 0.06, 0.11, 1.0];
const TRACK: [f32; 4] = [0.25, 0.27, 0.38, 1.0];
const LOCKED_CARD: [f32; 4] = [0.07, 0.11, 0.24, 0.94];
const RIM: [f32; 4] = [0.30, 0.33, 0.50, 0.9];

/// Splits `text` into lines no wider than `max_w`. A single long word stays on its own line.
pub(crate) fn wrap(f: &Font, text: &str, size: f32, max_w: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if !line.is_empty() && f.measure(&candidate, size) > max_w {
            lines.push(std::mem::replace(&mut line, word.to_string()));
        } else {
            line = candidate;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// `text` shortened with "..." to fit `max_w`.
fn ellipsize(f: &Font, text: &str, size: f32, max_w: f32) -> String {
    if f.measure(text, size) <= max_w {
        return text.to_string();
    }
    let mut s: String = text.to_string();
    while !s.is_empty() && f.measure(&format!("{s}..."), size) > max_w {
        s.pop();
    }
    format!("{}...", s.trim_end())
}

fn centered(f: &Font, q: &mut Vec<Quad>, text: &str, cx: f32, y: f32, size: f32, color: [f32; 4]) {
    f.draw(q, text, cx - f.measure(text, size) * 0.5, y, size, color);
}

fn circle(q: &mut Vec<Quad>, cx: f32, cy: f32, d: f32, color: [f32; 4]) {
    q.push(Quad::rounded(Space::Screen, cx - d * 0.5, cy - d * 0.5, d, d, d * 0.5, color));
}

/// Check mark built from round dots along two strokes.
fn check_mark(q: &mut Vec<Quad>, cx: f32, cy: f32, size: f32, color: [f32; 4]) {
    let pts = [(-0.34, 0.02), (-0.10, 0.26), (0.36, -0.24)];
    let dot = size * 0.17;
    for w in pts.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        for k in 0..=10 {
            let t = k as f32 / 10.0;
            circle(q, cx + (x0 + (x1 - x0) * t) * size, cy + (y0 + (y1 - y0) * t) * size, dot, color);
        }
    }
}

/// Padlock: shackle ring and body.
fn padlock(q: &mut Vec<Quad>, cx: f32, cy: f32, size: f32, color: [f32; 4], bg: [f32; 4]) {
    let (sw, sh) = (size * 0.56, size * 0.62);
    let t = size * 0.12;
    q.push(Quad::rounded(Space::Screen, cx - sw * 0.5, cy - size * 0.5, sw, sh, sw * 0.5, color));
    q.push(Quad::rounded(Space::Screen, cx - sw * 0.5 + t, cy - size * 0.5 + t, sw - 2.0 * t, sh, (sw - 2.0 * t) * 0.5, bg));
    let (bw, bh) = (size * 0.78, size * 0.52);
    q.push(Quad::rounded(Space::Screen, cx - bw * 0.5, cy + size * 0.5 - bh, bw, bh, size * 0.1, color));
    circle(q, cx, cy + size * 0.5 - bh * 0.55, size * 0.14, bg);
}

/// Five-pointed star built from round dots along its outline, with a filled middle.
pub(crate) fn star(q: &mut Vec<Quad>, cx: f32, cy: f32, size: f32, color: [f32; 4]) {
    let r_out = size * 0.5;
    let r_in = r_out * 0.45;
    let pt = |k: usize| {
        let r = if k.is_multiple_of(2) { r_out } else { r_in };
        let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0;
        (cx + r * a.cos(), cy + r * a.sin())
    };
    let dot = size * 0.16;
    for k in 0..10 {
        let ((x0, y0), (x1, y1)) = (pt(k), pt(k + 1));
        for j in 0..=6 {
            let t = j as f32 / 6.0;
            circle(q, x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, dot, color);
        }
        // fill toward the middle
        let (mx, my) = ((x0 + cx) * 0.5, (y0 + cy) * 0.5);
        circle(q, mx, my, if k.is_multiple_of(2) { dot * 1.3 } else { dot * 1.6 }, color);
    }
    circle(q, cx, cy, r_in * 2.0, color);
}

/// Small deterministic hash in 0..1 for star placement.
fn hash(i: u32, k: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9e37_79b9) ^ k.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    (x & 0xffff) as f32 / 65535.0
}

impl Game {
    fn hovered(&self, r: Rect) -> bool {
        !self.pointer_is_touch && r.contains(self.pointer.0, self.pointer.1)
    }

    fn held(&self, u: Ui) -> bool {
        self.grab.is_some_and(|g| g.item == Some(u) && !g.moved)
    }

    fn screen_rect(&self) -> Rect {
        let (sw, sh) = self.renderer.size();
        Rect::new(0.0, 0.0, sw as f32, sh as f32)
    }

    fn fill_screen(&self, q: &mut Vec<Quad>, color: [f32; 4]) {
        let r = self.screen_rect();
        q.push(Quad::new(Space::Screen, r.x, r.y, r.w, r.h, color));
    }

    fn panel(&self, q: &mut Vec<Quad>, r: Rect, s: f32) {
        let g = r.grow(2.0 * s);
        q.push(Quad::rounded(Space::Screen, g.x, g.y, g.w, g.h, 20.0 * s, RIM));
        q.push(Quad::rounded(Space::Screen, r.x, r.y, r.w, r.h, 18.0 * s, [PANEL[0], PANEL[1], PANEL[2], 1.0]));
    }

    /// Rounded button with a centered label. Primary buttons are filled with the accent color.
    /// A held button sinks onto its lip, shrinks and darkens; on release it springs back.
    fn button(&self, q: &mut Vec<Quad>, u: Ui, r: Rect, label: &str, s: f32, primary: bool) {
        let hover = self.hovered(r);
        let held = self.held(u);
        let fill = match (primary, hover) {
            (true, false) => ACCENT,
            (true, true) => [1.0, 0.87, 0.48, 1.0],
            (false, false) => CARD,
            (false, true) => CARD_HOVER,
        };
        let shade = |c: [f32; 4], k: f32| [c[0] * k, c[1] * k, c[2] * k, c[3]];
        let fill = if held { shade(fill, 0.88) } else { fill };
        let k = q.len();
        let radius = (r.h * 0.3).min(16.0 * s);
        let lip = 3.0 * s;
        let border = r.grow(1.5*s);
        q.push(Quad::rounded(Space::Screen, border.x,border.y,border.w,border.h+lip,radius+1.5*s,
            if primary { [1.0,0.94,0.65,1.0] } else { [0.86,0.66,0.33,1.0] }));
        if held {
            q.push(Quad::rounded(Space::Screen, r.x, r.y + lip, r.w, r.h, radius, fill));
        } else {
            q.push(Quad::rounded(Space::Screen, r.x, r.y + lip, r.w, r.h, radius, shade(fill, 0.62)));
            q.push(Quad::rounded(Space::Screen, r.x, r.y, r.w, r.h, radius, fill));
        }
        let ty_off = if held { lip } else { 0.0 };
        if let Some(f) = self.bold_font() {
            let ts = (r.h * 0.42).min(24.0 * s);
            let ty = r.y + ty_off + (r.h - f.line_height(ts)) * 0.5;
            centered(f, q, label, r.x + r.w * 0.5, ty, ts, if primary { DARK } else { TEXT });
        }
        let scale = if held {
            0.94
        } else if let Some((ru, t0)) = self.released.filter(|(ru, _)| *ru == u) {
            let _ = ru;
            anim::press_scale(anim::progress(self.time, t0, SPRING_SECS))
        } else {
            1.0
        };
        if scale != 1.0 {
            anim::transform(&mut q[k..], r.x + r.w * 0.5, r.y + r.h * 0.5, scale, scale, 0.0, 0.0, 1.0);
        }
    }

    /// Dim behind a panel: 0 to 1 over the first moments after it opened.
    fn dim_level(&self) -> f32 {
        anim::ease_out_cubic(anim::progress(self.time, self.overlay_since, DIM_SECS))
    }

    /// Scales and fades a just-opened panel in: the quads from `k` on, about the panel center.
    fn pop_in(&self, q: &mut [Quad], k: usize, panel: Rect) {
        let p = anim::progress(self.time, self.overlay_since, PANEL_IN_SECS);
        if p >= 1.0 {
            return;
        }
        let sc = anim::lerp(0.9, 1.0, anim::ease_out_back(p));
        anim::transform(&mut q[k..], panel.x + panel.w * 0.5, panel.y + panel.h * 0.5, sc, sc, 0.0, 0.0, anim::ease_out_cubic(p));
    }

    /// Screen change veil: fades to the backdrop before the switch and back out after it.
    pub(crate) fn draw_fade(&self, q: &mut Vec<Quad>) {
        let a = match self.pending {
            Some((_, t0)) => anim::ease_in_out_cubic(anim::progress(self.time, t0, FADE_OUT_SECS)),
            None => 1.0 - anim::ease_out_cubic(anim::progress(self.time, self.fade_in_at, FADE_IN_SECS)),
        };
        if a > 0.0 {
            self.fill_screen(q, [BACKDROP[0], BACKDROP[1], BACKDROP[2], a]);
        }
    }

    /// Draws animation `id` in screen space with its anchor at (x, y), `k` screen pixels per world unit.
    #[allow(clippy::too_many_arguments)]
    fn anim_screen(&self, q: &mut Vec<Quad>, id: &str, ticks: u32, x: f32, y: f32, k: f32, flip: bool) -> bool {
        let Some(a) = self.sprites.as_ref().and_then(|sp| sp.anim(id).map(|a| (a, sp.tick_rate))) else { return false };
        let (a, rate) = a;
        let f = &a.frames[a.index_at(ticks, rate)];
        push_frame(q, Space::Screen, f, a.scale * k, x, y, flip);
        true
    }

    // ---- title ----

    pub(crate) fn draw_title(&self, q: &mut Vec<Quad>) {
        let l = self.title_layout();
        let s = l.s;
        let full = self.screen_rect();
        let a = self.safe_rect();
        let t = self.time as f32;
        let gy = l.ground_y;

        // The world pass supplies the painted observatory and drifting lights.
        self.fill_screen(q, [0.025, 0.035, 0.14, 0.18]);

        // ground with a terrain look: grass edge, soil with pebbles, a stone layer at the bottom
        let soil = [0.43, 0.27, 0.17, 1.0];
        q.push(Quad::new(Space::Screen, 0.0, gy, full.w, full.h - gy, soil));
        let depth = full.h - gy;
        q.push(Quad::new(Space::Screen, 0.0, gy + depth * 0.45, full.w, depth * 0.12, [0.38, 0.23, 0.15, 1.0]));
        let stone_y = gy + depth * 0.72;
        q.push(Quad::new(Space::Screen, 0.0, stone_y, full.w, full.h - stone_y, [0.30, 0.30, 0.38, 1.0]));
        let rocks = (full.w / (46.0 * s)).ceil() as u32 + 1;
        for i in 0..rocks {
            let w = (34.0 + 20.0 * hash(i, 21)) * s;
            let h = (14.0 + 10.0 * hash(i, 22)) * s;
            let x = i as f32 * 46.0 * s - 10.0 * s + 8.0 * s * hash(i, 23);
            let y = stone_y - h * 0.3 + (full.h - stone_y) * 0.5 * hash(i, 24);
            q.push(Quad::rounded(Space::Screen, x, y, w, h, h * 0.45, [0.36, 0.36, 0.46, 1.0]));
            q.push(Quad::rounded(Space::Screen, x + w * 0.15, y + h * 0.15, w * 0.4, h * 0.25, h * 0.12, [0.46, 0.46, 0.56, 1.0]));
        }
        let pebbles = (full.w * depth * 0.72 / (900.0 * s * s)) as u32;
        for i in 0..pebbles.min(400) {
            let x = hash(i, 31) * full.w;
            let y = gy + 10.0 * s + hash(i, 32) * (stone_y - gy - 14.0 * s);
            let d = (2.5 + 4.0 * hash(i, 33)) * s;
            let col = if hash(i, 34) > 0.5 { [0.33, 0.20, 0.12, 1.0] } else { [0.58, 0.42, 0.30, 1.0] };
            q.push(Quad::rounded(Space::Screen, x, y, d * 1.4, d, d * 0.45, col));
        }
        let grass = 9.0 * s;
        q.push(Quad::new(Space::Screen, 0.0, gy - 1.0 * s, full.w, grass, [0.30, 0.62, 0.30, 1.0]));
        q.push(Quad::new(Space::Screen, 0.0, gy - 1.0 * s, full.w, 3.0 * s, [0.55, 0.86, 0.46, 1.0]));
        q.push(Quad::new(Space::Screen, 0.0, gy + grass - 1.0 * s, full.w, 3.0 * s, [0.25, 0.42, 0.20, 1.0]));
        let tufts = (full.w / (22.0 * s)) as u32 + 1;
        for i in 0..tufts {
            let x = i as f32 * 22.0 * s + 10.0 * s * hash(i, 41);
            let h = (4.0 + 7.0 * hash(i, 42)) * s;
            q.push(Quad::rounded(Space::Screen, x, gy - h, 3.0 * s, h + 2.0 * s, 1.5 * s, [0.42, 0.78, 0.40, 1.0]));
            q.push(Quad::rounded(Space::Screen, x + 4.0 * s, gy - h * 0.6, 3.0 * s, h * 0.6 + 2.0 * s, 1.5 * s, [0.36, 0.70, 0.36, 1.0]));
        }

        for i in 0..8 {
            let x = full.w * ((i as f32 + 0.23 + hash(i, 45)*0.5) / 8.0);
            crate::scenery::flora(q, self.flora_page, 0, Space::Screen, x, gy+2.0*s, (24.0+hash(i,46)*31.0)*s);
        }

        // portal, gate and a crowd strolling from one to the other
        let buttons_bottom = l.buttons.first().map_or(a.y, |(_, r)| r.y + r.h);
        let wpx = ((gy - buttons_bottom) / 2.6).clamp(28.0 * s.min(1.5), 90.0 * s);
        let k = wpx / walker::HEIGHT as f32;
        let portal_x = a.x + a.w * 0.11;
        let drop = 2.1 * wpx;
        let spawn_y = gy - drop;
        let gate_x = a.x + a.w * 0.87;
        // portal and gate are large, but stay clear of the buttons: beside them or below them
        let (bx0, bx1) = (l.buttons.first().map_or(a.x, |(_, r)| r.x), l.buttons.last().map_or(a.x, |(_, r)| r.x + r.w));
        let clear_y = buttons_bottom + 40.0 * s;
        let gap = 10.0 * s;
        let (pt, pr) = (-15.0_f32, 15.0_f32);
        let (gl, gt) = (-15.0_f32, -30.0_f32);
        let half_h = walker::HEIGHT as f32 * 0.5;
        let beside_p = (bx0 - gap - portal_x) / pr.max(0.1);
        let below_p = (spawn_y - clear_y) / (half_h - pt).max(0.1);
        let big_p = (k * 1.35).min(beside_p.max(below_p)).max(k * 0.5);
        let beside_g = (gate_x - bx1 - gap) / (-gl).max(0.1);
        let below_g = (gy - clear_y) / (-gt).max(0.1);
        let big_g = (k * 1.35).min(beside_g.max(below_g)).max(k * 0.5);
        let ticks = |secs: f32| (secs.max(0.0) * sim::TICK_RATE as f32) as u32;
        let time = self.portal_time as f32;
        q.push(Quad::vortex(Space::Screen, [portal_x, spawn_y - half_h * big_p], 38.0 * big_p, time, 0.0));
        q.push(Quad::gate(Space::Screen, self.gate_page, [gate_x, gy], 30.0 * big_g, time, 0.0));
        let (fall_t, exit_t, speed) = (0.7, 1.2, 0.95 * wpx);
        let walk_t = (gate_x - portal_x) / speed;
        let period = fall_t + walk_t + exit_t + 0.6;
        let n = 10;
        for i in 0..n {
            let lt = (t + i as f32 * period / n as f32) % period;
            let (id, x, y, ticks_in) = if lt < fall_t {
                let f = lt / fall_t;
                ("fall", portal_x, spawn_y + drop * f * f, lt)
            } else if lt < fall_t + walk_t {
                ("walk", portal_x + (lt - fall_t) * speed, gy, lt - fall_t)
            } else {
                let e = lt - fall_t - walk_t;
                let done = self.sprites.as_ref().and_then(|sp| sp.anim("exit").map(|a| a.finished_at(ticks(e), sp.tick_rate)));
                if done.unwrap_or(e > exit_t) || e > exit_t {
                    continue;
                }
                ("exit", gate_x, gy, e)
            };
            if !self.anim_screen(q, id, ticks(ticks_in), x, y, k, false) {
                q.push(Quad::rounded(Space::Screen, x - wpx * 0.2, y - wpx, wpx * 0.4, wpx, wpx * 0.15, [0.35, 0.85, 0.95, 1.0]));
            }
        }

        // name and buttons
        if let Some(b) = self.title_font() {
            let name = crate::GAME_NAME;
            let bob = (t * 1.6).sin() * 3.0 * s;
            let tw = b.measure(name, l.title_size);
            let tx = a.x + (a.w - tw) * 0.5;
            b.draw_shadowed(q, name, tx, l.title_y + bob, l.title_size, ACCENT);
        }
        if let Some(f) = self.font.as_ref() {
            let sub = "Get the Stellars home";
            centered(f, q, sub, a.x + a.w * 0.5, l.title_y + l.title_size * 1.12, 24.0 * s, TEXT);
        }
        for &(u, r) in &l.buttons {
            self.button(q, u, r, u.label(), s, u == Ui::Play);
        }
        if let (Some(f), Some((_, r))) = (self.font.as_ref(), l.buttons.first()) {
            let n = (0..self.levels.len()).filter(|&i| self.cleared(i)).count();
            if n > 0 {
                let line = format!("{n} of {} levels cleared", self.levels.len());
                centered(f, q, &line, a.x + a.w * 0.5, r.y + r.h + 14.0 * s, 18.0 * s, MUTED);
            }
        }
    }

    // ---- level select ----

    pub(crate) fn draw_levels(&self, q: &mut Vec<Quad>) {
        let l = self.levels_layout();
        let s = l.s;
        let a = self.safe_rect();
        let cx = a.x + a.w * 0.5;
        let bottom = a.y + a.h;
        let first = self.map_first;
        let total = l.cards.len();
        let cleared = l.cards.iter().filter(|(i, _)| self.cleared(*i)).count();
        let stars = l.cards.iter().filter(|(i, _)| self.record(*i).is_some_and(|r| r.all)).count();
        let current = l.cards.iter().find(|(i, _)| !self.cleared(*i)).map_or(first, |c| c.0);
        let mut focus = current;
        let Some(f) = self.bold_font() else { return };
        self.fill_screen(q, [0.02, 0.025, 0.13, 0.24]);
        let label = |q: &mut Vec<Quad>, text: &str, x: f32, y: f32, size: f32, col| {
            let size = size * s;
            f.draw_shadowed(q, text, x - f.measure(text, size) * 0.5, y - f.line_height(size) * 0.5, size, col);
        };
        let world = &self.levels[first].group;
        label(q, &format!("WORLD  {:02}", l.map + 1), cx, a.y + 17.0 * s, 15.0, ACCENT);
        label(q, world, cx, a.y + 48.0 * s, 37.0, TEXT);
        let right = a.x + a.w - 72.0 * s;
        let r = Rect::new(right - 54.0 * s, a.y + 18.0 * s, 106.0 * s, 46.0 * s);
        q.push(Quad::rounded(Space::Screen, r.x, r.y, r.w, r.h, r.h / 2.0, PANEL));
        star(q, right - 31.0 * s, a.y + 41.0 * s, 19.0 * s, ACCENT);
        label(q, &format!("{stars} / {total}"), right + 12.0 * s, a.y + 41.0 * s, 18.0, TEXT);

        // A dotted trail bows out around each hairpin. Painted behind the buttons
        // so even a locked destination remains distinct from the trail.
        let center = |r: Rect| (r.x + r.w * 0.5, r.y + r.h * 0.5);
        for pair in l.cards.windows(2) {
            let (i, r) = pair[0];
            let (x0, y0) = center(r);
            let (x1, y1) = center(pair[1].1);
            let bend = if (x1 - x0).abs() < 50.0 * s { (x0 - cx).signum() * 30.0 * s } else { 0.0 };
            let n = (((x1 - x0).hypot(y1 - y0) + bend.abs()) / (11.0 * s)).round() as usize;
            let lit = self.cleared(i);
            for k in 1..n {
                let u = k as f32 / n as f32;
                let arc = 4.0 * u * (1.0 - u);
                let x = x0 + u * (x1 - x0) + bend * arc;
                let y = y0 + u * (y1 - y0) + 7.0 * s * arc;
                circle(q, x, y + s, 6.0 * s, [0.02, 0.03, 0.1, 0.56]);
                circle(q, x, y, 4.0 * s, if lit { ACCENT } else { [0.88, 0.91, 1.0, 0.78] });
            }
        }
        for &(i, r) in &l.cards {
            let (x, y) = center(r);
            let hover = self.hovered(r) || self.held(Ui::Card(i));
            let open = self.unlocked(i);
            if hover {
                focus = i;
            }
            let next = current == i && open && !self.cleared(i);
            let begin = q.len();
            let d = if hover || next { 59.0 * s } else { 51.0 * s };
            if next {
                let pulse = if self.settings.reduce_motion { 0.0 } else { (self.time as f32 * 3.5).sin() };
                circle(q, x, y, d + (15.0 + 4.0 * pulse) * s, [1.0, 0.76, 0.22, 0.28]);
            }
            let rim = if open || hover { ACCENT } else { [0.67, 0.73, 0.9, 0.93] };
            circle(q, x, y + 2.0 * s, d + 5.0 * s, [0.02, 0.035, 0.12, 0.87]);
            circle(q, x, y, d, rim);
            let fill = if next {
                ACCENT
            } else if hover {
                CARD_HOVER
            } else if open {
                CARD
            } else {
                LOCKED_CARD
            };
            circle(q, x, y, d - 4.0 * s, fill);
            label(
                q,
                &(i + 1 - first).to_string(),
                x,
                y,
                24.0,
                if next {
                    DARK
                } else if open {
                    TEXT
                } else {
                    MUTED
                },
            );
            let (bx, by) = (x + d * 0.36, y + d * 0.35);
            circle(q, bx, by, 22.0 * s, PANEL);
            if !open {
                padlock(q, bx, by, 14.0 * s, MUTED, PANEL);
            } else if self.record(i).is_some_and(|r| r.all) {
                star(q, bx, by, 15.0 * s, ACCENT);
            } else if self.cleared(i) {
                check_mark(q, bx, by, 17.0 * s, GOOD);
            } else {
                crate::draw::arrow(q, bx + 5.0 * s, by, 1, 10.0 * s, ACCENT);
            }
            if !self.settings.reduce_motion {
                let p = anim::progress(self.time, self.levels_since + STAGGER_SECS * (i - first) as f64, CARD_IN_SECS);
                if p < 1.0 {
                    let k = 0.75 + anim::ease_out_back(p) * 0.25;
                    anim::transform(&mut q[begin..], x, y, k, k, 0.0, 0.0, p);
                }
            }
        }
        for &(u, r) in &l.nav {
            let (x, y) = center(r);
            if u == Ui::Back {
                self.button(q, u, r, "Back", s, false);
            } else if let Ui::World(start) = u {
                if r.w > 48.0 * s {
                    let dir = if start < first { -1 } else { 1 };
                    circle(q, x, y, 49.0 * s, if self.hovered(r) { CARD_HOVER } else { PANEL });
                    crate::draw::arrow(q, x + dir as f32 * 10.0 * s, y, dir, 18.0 * s, ACCENT);
                } else {
                    circle(
                        q,
                        x,
                        y,
                        if start == first { 17.0 * s } else { 12.0 * s },
                        if start == first || self.hovered(r) { ACCENT } else { MUTED },
                    );
                }
            }
        }
        let lv = &self.levels[focus];
        let status = if !self.unlocked(focus) {
            if focus == first {
                format!("Complete {} first", self.levels[first - 1].group)
            } else {
                format!("Clear level {} to unlock", focus - first)
            }
        } else if let Some(record) = self.record(focus).filter(|r| r.cleared) {
            format!("Best {} / {}", record.best, lv.walker_count)
        } else {
            format!("Save {} of {}", lv.quota, lv.walker_count)
        };
        let info = format!("{}    -    {}    -    {cleared}/{total} cleared", lv.name, status);
        let line = ellipsize(f, &info, 18.0 * s, a.w - 64.0 * s);
        let w = f.measure(&line, 18.0 * s) + 40.0 * s;
        q.push(Quad::rounded(Space::Screen, cx - w * 0.5, bottom - 84.0 * s, w, 39.0 * s, 19.0 * s, PANEL));
        label(q, &line, cx, bottom - 64.5 * s, 18.0, TEXT);
    }

    // ---- panels ----

    pub(crate) fn draw_settings(&self, q: &mut Vec<Quad>) {
        let l = self.settings_layout();
        let s = l.s;
        self.fill_screen(q, [0.0, 0.0, 0.0, 0.55 * self.dim_level()]);
        let k0 = q.len();
        self.panel(q, l.panel, s);
        let p = l.panel;
        if let Some(b) = self.bold_font() {
            centered(b, q, "Settings", p.x + p.w * 0.5, p.y + 20.0 * s, 32.0 * s, TEXT);
        }
        for &(u, r) in &l.items {
            if u != Ui::Done
                && let Some(f) = self.font.as_ref()
            {
                let ls = 22.0 * s;
                f.draw(q, u.label(), p.x + 28.0 * s, r.y + (r.h - f.line_height(ls)) * 0.5, ls, TEXT);
            }
            match u {
                Ui::Music | Ui::Effects => {
                    let v = if u == Ui::Music { self.settings.music } else { self.settings.effects }.clamp(0.0, 1.0);
                    let (tx, tw, cy) = Self::slider_track(r, s);
                    let th = 8.0 * s;
                    q.push(Quad::rounded(Space::Screen, tx, cy - th * 0.5, tw, th, th * 0.5, TRACK));
                    let on = if self.settings.muted { MUTED } else { ACCENT };
                    q.push(Quad::rounded(Space::Screen, tx, cy - th * 0.5, tw * v, th, th * 0.5, on));
                    let kd = if self.held(u) || self.grab.is_some_and(|g| g.item == Some(u)) { 34.0 } else { 30.0 } * s;
                    circle(q, tx + tw * v, cy, kd + 4.0 * s, DARK);
                    circle(q, tx + tw * v, cy, kd, if self.hovered(r) { [1.0, 1.0, 1.0, 1.0] } else { TEXT });
                }
                Ui::Mute | Ui::Motion => {
                    let on = if u == Ui::Mute { !self.settings.muted } else { !self.settings.reduce_motion };
                    let pill = Rect::new(r.x, r.y + (r.h - 34.0 * s) * 0.5, 64.0 * s, 34.0 * s);
                    q.push(Quad::rounded(Space::Screen, pill.x, pill.y, pill.w, pill.h, pill.h * 0.5, if on { GOOD } else { TRACK }));
                    let kx = if on { pill.x + pill.w - pill.h * 0.5 } else { pill.x + pill.h * 0.5 };
                    circle(q, kx, pill.y + pill.h * 0.5, pill.h - 6.0 * s, TEXT);
                    if let Some(f) = self.font.as_ref() {
                        let ts = 20.0 * s;
                        let t = match (u, on) {
                            (Ui::Mute, true) => "On",
                            (Ui::Mute, false) => "Muted",
                            (_, true) => "Full",
                            (_, false) => "Reduced",
                        };
                        f.draw(q, t, pill.x + pill.w + 12.0 * s, pill.y + (pill.h - f.line_height(ts)) * 0.5, ts, if on { TEXT } else { MUTED });
                    }
                }
                Ui::Done => self.button(q, u, r, u.label(), s, true),
                _ => {}
            }
        }
        self.pop_in(q, k0, p);
    }

    pub(crate) fn draw_menu(&self, q: &mut Vec<Quad>) {
        let l = self.menu_layout();
        let s = l.s;
        self.fill_screen(q, [0.0, 0.0, 0.0, 0.5 * self.dim_level()]);
        let k0 = q.len();
        self.panel(q, l.panel, s);
        if let Some(b) = self.bold_font() {
            centered(b, q, "Paused", l.panel.x + l.panel.w * 0.5, l.panel.y + 20.0 * s, 32.0 * s, TEXT);
        }
        // on touch the level number lives here, not in the top bar
        if let (true, Some(f)) = (self.menu_head() > 0.0, self.font.as_ref()) {
            let t = format!("Level {} / {} - {}", self.level_index + 1, self.levels.len(), self.level.name);
            centered(f, q, &t, l.panel.x + l.panel.w * 0.5, l.panel.y + 62.0 * s, 16.0 * s, MUTED);
        }
        for &(u, r) in &l.items {
            let label = if u == Ui::Nuke && self.time < self.nuke_armed_until { "Tap again to nuke" } else { u.label() };
            self.button(q, u, r, label, s, u == Ui::Resume);
        }
        self.pop_in(q, k0, l.panel);
    }

    pub(crate) fn draw_intro(&self, q: &mut Vec<Quad>) {
        let Some(&job) = self.intro_queue.first() else { return };
        let l = self.intro_layout();
        let s = l.s;
        let p = l.panel;
        let cx = p.x + p.w * 0.5;
        self.fill_screen(q, [0.0, 0.0, 0.0, 0.55 * self.dim_level()]);
        let k0 = q.len();
        self.panel(q, p, s);
        let (Some(f), Some(b)) = (self.font.as_ref(), self.bold_font()) else { return };
        centered(f, q, "New job", cx, p.y + 18.0 * s, 18.0 * s, MUTED);
        let box_s = 92.0 * s;
        let (ix, iy) = (cx - box_s * 0.5, p.y + 44.0 * s);
        match self.sprites.as_ref().and_then(|sp| sp.icons.get(job_icon(job))) {
            Some(fr) => {
                let k = box_s / fr.w.max(fr.h);
                let (w, h) = (fr.w * k, fr.h * k);
                q.push(Quad::sprite(Space::Screen, ix + (box_s - w) * 0.5, iy + (box_s - h) * 0.5, w, h, fr.page, fr.uv, [1.0; 4]));
            }
            None => q.push(Quad::rounded(Space::Screen, ix + 20.0 * s, iy + 20.0 * s, 52.0 * s, 52.0 * s, 12.0 * s, [0.95, 0.6, 0.25, 1.0])),
        }
        let mut y = iy + box_s + 8.0 * s;
        centered(b, q, job.name(), cx, y, 32.0 * s, ACCENT);
        y += 46.0 * s;
        let ds = 20.0 * s;
        for line in wrap(f, job_description(job), ds, p.w - 56.0 * s) {
            centered(f, q, &line, cx, y, ds, TEXT);
            y += ds * 1.3;
        }
        let more = self.intro_queue.len() - 1;
        let action = if self.touch_ui { "Tap to continue" } else { "Click or press a key" };
        let prompt = if more > 0 { format!("{action} ({more} more)") } else { action.to_string() };
        centered(f, q, &prompt, cx, p.y + p.h - 34.0 * s, 16.0 * s, MUTED);
        self.pop_in(q, k0, p);
    }

    // ---- playing screen extras ----

    pub(crate) fn draw_hud_buttons(&self, q: &mut Vec<Quad>) {
        let s = self.play_scale();
        for (u, r) in self.hud_buttons() {
            let r = if self.held(u) { r.grow(-3.0 * s) } else { r };
            let active = u == Ui::Hint && self.hint_open;
            let fill = if self.hovered(r) { CARD_HOVER } else { PANEL };
            q.push(Quad::rounded(Space::Screen, r.x, r.y, r.w, r.h, r.w * 0.5, fill));
            let (cx, cy) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
            match u {
                Ui::Menu => {
                    let (bw, bh) = (r.w * 0.44, r.w * 0.075);
                    for k in [-1.0, 0.0, 1.0] {
                        let y = cy + k * r.w * 0.16 - bh * 0.5;
                        q.push(Quad::rounded(Space::Screen, cx - bw * 0.5, y, bw, bh, bh * 0.5, TEXT));
                    }
                }
                Ui::Fit => {
                    // four corner brackets: the whole level, or the close view when it shows
                    let whole = self.view_zoom() <= 1.01;
                    let (hw, t, l) = (r.w * (if whole { 0.2 } else { 0.24 }), r.w * 0.07, r.w * 0.13);
                    for (dx, dy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                        let (x, y) = (cx + dx * hw, cy + dy * hw);
                        let hx = if dx < 0.0 { x } else { x - l };
                        let vy = if dy < 0.0 { y } else { y - l };
                        q.push(Quad::rounded(Space::Screen, hx, y - t * 0.5, l, t, t * 0.5, TEXT));
                        q.push(Quad::rounded(Space::Screen, x - t * 0.5, vy, t, l, t * 0.5, TEXT));
                    }
                }
                _ => {
                    if let Some(b) = self.bold_font() {
                        let ts = r.h * 0.56;
                        centered(b, q, "?", cx, cy - b.line_height(ts) * 0.5, ts, if active { ACCENT } else { TEXT });
                    }
                }
            }
        }
    }

    pub(crate) fn draw_result(&self, q: &mut Vec<Quad>) {
        let Some(l) = self.result_layout() else { return };
        let (Some(f), Some(b)) = (self.font.as_ref(), self.bold_font()) else { return };
        let s = l.s;
        let p = l.panel;
        let cx = p.x + p.w * 0.5;
        let outcome = self.shown_outcome();
        let won = outcome == Outcome::Won;
        let ending = won && self.level_index + 1 >= self.levels.len();
        let t = self.result_t();
        let now = self.time as f32;
        let (title, col) = self.result_title();
        let (saved, total, quota) = (self.world.saved, self.level.walker_count, self.level.quota);

        // a loss greys the world out first; the last level gets a full ending card
        if !won {
            let a = anim::ease_out_cubic(t / 0.4);
            self.fill_screen(q, [0.06, 0.06, 0.09, 0.35 * a]);
        }
        if ending {
            let a = anim::ease_out_cubic((t - 0.3) / 0.6);
            self.fill_screen(q, [BACKDROP[0], BACKDROP[1], BACKDROP[2], 0.9 * a]);
            let full = self.screen_rect();
            for i in 0..90 {
                let tw = 0.5 + 0.5 * (now * (0.6 + hash(i, 3) * 1.6) + hash(i, 4) * 6.3).sin();
                circle(q, hash(i, 1) * full.w, hash(i, 2) * full.h, (1.5 + hash(i, 5) * 2.5) * s, [1.0, 0.97, 0.85, (0.2 + 0.6 * tw) * a]);
            }
            // a parade of Stellars along the bottom edge
            let k = 3.0 * s;
            let span = full.w + 200.0 * s;
            for i in 0..8 {
                let x = (now * 60.0 * s + i as f32 * span / 8.0) % span - 100.0 * s;
                let k0 = q.len();
                self.anim_screen(q, "walk", (now * sim::TICK_RATE as f32) as u32 + i * 7, x, full.h - 14.0 * s, k, false);
                anim::fade(&mut q[k0..], a);
            }
        }
        if t < RESULT_PANEL_AT {
            return;
        }
        let k0 = q.len();
        self.panel(q, p, s);
        let mut y = p.y + 22.0 * s;
        centered(b, q, title, cx, y, 40.0 * s, col);
        y += 54.0 * s;

        // saved count-up
        let n = self.count_at(t).floor() as u32;
        let line = if ending {
            let stars = (0..self.levels.len()).filter(|&i| self.record(i).is_some_and(|r| r.all)).count();
            format!("Every level complete - stars {stars} / {}", self.levels.len())
        } else if won {
            format!("Saved {n} of {total} - needed {quota}")
        } else {
            format!("Saved {n} of {total} - need {quota}")
        };
        centered(f, q, &line, cx, y, 22.0 * s, TEXT);
        y += 38.0 * s;

        // quota bar: progress, a notch at the quota, a star over the star target
        let (bw, bh) = (260.0 * s, 10.0 * s);
        let bx = cx - bw * 0.5;
        let frac = |v: f32| (v / total.max(1) as f32).clamp(0.0, 1.0);
        if ending {
            // the ending shows a big star for the stars collected in place of the bar
            let pp = anim::pop((t - RESULT_COUNT_AT) / 0.4, 1.3, 0.5);
            let ks = q.len();
            star(q, cx, y + 40.0 * s, 72.0 * s, ACCENT);
            anim::transform(&mut q[ks..], cx, y + 40.0 * s, pp, pp, 0.0, 0.0, pp.min(1.0));
        }
        let bar_q = q.len();
        q.push(Quad::rounded(Space::Screen, bx, y, bw, bh, bh * 0.5, TRACK));
        let fill = if n >= quota { GOOD } else if won { ACCENT } else { BAD };
        let fw = bw * frac(self.count_at(t));
        if fw > 0.5 {
            q.push(Quad::rounded(Space::Screen, bx, y, fw.max(bh), bh, bh * 0.5, fill));
        }
        let flash = 1.0 - ((t - self.count_time(quota)) / 0.3).clamp(0.0, 1.0);
        if won && t >= self.count_time(quota) && flash > 0.0 {
            let g = Rect::new(bx, y, bw, bh).grow(4.0 * s * flash);
            q.push(Quad::rounded(Space::Screen, g.x, g.y, g.w, g.h, g.h * 0.5, [1.0, 1.0, 1.0, 0.5 * flash]));
        }
        let qx = bx + bw * frac(quota as f32);
        q.push(Quad::rounded(Space::Screen, qx - 1.5 * s, y - 4.0 * s, 3.0 * s, bh + 8.0 * s, 1.5 * s, TEXT));
        let sx = bx + bw * frac(self.star_target as f32);
        let star_lit = self.star_earned_now() && t >= self.count_time(self.star_target);
        star(q, sx, y + bh + 9.0 * s, 13.0 * s, if star_lit { ACCENT } else { [0.45, 0.47, 0.60, 1.0] });
        if ending {
            q.truncate(bar_q);
        }
        y += 30.0 * s;

        // best, or a new best that pops in when the count ends
        let count_end = RESULT_COUNT_AT + self.count_secs();
        if saved > self.result_best_before && saved > 0 && !ending {
            let pp = anim::pop((t - count_end) / 0.3, 1.25, 0.5);
            if pp > 0.0 {
                let kb = q.len();
                centered(b, q, "New best!", cx, y, 18.0 * s, ACCENT);
                anim::transform(&mut q[kb..], cx, y + 9.0 * s, pp, pp, 0.0, 0.0, pp.min(1.0));
            }
        } else if !ending {
            let best = self.record(self.level_index).map_or(0, |r| r.best);
            centered(f, q, &format!("Best {best} of {total}"), cx, y, 18.0 * s, MUTED);
        }
        y += 28.0 * s;

        // the star: grey until the count reaches the target, then it pops with a burst
        if !ending {
            let earned = self.star_earned_now();
            let goal = if earned { "Star earned!".to_string() } else { format!("Star: save {} of {total}", self.star_target) };
            let gs = 20.0 * s;
            let ss = 44.0 * s;
            let gw = ss + 12.0 * s + f.measure(&goal, gs);
            let (scx, scy) = (cx - gw * 0.5 + ss * 0.5, y + ss * 0.5);
            let t_star = self.count_time(self.star_target);
            if earned && t >= t_star {
                let st = (t - t_star) / 0.35;
                let sc = anim::pop(st, 1.4, 0.55);
                // eight sparks fly out and fade
                let bt = ((t - t_star) / 0.6).clamp(0.0, 1.0);
                if bt < 1.0 {
                    for i in 0..8 {
                        let ang = i as f32 * std::f32::consts::TAU / 8.0 + 0.3;
                        let r = ss * (0.4 + 0.9 * anim::ease_out_cubic(bt));
                        let d = 7.0 * s * (1.0 - bt);
                        circle(q, scx + ang.cos() * r, scy + ang.sin() * r, d, [1.0, 0.92, 0.5, 1.0 - bt]);
                    }
                }
                let ks = q.len();
                star(q, scx, scy, ss, ACCENT);
                anim::transform(&mut q[ks..], scx, scy, sc, sc, 0.0, 0.0, 1.0);
                f.draw(q, &goal, scx + ss * 0.5 + 12.0 * s, scy - gs * 0.62, gs, ACCENT);
            } else {
                star(q, scx, scy, ss, [0.30, 0.32, 0.44, 1.0]);
                let shown = if earned { format!("Star: save {} of {total}", self.star_target) } else { goal };
                f.draw(q, &shown, scx + ss * 0.5 + 12.0 * s, scy - gs * 0.62, gs, MUTED);
            }
        }

        // buttons fade in last; the primary one breathes
        let ba = anim::ease_out_cubic((t - self.buttons_at()) / 0.2);
        if ba > 0.0 {
            for &(u, r) in &l.items {
                let primary = matches!((u, outcome), (Ui::Next, _) | (Ui::Retry, Outcome::Lost)) || (ending && u == Ui::Levels);
                let label = if ending && u == Ui::Levels { "Replay for stars" }
                    else if u == Ui::Next && self.levels[self.level_index+1].group != self.level.group { "Next world" }
                    else { u.label() };
                let kb = q.len();
                self.button(q, u, r, label, s, primary);
                let pulse = if primary { 1.0 + 0.02 * (1.0 - (now * std::f32::consts::TAU).cos()) } else { 1.0 };
                anim::transform(&mut q[kb..], r.x + r.w * 0.5, r.y + r.h * 0.5, pulse, pulse, 0.0, 0.0, ba);
            }
        }

        // the whole panel slides up, scales and fades in
        let pi = (t - RESULT_PANEL_AT) / RESULT_PANEL_SECS;
        if pi < 1.0 {
            let sc = anim::lerp(0.92, 1.0, anim::ease_out_back(pi));
            let dy = 24.0 * s * (1.0 - anim::ease_out_cubic(pi));
            anim::transform(&mut q[k0..], cx, p.y + p.h * 0.5, sc, sc, 0.0, dy, anim::ease_out_cubic(pi));
        }
    }

    /// Use the same compact preflight banner on touch and desktop. The overview
    /// reserves this strip so no entrance, gate or path is hidden behind it.
    pub(crate) fn draw_ready(&self, q: &mut Vec<Quad>) {
        if !self.ready || self.overlay.is_some() {
            return;
        }
        let (Some(f), Some(b)) = (self.font.as_ref(), self.bold_font()) else { return };
        let hud = self.hud();
        let s = hud.banner_scale();
        let w = (hud.view.w - 20.0 * s).min(710.0 * s);
        let p = Rect::new(hud.view.x + (hud.view.w - w) * 0.5, hud.view.y + 3.0 * s, w, 66.0 * s);
        let tip = self.pause_tip_due().then_some("Tip: you can give jobs while the game is paused");
        let hint = tip.unwrap_or(self.level.hint.as_str());
        let goal = format!("Save {} of {}", self.level.quota, self.level.walker_count);
        let prompt = if self.touch_ui { "Tap to start" } else { "Click to start" };
        let id = format!("{}. {}", self.level_index + 1 - self.map_first, self.level.name);
        let name = ellipsize(b, &id, 17.0 * s, w * 0.34);
        let cx = p.x + p.w * 0.5;
        let row = p.y + 8.0 * s;
        self.panel(q, p, s);
        b.draw(q, &name, p.x + 15.0 * s, row, 17.0 * s, TEXT);
        centered(b, q, &goal, cx, row, 17.0 * s, GOOD);
        b.draw(q, prompt, p.x + p.w - 15.0 * s - b.measure(prompt, 17.0 * s), row, 17.0 * s, ACCENT);
        let lines = wrap(f, hint, 13.0 * s, w - 26.0 * s);
        let top = p.y + if lines.len() > 1 { 30.0 * s } else { 36.0 * s };
        for (i, line) in lines.iter().take(2).enumerate() {
            centered(f, q, line, cx, top + i as f32 * 15.0 * s, 13.0 * s, TEXT);
        }
    }
}
