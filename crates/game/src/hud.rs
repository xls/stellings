//! Pure layout of the playing screen and pure walker picking. No renderer, so tests run without a GPU.
//! All sizes are physical pixels; `s` is physical pixels per logical (CSS) pixel.

use sim::{Job, walker};

use crate::ui::{Ctrl, GAP, HUD_BTN, MARGIN, Rect, Ui};

// Mouse layout: a tall bar with labelled cards and controls.
pub(crate) const BAR_H: f32 = 108.0;
pub(crate) const SLOT_W: f32 = 78.0;
pub(crate) const SLOT_H: f32 = 88.0;
pub(crate) const CTRL_W: f32 = 70.0;
// Touch layout: a bar sized to its job cards, controls in a round cluster at the top right.
pub(crate) const T_BAR_H: f32 = 72.0;
pub(crate) const T_SLOT_W: f32 = 60.0;
pub(crate) const T_SLOT_H: f32 = 60.0;
pub(crate) const T_MARGIN: f32 = 6.0;
pub(crate) const T_GAP: f32 = 6.0;
/// Smallest touch target, logical pixels.
pub(crate) const MIN_TOUCH: f32 = 44.0;
/// Width of the progress bar in the goal pill on touch, logical pixels.
pub(crate) const GOAL_BAR_W: f32 = 70.0;
/// Smallest walker height at the default zoom, logical pixels.
pub(crate) const MIN_WALKER_TOUCH: f32 = 34.0;
pub(crate) const MIN_WALKER_MOUSE: f32 = 30.0;
/// Most zoom in, as a multiple of the zoom that shows the whole level.
pub(crate) const MAX_VIEW_ZOOM: f32 = 6.0;

/// Screen size, safe area insets (left, top, right, bottom), interface scale and input kind.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Scr {
    pub w: f32,
    pub h: f32,
    pub insets: [f32; 4],
    pub scale: f32,
    pub touch: bool,
}

impl Scr {
    pub(crate) fn safe(&self) -> Rect {
        let [l, t, r, b] = self.insets;
        Rect::new(l, t, (self.w - l - r).max(1.0), (self.h - t - b).max(1.0))
    }
}

/// Every fixed rectangle of the playing screen.
#[derive(Clone, Debug)]
pub(crate) struct Hud {
    pub s: f32,
    pub touch: bool,
    /// Top of the bottom band. The playfield ends here.
    pub band_top: f32,
    /// Bar panel behind the job cards.
    pub bar: Rect,
    /// Job cards by job index, only for jobs the level has.
    pub cards: Vec<(usize, Rect)>,
    /// Pause, speed, nuke and restart. In the bar with a mouse, round at the top right on touch.
    pub ctrls: Vec<(Ctrl, Rect)>,
    /// Menu button, the hint button when the level has a hint, then the whole-level button.
    pub buttons: Vec<(Ui, Rect)>,
    /// Row left of the round buttons for the stat chips.
    pub chip_row: Rect,
    /// Playfield rectangle inside the safe area, for panels and labels over the level.
    pub view: Rect,
    /// Playfield rectangle the camera fits the level into: on touch it runs to the screen sides,
    /// under the notch, so the level has no hard edge at the safe area.
    pub world: Rect,
}

impl Hud {
    /// Chip height in the top row.
    pub(crate) fn chip_h(&self) -> f32 {
        (if self.touch { 38.0 } else { 34.0 }) * self.s
    }

    /// Chip font size.
    pub(crate) fn chip_font(&self) -> f32 {
        (if self.touch { 15.0 } else { 18.0 }) * self.s
    }

    /// Places chips of the given widths left to right in the chip row. Chips that do not fit are left out.
    pub(crate) fn place_chips(&self, widths: &[f32]) -> Vec<Rect> {
        let r = self.chip_row;
        let h = self.chip_h();
        let y = r.y + (r.h - h) * 0.5;
        let mut x = r.x;
        let mut out = Vec::new();
        for &w in widths {
            if x + w > r.x + r.w {
                break;
            }
            out.push(Rect::new(x, y, w, h));
            x += w + GAP * self.s;
        }
        out
    }

