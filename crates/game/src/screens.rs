//! Drawing of the title screen, level select, menus, panels, result banner and ready prompt.

use render::{Quad, Space};
use sim::{Outcome, walker};

use crate::draw::{job_description, job_icon};
use crate::sprites::push_frame;
use crate::text::Font;
use crate::ui::*;
use crate::Game;

const BACKDROP: [f32; 4] = [0.05, 0.06, 0.11, 1.0];
const TRACK: [f32; 4] = [0.25, 0.27, 0.38, 1.0];
const LOCKED_CARD: [f32; 4] = [0.11, 0.12, 0.18, 1.0];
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
    fn button(&self, q: &mut Vec<Quad>, u: Ui, r: Rect, label: &str, s: f32, primary: bool) {
        let hover = self.hovered(r);
        let r = if self.held(u) { r.grow(-2.0 * s) } else { r };
        let fill = match (primary, hover) {
            (true, false) => ACCENT,
            (true, true) => [1.0, 0.87, 0.48, 1.0],
            (false, false) => CARD,
            (false, true) => CARD_HOVER,
        };
        q.push(Quad::rounded(Space::Screen, r.x, r.y, r.w, r.h, (r.h * 0.3).min(16.0 * s), fill));
        if let Some(f) = self.bold_font() {
            let ts = (r.h * 0.42).min(24.0 * s);
            let ty = r.y + (r.h - f.line_height(ts)) * 0.5;
            centered(f, q, label, r.x + r.w * 0.5, ty, ts, if primary { DARK } else { TEXT });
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

        // night sky in bands, darker at the top
        let bands = 14;
        for k in 0..bands {
            let f = k as f32 / (bands - 1) as f32;
            let c = [0.03 + 0.09 * f, 0.04 + 0.06 * f, 0.10 + 0.13 * f, 1.0];
            let y = l.ground_y * k as f32 / bands as f32;
            q.push(Quad::new(Space::Screen, 0.0, y, full.w, l.ground_y / bands as f32 + 1.0, c));
        }
        for i in 0..80 {
            let x = hash(i, 1) * full.w;
            let y = hash(i, 2) * l.ground_y * 0.92;
            let tw = 0.5 + 0.5 * (t * (0.6 + hash(i, 3) * 1.6) + hash(i, 4) * 6.3).sin();
            let d = (1.5 + hash(i, 5) * 2.5) * s;
            circle(q, x, y, d, [1.0, 0.97, 0.85, 0.2 + 0.6 * tw]);
        }
        // ground
        q.push(Quad::new(Space::Screen, 0.0, l.ground_y, full.w, full.h - l.ground_y, [0.16, 0.13, 0.24, 1.0]));
        q.push(Quad::new(Space::Screen, 0.0, l.ground_y, full.w, 5.0 * s, [0.38, 0.32, 0.56, 1.0]));

        // portal, gate and a few walkers strolling from one to the other
        // walker height on screen: smaller when the buttons leave little room above the ground
        let buttons_bottom = l.buttons.first().map_or(a.y, |(_, r)| r.y + r.h);
        let wpx = ((l.ground_y - buttons_bottom) / 3.4).clamp(28.0 * s, 58.0 * s);
        let k = wpx / walker::HEIGHT as f32;
        let portal_x = a.x + a.w * 0.11;
        let drop = 2.0 * wpx;
        let spawn_y = l.ground_y - drop;
        let gate_x = a.x + a.w * 0.91;
        let ticks = |secs: f32| (secs.max(0.0) * sim::TICK_RATE as f32) as u32;
        if !self.anim_screen(q, "entry_portal", ticks(t), portal_x, spawn_y - walker::HEIGHT as f32 * 0.5 * k, k, false) {
            circle(q, portal_x, spawn_y - wpx * 0.5, wpx * 1.2, [0.5, 0.5, 0.9, 0.8]);
        }
        if !self.anim_screen(q, "exit_gate", ticks(t), gate_x, l.ground_y, k, false) {
            q.push(Quad::rounded(Space::Screen, gate_x - wpx * 0.6, l.ground_y - wpx * 1.6, wpx * 1.2, wpx * 1.6, wpx * 0.5, [0.95, 0.85, 0.3, 0.7]));
        }
        let (fall_t, exit_t, speed) = (0.7, 1.2, 0.95 * wpx);
        let walk_t = (gate_x - portal_x) / speed;
        let period = fall_t + walk_t + exit_t + 0.6;
        let n = 6;
        for i in 0..n {
            let lt = (t + i as f32 * period / n as f32) % period;
            let (id, x, y, ticks_in) = if lt < fall_t {
                let f = lt / fall_t;
                ("fall", portal_x, spawn_y + drop * f * f, lt)
            } else if lt < fall_t + walk_t {
                ("walk", portal_x + (lt - fall_t) * speed, l.ground_y, lt - fall_t)
            } else {
                let e = lt - fall_t - walk_t;
                let done = self.sprites.as_ref().and_then(|sp| sp.anim("exit").map(|a| a.finished_at(ticks(e), sp.tick_rate)));
                if done.unwrap_or(e > exit_t) || e > exit_t {
                    continue;
                }
                ("exit", gate_x, l.ground_y, e)
            };
            if !self.anim_screen(q, id, ticks(ticks_in), x, y, k, false) {
                q.push(Quad::rounded(Space::Screen, x - wpx * 0.2, y - wpx, wpx * 0.4, wpx, wpx * 0.15, [0.35, 0.85, 0.95, 1.0]));
            }
        }

        // name and buttons
        if let Some(b) = self.bold_font() {
            let name = "Stellings";
            let bob = (t * 1.6).sin() * 3.0 * s;
            b.draw_shadowed(q, name, a.x + (a.w - b.measure(name, l.title_size)) * 0.5, l.title_y + bob, l.title_size, ACCENT);
        }
        if let Some(f) = self.font.as_ref() {
            let sub = "Get the walkers home";
            centered(f, q, sub, a.x + a.w * 0.5, l.title_y + l.title_size * 1.2, 22.0 * s, MUTED);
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
        let full = self.screen_rect();
        let a = self.safe_rect();
        self.fill_screen(q, BACKDROP);
        let font = self.font.as_ref();
        let bold = self.bold_font();

        for (i, &r) in l.cards.iter().enumerate() {
            if r.y > full.h || r.y + r.h < l.header_bottom {
                continue;
            }
            let open = self.unlocked(i);
            let cleared = self.cleared(i);
            let lv = &self.levels[i];
            if i == self.level_index {
                let g = r.grow(3.0 * s);
                q.push(Quad::rounded(Space::Screen, g.x, g.y, g.w, g.h, 17.0 * s, [ACCENT[0], ACCENT[1], ACCENT[2], 0.8]));
            }
            let held = self.held(Ui::Card(i));
            let r = if held { r.grow(-2.0 * s) } else { r };
            let fill = if !open { LOCKED_CARD } else if self.hovered(r) { CARD_HOVER } else { CARD };
            q.push(Quad::rounded(Space::Screen, r.x, r.y, r.w, r.h, 14.0 * s, fill));
            let (tc, mc) = if open { (TEXT, MUTED) } else { (MUTED, [0.42, 0.45, 0.55, 1.0]) };
            if let Some(b) = bold {
                b.draw(q, &(i + 1).to_string(), r.x + 14.0 * s, r.y + 8.0 * s, 34.0 * s, if open { ACCENT } else { mc });
            }
            if let Some(f) = font {
                let name = ellipsize(f, &lv.name, 18.0 * s, r.w - 28.0 * s);
                f.draw(q, &name, r.x + 14.0 * s, r.y + r.h - 52.0 * s, 18.0 * s, tc);
                let best = self.record(i).map_or(0, |rec| rec.best);
                let (status, col) = if !open {
                    ("Locked".to_string(), mc)
                } else if best > 0 {
                    (format!("Best {best} / {}", lv.walker_count), if cleared { GOOD } else { MUTED })
                } else {
                    (format!("Save {} of {}", lv.quota, lv.walker_count), MUTED)
                };
                f.draw(q, &status, r.x + 14.0 * s, r.y + r.h - 28.0 * s, 15.0 * s, col);
            }
            let (bx, by) = (r.x + r.w - 26.0 * s, r.y + 26.0 * s);
            if cleared {
                circle(q, bx, by, 32.0 * s, GOOD);
                check_mark(q, bx, by + 1.0 * s, 26.0 * s, DARK);
            } else if !open {
                padlock(q, bx, by, 26.0 * s, mc, fill);
            }
        }

        // header drawn over the cards that scroll under it
        q.push(Quad::new(Space::Screen, 0.0, 0.0, full.w, l.header_bottom, BACKDROP));
        q.push(Quad::new(Space::Screen, 0.0, l.header_bottom - 1.0 * s, full.w, 1.0 * s, RIM));
        self.button(q, Ui::Back, l.back, Ui::Back.label(), s, false);
        if let Some(b) = bold {
            let t = "Choose a level";
            let ts = 30.0 * s;
            centered(b, q, t, a.x + a.w * 0.5, l.back.y + (l.back.h - b.line_height(ts)) * 0.5, ts, TEXT);
        }
        if let Some(f) = font {
            let n = (0..self.levels.len()).filter(|&i| self.cleared(i)).count();
            let t = format!("{n} / {} cleared", self.levels.len());
            let ts = 18.0 * s;
            if a.w > 640.0 * s {
                f.draw(q, &t, a.x + a.w - 16.0 * s - f.measure(&t, ts), l.back.y + (l.back.h - f.line_height(ts)) * 0.5, ts, MUTED);
            }
        }
        // scroll bar
        if l.max_scroll > 0.0 {
            let view_h = a.y + a.h - l.header_bottom;
            let content = view_h + l.max_scroll;
            let h = (view_h * view_h / content).max(30.0 * s);
            let y = l.header_bottom + (view_h - h) * (self.levels_scroll.clamp(0.0, l.max_scroll) / l.max_scroll);
            q.push(Quad::rounded(Space::Screen, a.x + a.w - 8.0 * s, y, 5.0 * s, h, 2.5 * s, [1.0, 1.0, 1.0, 0.25]));
        }
    }

    // ---- panels ----

    pub(crate) fn draw_settings(&self, q: &mut Vec<Quad>) {
        let l = self.settings_layout();
        let s = l.s;
        self.fill_screen(q, [0.0, 0.0, 0.0, 0.55]);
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
                Ui::Mute => {
                    let on = !self.settings.muted;
                    let pill = Rect::new(r.x, r.y + (r.h - 34.0 * s) * 0.5, 64.0 * s, 34.0 * s);
                    q.push(Quad::rounded(Space::Screen, pill.x, pill.y, pill.w, pill.h, pill.h * 0.5, if on { GOOD } else { TRACK }));
                    let kx = if on { pill.x + pill.w - pill.h * 0.5 } else { pill.x + pill.h * 0.5 };
                    circle(q, kx, pill.y + pill.h * 0.5, pill.h - 6.0 * s, TEXT);
                    if let Some(f) = self.font.as_ref() {
                        let ts = 20.0 * s;
                        let t = if on { "On" } else { "Muted" };
                        f.draw(q, t, pill.x + pill.w + 12.0 * s, pill.y + (pill.h - f.line_height(ts)) * 0.5, ts, if on { TEXT } else { MUTED });
                    }
                }
                Ui::Done => self.button(q, u, r, u.label(), s, true),
                _ => {}
            }
        }
    }

    pub(crate) fn draw_menu(&self, q: &mut Vec<Quad>) {
        let l = self.menu_layout();
        let s = l.s;
        self.fill_screen(q, [0.0, 0.0, 0.0, 0.5]);
        self.panel(q, l.panel, s);
        if let Some(b) = self.bold_font() {
            centered(b, q, "Paused", l.panel.x + l.panel.w * 0.5, l.panel.y + 20.0 * s, 32.0 * s, TEXT);
        }
        for &(u, r) in &l.items {
            self.button(q, u, r, u.label(), s, u == Ui::Resume);
        }
    }

    pub(crate) fn draw_intro(&self, q: &mut Vec<Quad>) {
        let Some(&job) = self.intro_queue.first() else { return };
        let l = self.intro_layout();
        let s = l.s;
        let p = l.panel;
        let cx = p.x + p.w * 0.5;
        self.fill_screen(q, [0.0, 0.0, 0.0, 0.55]);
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
        let prompt = if more > 0 { format!("Tap to continue ({more} more)") } else { "Tap to continue".to_string() };
        centered(f, q, &prompt, cx, p.y + p.h - 34.0 * s, 16.0 * s, MUTED);
    }

    // ---- playing screen extras ----

    pub(crate) fn draw_hud_buttons(&self, q: &mut Vec<Quad>) {
        let (s, _) = self.layout();
        for (u, r) in self.hud_buttons() {
            let r = if self.held(u) { r.grow(-2.0 * s) } else { r };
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
        let outcome = self.world.outcome();
        let (title, col) = self.result_title();
        self.panel(q, p, s);
        let mut y = p.y + 22.0 * s;
        centered(b, q, title, cx, y, 40.0 * s, col);
        y += 52.0 * s;
        let line = format!("Saved {} of {}, needed {}", self.world.saved, self.level.walker_count, self.level.quota);
        centered(f, q, &line, cx, y, 22.0 * s, TEXT);
        y += 28.0 * s;
        let best = self.record(self.level_index).map_or(0, |r| r.best);
        centered(f, q, &format!("Best {best} of {}", self.level.walker_count), cx, y, 18.0 * s, MUTED);
        for &(u, r) in &l.items {
            let primary = matches!((u, outcome), (Ui::Next, _) | (Ui::Retry, Outcome::Lost));
            self.button(q, u, r, u.label(), s, primary);
        }
    }

    pub(crate) fn draw_ready(&self, q: &mut Vec<Quad>) {
        if !self.ready || self.overlay.is_some() {
            return;
        }
        let (Some(f), Some(b)) = (self.font.as_ref(), self.bold_font()) else { return };
        let (s, _) = self.layout();
        let sw = self.renderer.size().0 as f32;
        let it = self.insets[1];
        let prompt = if self.touch_ui { "Tap to start" } else { "Click or press a key to start" };
        let goal = format!("Save {} of {} walkers", self.level.quota, self.level.walker_count);
        let tip = self.pause_tip_due().then_some("Tip: you can give jobs while the game is paused");
        let (ns, gs, ps, tss) = (32.0 * s, 20.0 * s, 22.0 * s, 17.0 * s);
        let mut w = b.measure(&self.level.name, ns).max(f.measure(&goal, gs)).max(f.measure(prompt, ps));
        if let Some(t) = tip {
            w = w.max(f.measure(t, tss));
        }
        let w = w + 56.0 * s;
        let h = (22.0 + 20.0 + 6.0 + 40.0 + 30.0 + 36.0 + 20.0) * s + if tip.is_some() { 28.0 * s } else { 0.0 };
        let top = it + 64.0 * s;
        let y0 = top + ((self.bar_top() - top - h) * 0.55).max(0.0);
        let p = Rect::new((sw - w) * 0.5, y0, w, h);
        self.panel(q, p, s);
        let cx = p.x + p.w * 0.5;
        let mut y = p.y + 20.0 * s;
        centered(f, q, &format!("Level {}", self.level_index + 1), cx, y, 18.0 * s, MUTED);
        y += 24.0 * s;
        centered(b, q, &self.level.name, cx, y, ns, TEXT);
        y += 44.0 * s;
        centered(f, q, &goal, cx, y, gs, TEXT);
        y += 34.0 * s;
        let pulse = 0.75 + 0.25 * (self.time as f32 * 3.0).sin();
        centered(b, q, prompt, cx, y, ps, [ACCENT[0], ACCENT[1], ACCENT[2], pulse]);
        if let Some(t) = tip {
            y += 36.0 * s;
            centered(f, q, t, cx, y, tss, GOOD);
        }
    }
}