    /// Hint panel for text of the given size, at the top of the playfield.
    pub(crate) fn hint_rect(&self, text_w: f32, text_h: f32) -> Rect {
        let pad = 12.0 * self.s;
        let w = (text_w + 2.0 * pad).min(self.view.w - 2.0 * MARGIN * self.s);
        Rect::new(self.view.x + (self.view.w - w) * 0.5, self.view.y + 4.0 * self.s, w, text_h + 10.0 * self.s)
    }

    /// Widest text line the hint may use.
    pub(crate) fn hint_max_w(&self) -> f32 {
        (self.view.w - 2.0 * MARGIN * self.s - 24.0 * self.s).min(760.0 * self.s)
    }

    /// Finish button above the bar.
    pub(crate) fn finish_rect(&self) -> Rect {
        let s = self.s;
        let (w, h) = if self.touch { (190.0 * s, 48.0 * s) } else { (230.0 * s, 56.0 * s) };
        Rect::new(self.view.x + (self.view.w - w) * 0.5, self.band_top - h - 10.0 * s, w, h)
    }

    pub(crate) fn banner_scale(&self) -> f32 {
        self.s.min(self.view.w / 520.0).min(self.view.h / 240.0)
    }

    pub(crate) fn overview(&self, intro: f32) -> Rect {
        let dy = 74.0 * self.banner_scale() * (1.0 - intro);
        Rect::new(self.world.x, self.world.y+dy, self.world.w, self.world.h-dy)
    }

    /// Keep the complete route between the two HUD bands, including on ultrawide screens.
    pub(crate) fn fit_zoom(&self, ww: f32, wh: f32) -> f32 {
        self.world.fit_zoom(ww, wh)
    }

    /// Zoom at the start of a level: the whole level, or closer when walkers would be too small to tap.
    pub(crate) fn default_zoom(&self, ww: f32, wh: f32) -> f32 {
        let min_px = if self.touch { MIN_WALKER_TOUCH } else { MIN_WALKER_MOUSE };
        self.fit_zoom(ww, wh).max(min_px * self.s / walker::HEIGHT as f32)
    }
}

/// Lays out the playing screen. `stocked` lists the job indices the level hands out.
pub(crate) fn hud_layout(scr: &Scr, stocked: &[usize], has_hint: bool) -> Hud {
    if scr.touch { touch_layout(scr, stocked, has_hint) } else { mouse_layout(scr, stocked, has_hint) }
}

fn mouse_layout(scr: &Scr, stocked: &[usize], has_hint: bool) -> Hud {
    let a = scr.safe();
    let n = stocked.len() as f32;
    let full = 2.0 * MARGIN + GAP + n * (SLOT_W + GAP) + GAP + 4.0 * (CTRL_W + GAP);
    let s = scr.scale.min(a.w / full).max(0.2);
    let band_h = BAR_H * s;
    let band_top = a.y + a.h - band_h;
    let bar = Rect::new(a.x + MARGIN * s, band_top + MARGIN * s, a.w - 2.0 * MARGIN * s, band_h - 2.0 * MARGIN * s);
    let jobs_y = bar.y + (bar.h - SLOT_H * s) * 0.5;
    let cards = stocked
        .iter()
        .enumerate()
        .map(|(k, &i)| (i, Rect::new(bar.x + GAP * s + k as f32 * (SLOT_W + GAP) * s, jobs_y, SLOT_W * s, SLOT_H * s)))
        .collect();
    let right = bar.x + bar.w - GAP * s;
    let ctrls = [Ctrl::Pause, Ctrl::Speed, Ctrl::Nuke, Ctrl::Restart]
        .into_iter()
        .rev()
        .enumerate()
        .map(|(k, c)| (c, Rect::new(right - (k as f32 + 1.0) * (CTRL_W + GAP) * s + GAP * s, jobs_y, CTRL_W * s, SLOT_H * s)))
        .rev()
        .collect();
    let b = HUD_BTN * s;
    let top = a.y + MARGIN * s;
    let mut x = a.x + a.w - MARGIN * s - b;
    let mut buttons = vec![(Ui::Menu, Rect::new(x, top, b, b))];
    if has_hint {
        x -= GAP * s + b;
        buttons.push((Ui::Hint, Rect::new(x, top, b, b)));
    }
    x -= GAP * s + b;
    buttons.push((Ui::Fit, Rect::new(x, top, b, b)));
    let chip_row = Rect::new(a.x + MARGIN * s, top, (x - GAP * s - a.x - MARGIN * s).max(0.0), b);
    let view_y = top + b + 6.0 * s;
    let view = Rect::new(a.x, view_y, a.w, (band_top - view_y).max(1.0));
    Hud { s, touch: false, band_top, bar, cards, ctrls, buttons, chip_row, view, world: view }
}

fn touch_layout(scr: &Scr, stocked: &[usize], has_hint: bool) -> Hud {
    let a = scr.safe();
    let s = scr.scale;
    let (m, g) = (T_MARGIN * s, T_GAP * s);
    let band_h = T_BAR_H * s;
    let band_top = a.y + a.h - band_h;
    let full = a.w - 2.0 * m;
    let bar_h = band_h - 8.0 * s;
    // cards narrow down to the touch minimum before they would leave the screen
    let n = stocked.len().max(1) as f32;
    let card_w = (T_SLOT_W * s).min((full - g - n * g) / n).max(MIN_TOUCH * s);
    let card_h = (T_SLOT_H * s).min(bar_h - 4.0 * s);
    // the bar is as wide as its cards, at the left under the thumb
    let bar = Rect::new(a.x + m, band_top + 4.0 * s, (g + n * (card_w + g)).min(full), bar_h);
    let cy = bar.y + (bar.h - card_h) * 0.5;
    let cards = stocked.iter().enumerate().map(|(k, &i)| (i, Rect::new(bar.x + g + k as f32 * (card_w + g), cy, card_w, card_h))).collect();
    // round buttons from the right: menu, pause, speed, hint; restart and nuke live in the menu
    let b = HUD_BTN * s;
    let top = a.y + m;
    let mut x = a.x + a.w - m - b;
    let buttons_menu = Rect::new(x, top, b, b);
    let mut ctrls = Vec::new();
    for c in [Ctrl::Pause, Ctrl::Speed] {
        x -= g + b;
        ctrls.push((c, Rect::new(x, top, b, b)));
    }
    let mut buttons = vec![(Ui::Menu, buttons_menu)];
    if has_hint {
        x -= g + b;
        buttons.push((Ui::Hint, Rect::new(x, top, b, b)));
    }
    x -= g + b;
    buttons.push((Ui::Fit, Rect::new(x, top, b, b)));
    let chip_row = Rect::new(a.x + m, top, (x - g - a.x - m).max(0.0), b);
    let view_y = top + b + 4.0 * s;
    let view = Rect::new(a.x, view_y, a.w, (band_top - view_y).max(1.0));
    let world = Rect::new(0.0, view_y, scr.w, view.h);
    Hud { s, touch: true, band_top, bar, cards, ctrls, buttons, chip_row, view, world }
}

/// Job indices a level hands out, from its starting stock.
pub(crate) fn stocked_jobs(stock: &[u32; Job::COUNT]) -> Vec<usize> {
    (0..Job::COUNT).filter(|&i| stock[i] > 0).collect()
}

/// A walker near the pointer, for `pick`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cand {
    pub index: usize,
    /// Center x in screen pixels.
    pub cx: f32,
    /// Distance from the pointer in screen pixels.
    pub dist: f32,
    pub dir: i32,
    /// Can take the selected job (or be released with the Stopper card).
    pub usable: bool,
}

/// Chooses among walkers near the pointer: usable ones first, then the nearest. Walkers within `near`
/// pixels of the nearest count as equal; among those, one facing the side of the crowd the pointer is on wins.
pub(crate) fn pick(cands: &[Cand], px: f32, near: f32) -> Option<usize> {
    let any_usable = cands.iter().any(|c| c.usable);
    let pool: Vec<&Cand> = cands.iter().filter(|c| c.usable || !any_usable).collect();
    let dmin = pool.iter().map(|c| c.dist).fold(f32::INFINITY, f32::min);
    let close: Vec<&Cand> = pool.iter().copied().filter(|c| c.dist <= dmin + near).collect();
    let nearest = |v: &mut dyn Iterator<Item = &&Cand>| v.min_by(|a, b| a.dist.total_cmp(&b.dist)).map(|c| c.index);
    let both = close.iter().any(|c| c.dir > 0) && close.iter().any(|c| c.dir < 0);
    if both {
        let crowd = close.iter().map(|c| c.cx).sum::<f32>() / close.len() as f32;
        let side = if px >= crowd { 1 } else { -1 };
        if let Some(i) = nearest(&mut close.iter().filter(|c| c.dir == side)) {
            return Some(i);
        }
    }
    nearest(&mut close.iter())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Approximate text width: the interface font averages about 0.55 em per character.
    fn measure(t: &str, size: f32) -> f32 {
        t.chars().count() as f32 * size * 0.55
    }

    struct Case {
        name: &'static str,
        scr: Scr,
    }

    fn cases() -> Vec<Case> {
        let phone = |w: f32, h: f32, dpr: f32, ins: [f32; 4]| Scr {
            w: w * dpr,
            h: h * dpr,
            insets: ins.map(|v| v * dpr),
            scale: dpr,
            touch: true,
        };
        let desk = |w: f32, h: f32| Scr { w, h, insets: [0.0; 4], scale: 1.0, touch: false };
        vec![
            Case { name: "667x375 touch", scr: phone(667.0, 375.0, 2.0, [0.0; 4]) },
            Case { name: "844x390 touch insets", scr: phone(844.0, 390.0, 3.0, [47.0, 0.0, 47.0, 21.0]) },
            Case { name: "568x320 touch", scr: phone(568.0, 320.0, 2.0, [0.0; 4]) },
            Case { name: "1280x720", scr: desk(1280.0, 720.0) },
            Case { name: "1920x1080", scr: desk(1920.0, 1080.0) },
            Case { name: "1920x1080 at 1.5", scr: Scr { scale: 1.5, ..desk(1920.0, 1080.0) } },
            Case { name: "1280x720 touch", scr: Scr { touch: true, ..desk(1280.0, 720.0) } },
        ]
    }

    #[test]
    fn overview_keeps_both_ends_and_the_lowest_floor_visible() {
        for case in cases() {
            let hud = hud_layout(&case.scr, &[2, 4, 5, 6], true);
            for blend in [0.0, 0.5, 1.0] {
                let view = hud.overview(blend);
                assert!(inside(&view, &hud.world), "{}", case.name);
                if blend == 0.0 {
                    assert!(view.y >= hud.view.y + 69.0 * hud.banner_scale(), "{}", case.name);
                }
                for (w, h) in LEVEL_SIZES {
                    let z = view.fit_zoom(w, h);
                    assert!(w * z <= view.w + 0.01 && h * z <= view.h + 0.01, "{}", case.name);
                }
            }
        }
    }

    fn stock_sets() -> Vec<Vec<usize>> {
        vec![vec![2], vec![0, 6], vec![2, 3, 4, 6], (0..Job::COUNT).collect()]
    }

    /// Level sizes in the range the game uses, not tied to the current level files.
    const LEVEL_SIZES: [(f32, f32); 5] = [(480.0, 270.0), (640.0, 320.0), (760.0, 380.0), (900.0, 400.0), (960.0, 400.0)];

    fn overlap(a: &Rect, b: &Rect) -> bool {
        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
    }

    fn inside(inner: &Rect, outer: &Rect) -> bool {
        let e = 0.01;
        inner.x >= outer.x - e && inner.y >= outer.y - e && inner.x + inner.w <= outer.x + outer.w + e && inner.y + inner.h <= outer.y + outer.h + e
    }

    /// Chips the game shows, with the widths the game gives them.
    fn chips(h: &Hud) -> Vec<Rect> {
        let size = h.chip_font();
        let s = h.s;
        if h.touch {
            // goal pill (head, "12 / 40", progress bar), then the Out and Lost counters
            let goal = 12.0 * s + 24.0 * s + 8.0 * s + measure("12 / 40", 20.0 * s) + 10.0 * s + GOAL_BAR_W * s + 14.0 * s;
            let small = 10.0 * s + 18.0 * s + 6.0 * s + measure("40", 16.0 * s) + 12.0 * s;
            return h.place_chips(&[goal, small, small]);
        }
        let items = [("Saved", "12 / 40"), ("Out", "40"), ("Lost", "12"), ("To come", "40"), ("Level", "30 / 30")];
        let widths: Vec<f32> = items.iter().map(|(n, v)| measure(n, size * 0.8) + measure(v, size) + 30.0 * s).collect();
        h.place_chips(&widths)
    }

    fn hint(h: &Hud) -> Rect {
        let text = "Two Stellars must stand guard while a Ramp builder bridges the gap. Release them when the ramp is done.";
        let size = if h.touch { 14.0 } else { 17.0 } * h.s;
        let max_w = h.hint_max_w();
        let lines = (measure(text, size) / max_w).ceil().max(1.0);
        let w = measure(text, size).min(max_w);
        h.hint_rect(w, lines * size * 1.3)
    }

    #[test]
    fn hud_items_do_not_overlap() {
        for c in cases() {
            for stocked in stock_sets() {
                for has_hint in [false, true] {
                    let h = hud_layout(&c.scr, &stocked, has_hint);
                    let screen = c.scr.safe();
                    let mut items: Vec<(String, Rect)> = Vec::new();
                    for (i, r) in &h.cards {
                        items.push((format!("card {i}"), *r));
                    }
                    for (k, r) in &h.ctrls {
                        items.push((format!("{k:?}"), *r));
                    }
                    for (u, r) in &h.buttons {
                        items.push((format!("{u:?}"), *r));
                    }
                    let chips = chips(&h);
                    // touch: the goal pill and the Out counter always fit; Lost may drop on the smallest phones
                    let need = if h.touch { 2 } else { 3 };
                    assert!(chips.len() >= need, "{}: only {} chips fit", c.name, chips.len());
                    for (k, r) in chips.iter().enumerate() {
                        items.push((format!("chip {k}"), *r));
                    }
                    if has_hint {
                        items.push(("hint".into(), hint(&h)));
                    }
                    for (n, r) in &items {
                        assert!(inside(r, &screen), "{}: {n} {r:?} leaves the safe area {screen:?}", c.name);
                    }
                    for (k, (na, a)) in items.iter().enumerate() {
                        for (nb, b) in &items[k + 1..] {
                            assert!(!overlap(a, b), "{}: {na} {a:?} overlaps {nb} {b:?}", c.name);
                        }
                    }
                    // nothing above the bar reaches into it
                    let in_bar = |n: &str| n.starts_with("card") || (!h.touch && ["Pause", "Speed", "Nuke", "Restart"].iter().any(|p| n.starts_with(p)));
                    for (n, r) in items.iter().filter(|(n, _)| !in_bar(n)) {
                        assert!(!overlap(r, &h.bar), "{}: {n} {r:?} overlaps the bar", c.name);
                    }
                    for (n, r) in &h.cards {
                        assert!(inside(r, &h.bar), "{}: card {n} outside the bar", c.name);
                    }
                    if has_hint {
                        assert!(inside(&hint(&h), &h.view), "{}: hint outside the playfield", c.name);
                    }
                    assert!(inside(&h.finish_rect(), &h.view), "{}: finish button outside the playfield", c.name);
                    // buttons and controls sit outside the playfield the camera uses
                    for (n, r) in items.iter().filter(|(n, _)| !n.starts_with("card") && n != "hint" && !n.starts_with("chip")) {
                        assert!(r.y + r.h <= h.view.y + 0.01 || r.y >= h.band_top - 0.01, "{}: {n} covers the playfield", c.name);
                    }
                    for r in &chips {
                        assert!(r.y + r.h <= h.view.y + 0.01, "{}: chip covers the playfield", c.name);
                    }
                }
            }
        }
    }

    #[test]
    fn touch_targets_are_large_enough() {
        for c in cases().into_iter().filter(|c| c.scr.touch) {
            for stocked in stock_sets() {
                let h = hud_layout(&c.scr, &stocked, true);
                let min = MIN_TOUCH * c.scr.scale - 0.01;
                let all = h.cards.iter().map(|(_, r)| *r).chain(h.ctrls.iter().map(|(_, r)| *r)).chain(h.buttons.iter().map(|(_, r)| *r));
                for r in all {
                    assert!(r.w >= min && r.h >= min, "{}: target {r:?} smaller than 44 CSS px", c.name);
                }
                assert!(h.finish_rect().h >= min, "{}: finish button too small", c.name);
            }
        }
    }

    #[test]
    fn mouse_bar_is_one_row_with_every_card() {
        for c in cases().into_iter().filter(|c| !c.scr.touch) {
            let h = hud_layout(&c.scr, &(0..Job::COUNT).collect::<Vec<_>>(), true);
            assert_eq!(h.cards.len(), Job::COUNT);
            assert_eq!(h.ctrls.len(), 4);
            let y = h.cards[0].1.y;
            assert!(h.cards.iter().chain(h.ctrls.iter().map(|(_, r)| (0, *r)).collect::<Vec<_>>().iter()).all(|(_, r)| (r.y - y).abs() < 0.01));
        }
    }

    #[test]
    fn touch_bar_is_slim() {
        for c in cases().into_iter().filter(|c| c.scr.touch) {
            let h = hud_layout(&c.scr, &[2, 6], false);
            let band = c.scr.h - c.scr.insets[3] - h.band_top;
            assert!(band <= 72.0 * c.scr.scale, "{}: bar band {} CSS px", c.name, band / c.scr.scale);
            assert_eq!(h.cards.len(), 2, "only stocked jobs get a card");
            assert_eq!(h.cards[0].0, 2);
            assert_eq!(h.cards[1].0, 6);
            // the bar ends after its last card, with no empty slab
            let last = h.cards[1].1;
            assert!(h.bar.x + h.bar.w - (last.x + last.w) <= T_GAP * c.scr.scale + 0.01, "{}: bar wider than its cards", c.name);
            assert!(!h.ctrls.iter().any(|(k, _)| *k == Ctrl::Nuke), "{}: nuke lives in the menu on touch", c.name);
        }
    }

    #[test]
    fn walkers_are_large_enough_at_default_zoom() {
        for c in cases() {
            let h = hud_layout(&c.scr, &[2, 6], true);
            let min = if c.scr.touch { MIN_WALKER_TOUCH } else { MIN_WALKER_MOUSE };
            for (ww, wh) in LEVEL_SIZES {
                let z = h.default_zoom(ww, wh);
                let css = walker::HEIGHT as f32 * z / c.scr.scale;
                assert!(css >= min - 0.01, "{}: walker {css} CSS px on a {ww}x{wh} level", c.name);
                // never smaller than the whole level
                assert!(z >= h.fit_zoom(ww, wh) - 1e-4);
            }
        }
    }

    #[test]
    fn desktop_fits_large_levels_with_fractional_zoom() {
        let scr = Scr { w: 1920.0, h: 1080.0, insets: [0.0; 4], scale: 1.0, touch: false };
        let h = hud_layout(&scr, &[2], false);
        let z = h.fit_zoom(960.0, 400.0);
        assert!(z > 1.9 && z.fract() > 0.0 || (z - 2.0).abs() < 1e-3, "fit {z}");
        // the level fills the playfield width
        assert!((960.0 * z - h.view.w).abs() < 1.0);
    }

    fn cand(index: usize, cx: f32, dist: f32, dir: i32) -> Cand {
        Cand { index, cx, dist, dir, usable: true }
    }

    #[test]
    fn pick_prefers_usable_then_nearest() {
        let mut a = cand(0, 0.0, 2.0, 1);
        a.usable = false;
        let b = cand(1, 30.0, 25.0, 1);
        assert_eq!(pick(&[a, b], 0.0, 6.0), Some(1));
        let c = cand(2, 10.0, 3.0, 1);
        let d = cand(3, 40.0, 30.0, 1);
        assert_eq!(pick(&[c, d], 10.0, 6.0), Some(2));
        assert_eq!(pick(&[], 0.0, 6.0), None);
    }

    #[test]
    fn pick_takes_a_stopper_under_the_pointer() {
        // the game marks a stopper usable for every card, so a walker passing close by does not steal the tap
        let stopper = cand(0, 50.0, 1.0, 1);
        let walker = cand(1, 54.0, 4.0, -1);
        assert_eq!(pick(&[stopper, walker], 49.0, 2.0), Some(0));
    }

    #[test]
    fn pick_uses_facing_in_two_way_crowds() {
        // two walkers on the same spot, facing apart: the pointer side chooses
        let l = cand(0, 100.0, 4.0, -1);
        let r = cand(1, 100.0, 3.0, 1);
        assert_eq!(pick(&[l, r], 96.0, 8.0), Some(0));
        assert_eq!(pick(&[l, r], 104.0, 8.0), Some(1));
        // a walker clearly nearer still wins over facing
        let far = cand(2, 140.0, 40.0, -1);
        assert_eq!(pick(&[far, r], 90.0, 8.0), Some(1));
    }
}
