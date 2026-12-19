//! Interface metrics, layout and hit-testing.

use sim::Outcome;

use crate::Game;
use crate::hud::{Hud, Scr, hud_layout, stocked_jobs};

// Interface metrics in logical pixels, multiplied by the interface scale. Bar metrics live in `hud`.
pub(crate) const GAP: f32 = 8.0;
pub(crate) const MARGIN: f32 = 10.0;
pub(crate) const PANEL: [f32; 4] = [0.045, 0.078, 0.20, 0.95];
pub(crate) const CARD: [f32; 4] = [0.075, 0.13, 0.31, 1.0];
pub(crate) const CARD_HOVER: [f32; 4] = [0.14, 0.24, 0.49, 1.0];
pub(crate) const ACCENT: [f32; 4] = [1.0, 0.80, 0.30, 1.0];
pub(crate) const TEXT: [f32; 4] = [0.95, 0.96, 1.0, 1.0];
pub(crate) const MUTED: [f32; 4] = [0.60, 0.64, 0.76, 1.0];
pub(crate) const DARK: [f32; 4] = [0.07, 0.07, 0.10, 1.0];
pub(crate) const GOOD: [f32; 4] = [0.40, 0.90, 0.55, 1.0];
pub(crate) const BAD: [f32; 4] = [0.96, 0.42, 0.42, 1.0];
pub(crate) const RADIUS: f32 = 12.0;
/// Extra picking reach around a walker, in logical pixels.
pub(crate) const PICK_MOUSE: f32 = 6.0;
pub(crate) const PICK_TOUCH: f32 = 22.0;
/// Walkers this much further from the pointer than the nearest, in logical pixels, still count as near.
pub(crate) const PICK_NEAR: f32 = 8.0;
/// A touch that moves further than this, in logical pixels, pans instead of tapping.
pub(crate) const TAP_SLOP: f32 = 12.0;
/// Two taps on empty playfield within this time toggle between the whole level and the close view.
pub(crate) const DOUBLE_TAP_SECS: f64 = 0.35;
/// A stopper waits this long for the second tap that releases it.
pub(crate) const RELEASE_ASK_SECS: f64 = 2.0;
/// The result banner shows this long before Enter or a press moves on.
pub(crate) const RESULT_HOLD_SECS: f64 = 0.6;
/// Result sequence, in seconds after the outcome: the panel slides in, then the saved count runs up.
pub(crate) const RESULT_PANEL_AT: f32 = 0.5;
pub(crate) const RESULT_PANEL_SECS: f32 = 0.26;
pub(crate) const RESULT_COUNT_AT: f32 = 0.8;
pub(crate) const NUKE_CONFIRM_SECS: f64 = 2.5;
/// Hold time on a job card before its description shows on touch screens.
pub(crate) const LONG_PRESS_SECS: f64 = 0.45;
/// Size of the round buttons at the top right of the playfield.
pub(crate) const HUD_BTN: f32 = 46.0;
/// Smallest safe area, in logical pixels, that menus are designed for. Menus scale down below it.
pub(crate) const MENU_W: f32 = 560.0;
pub(crate) const MENU_H: f32 = 380.0;
/// Height of the result panel in logical pixels.
pub(crate) const RESULT_H: f32 = 22.0 + 40.0 + 14.0 + 22.0 + 16.0 + 24.0 + 10.0 + 18.0 + 10.0 + 44.0 + 16.0 + 54.0 + 22.0;

/// Top-level screens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Screen {
    Title,
    Levels,
    Playing,
}

/// Modal panels over a screen. The world does not advance while one is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Overlay {
    Menu,
    Settings,
    /// Introduction card for the first job in `Game::intro_queue`.
    JobIntro,
}

/// Interface items that react to a press and release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ui {
    Play,
    Levels,
    Settings,
    Back,
    Card(usize),
    World(usize),
    Music,
    Effects,
    Mute,
    Done,
    Menu,
    Hint,
    Resume,
    Restart,
    LevelSelect,
    Title,
    Next,
    Retry,
    Dismiss,
    /// Switches between the whole level and the close view.
    Fit,
    /// Two-step nuke, in the pause menu on touch.
    Nuke,
    /// Reduce motion switch in the settings.
    Motion,
}

impl Ui {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Ui::Play => "Play",
            Ui::Levels => "World map",
            Ui::Settings => "Settings",
            Ui::Back => "Back",
            Ui::Done => "Done",
            Ui::Resume => "Resume",
            Ui::Restart => "Restart",
            Ui::LevelSelect => "World map",
            Ui::Title => "Title screen",
            Ui::Next => "Next level",
            Ui::Retry => "Retry",
            Ui::Mute => "Sound",
            Ui::Motion => "Motion",
            Ui::Music => "Music",
            Ui::Nuke => "Nuke all",
            Ui::Effects => "Effects",
            Ui::Card(_) | Ui::World(_) | Ui::Menu | Ui::Hint | Ui::Dismiss | Ui::Fit => "",
        }
    }

    pub(crate) fn is_slider(self) -> bool {
        matches!(self, Ui::Music | Ui::Effects)
    }
}

pub(crate) struct TitleLayout {
    pub s: f32,
    pub title_y: f32,
    pub title_size: f32,
    pub ground_y: f32,
    pub buttons: Vec<(Ui, Rect)>,
}

pub(crate) struct LevelsLayout {
    pub s: f32,
    pub map: usize,
    pub cards: Vec<(usize, Rect)>,
    pub nav: Vec<(Ui, Rect)>,
}

impl LevelsLayout {
    fn new(a: Rect, groups: &[(usize, usize)], first: usize) -> Self {
        let map = groups.iter().position(|g| g.0 == first).unwrap_or(0);
        let (first, last) = groups[map];
        let s = (a.w / 820.0).min(a.h / 520.0).max(0.2);
        let cx = a.x + a.w * 0.5;
        let w = (a.w - 256.0 * s).min(820.0 * s);
        let h = a.h - 266.0 * s;
        let mut nav = vec![(Ui::Back, Rect::new(a.x + 20.0 * s, a.y + 18.0 * s, 104.0 * s, 46.0 * s))];
        let mid = a.y + a.h * 0.5 - 28.0 * s;
        if map > 0 {
            nav.push((Ui::World(groups[map - 1].0), Rect::new(a.x + 18.0 * s, mid, 52.0 * s, 56.0 * s)));
        }
        if map + 1 < groups.len() {
            nav.push((Ui::World(groups[map + 1].0), Rect::new(a.x + a.w - 70.0 * s, mid, 52.0 * s, 56.0 * s)));
        }
        for (i, &(start, _)) in groups.iter().enumerate() {
            let x = cx + (i as f32 - groups.len() as f32 * 0.5) * 44.0 * s;
            nav.push((Ui::World(start), Rect::new(x, a.y + a.h - 51.0 * s, 44.0 * s, 44.0 * s)));
        }
        let mut cards = Vec::new();
        let rows = (last + 1 - first).div_ceil(5);
        for (j, index) in (first..=last).enumerate() {
            let row = j / 5;
            let col = if row % 2 == 0 { j % 5 } else { 4 - j % 5 };
            let wave = (j as f32 * 1.64 + map as f32 * 2.1).sin();
            let x = cx + w * (col as f32 / 4.0 - 0.5) + wave * 12.0 * s;
            let y = a.y + 124.0 * s + h * (1.0 - row as f32 / (rows - 1).max(1) as f32) + 15.0 * s * wave;
            cards.push((index, Rect::new(x - 31.0 * s, y - 31.0 * s, 62.0 * s, 62.0 * s)));
        }
        Self { s, map, cards, nav }
    }
}

#[test]
fn world_maps_cover_the_campaign_without_overlapping_targets() {
    let groups: Vec<_> = (0..8).map(|i| (i * 15, i * 15 + 14)).collect();
    for (w, h) in [(568.0, 320.0), (750.0, 369.0), (1152.0, 700.0), (1920.0, 1080.0)] {
        let safe = Rect::new(47.0, 14.0, w, h);
        let mut visited = Vec::new();
        for (map, &(first, _)) in groups.iter().enumerate() {
            let layout = LevelsLayout::new(safe, &groups, first);
            assert_eq!(layout.map, map);
            assert_eq!(layout.cards.len(), 15);
            visited.extend(layout.cards.iter().map(|c| c.0));
            let targets: Vec<_> = layout.cards.iter().map(|c| c.1).chain(layout.nav.iter().map(|n| n.1)).collect();
            for (i, a) in targets.iter().enumerate() {
                assert!(safe.contains(a.x, a.y) && safe.contains(a.x + a.w, a.y + a.h));
                for b in &targets[..i] {
                    let dx = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
                    let dy = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
                    assert!(dx < 0.01 || dy < 0.01, "map {map} at {w}x{h}: {a:?} overlaps {b:?}");
                }
            }
        }
        assert_eq!(visited, (0..120).collect::<Vec<_>>());
    }
}

pub(crate) struct PanelLayout {
    pub s: f32,
    pub panel: Rect,
    pub items: Vec<(Ui, Rect)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ctrl {
    Job(usize),
    Pause,
    Speed,
    Nuke,
    Restart,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub(crate) fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub(crate) fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
    pub(crate) fn fit_zoom(&self, ww: f32, wh: f32) -> f32 {
        (self.w / ww.max(1.0)).min(self.h / wh.max(1.0)).max(0.01)
    }
    pub(crate) fn grow(&self, d: f32) -> Rect {
        Rect::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }
}

impl Game {
    // ---- layout ----

    pub(crate) fn scr(&self) -> Scr {
        let (w, h) = self.renderer.size();
        Scr { w: w as f32, h: h as f32, insets: self.insets, scale: self.ui_scale, touch: self.touch_ui }
    }

    /// Layout of the playing screen.
    pub(crate) fn hud(&self) -> Hud {
        hud_layout(&self.scr(), &stocked_jobs(&self.level.job_stock), !self.level.hint.is_empty())
    }

    /// Interface scale of the playing screen.
    pub(crate) fn play_scale(&self) -> f32 {
        self.hud().s
    }

    pub(crate) fn bar_top(&self) -> f32 {
        self.hud().band_top
    }

    /// Job cards and controls with their rectangles.
    pub(crate) fn controls(&self) -> Vec<(Ctrl, Rect)> {
        let h = self.hud();
        h.cards.iter().map(|&(i, r)| (Ctrl::Job(i), r)).chain(h.ctrls.iter().copied()).collect()
    }

    /// The Finish button, shown once the quota is met while the level still runs.
    pub(crate) fn finish_rect(&self) -> Option<Rect> {
        if !self.world.can_finish() || self.shown_outcome() != Outcome::Running {
            return None;
        }
        Some(self.hud().finish_rect())
    }

    // ---- screens and panels ----

    /// Screen area inside the safe area insets.
    pub(crate) fn safe_rect(&self) -> Rect {
        let [l, t, r, b] = self.insets;
        let (sw, sh) = self.renderer.size();
        Rect::new(l, t, (sw as f32 - l - r).max(1.0), (sh as f32 - t - b).max(1.0))
    }

    /// Interface scale for menus and panels: the platform scale, reduced to fit small screens.
    pub(crate) fn menu_scale(&self) -> f32 {
        let a = self.safe_rect();
        self.ui_scale.min(a.w / MENU_W).min(a.h / MENU_H).max(0.25)
    }

    /// Title screen scale: grows with the window, so large screens are not mostly empty sky.
    pub(crate) fn title_scale(&self) -> f32 {
        let a = self.safe_rect();
        let grow = (a.w / 960.0).min(a.h / 540.0) / self.ui_scale;
        let m = self.menu_scale();
        (m * grow.max(1.0)).min(m * 2.4)
    }

    pub(crate) fn title_layout(&self) -> TitleLayout {
        let a = self.safe_rect();
        let s = self.title_scale();
        let title_size = (124.0 * s).min(a.h * 0.22);
        let title_y = a.y + a.h * 0.06;
        let (bw, bh, gap) = (176.0 * s, 60.0 * s, 18.0 * s);
        let total = 3.0 * bw + 2.0 * gap;
        let x0 = a.x + (a.w - total) * 0.5;
        let y = title_y + title_size * 1.15 + 44.0 * s;
        let buttons = [Ui::Play, Ui::Levels, Ui::Settings]
            .into_iter()
            .enumerate()
            .map(|(i, u)| (u, Rect::new(x0 + i as f32 * (bw + gap), y, bw, bh)))
            .collect();
        let ground_y = a.y + a.h - (a.h * 0.17).max(44.0 * s);
        TitleLayout { s, title_y, title_size, ground_y, buttons }
    }

    pub(crate) fn levels_layout(&self) -> LevelsLayout {
        LevelsLayout::new(self.safe_rect(), &group_runs(&self.levels), self.map_first)
    }

    /// Menu scale, reduced further so a panel of logical size (w, h) fits the safe area.
    fn panel_scale(&self, w: f32, h: f32) -> f32 {
        let a = self.safe_rect();
        self.menu_scale().min(a.w * 0.96 / w).min(a.h * 0.96 / h)
    }

    /// Centered panel of size (w, h) in logical pixels at scale `s`.
    fn centered_panel(&self, s: f32, w: f32, h: f32) -> Rect {
        let a = self.safe_rect();
        let (w, h) = (w * s, h * s);
        Rect::new(a.x + (a.w - w) * 0.5, a.y + (a.h - h) * 0.5, w, h)
    }

    pub(crate) fn settings_layout(&self) -> PanelLayout {
        let s = self.panel_scale(500.0, 370.0);
        let panel = self.centered_panel(s, 500.0, 370.0);
        let row = |i: f32| panel.y + 70.0 * s + i * 58.0 * s;
        let (sx, sw) = (panel.x + 150.0 * s, panel.w - 150.0 * s - 26.0 * s);
        let items = vec![
            (Ui::Music, Rect::new(sx, row(0.0), sw, 54.0 * s)),
            (Ui::Effects, Rect::new(sx, row(1.0), sw, 54.0 * s)),
            (Ui::Mute, Rect::new(sx + 12.0 * s, panel.y + 188.0 * s, 132.0 * s, 48.0 * s)),
            (Ui::Motion, Rect::new(sx + 12.0 * s, panel.y + 240.0 * s, 170.0 * s, 48.0 * s)),
            (Ui::Done, Rect::new(panel.x + (panel.w - 180.0 * s) * 0.5, panel.y + panel.h - 70.0 * s, 180.0 * s, 54.0 * s)),
        ];
        PanelLayout { s, panel, items }
    }

    /// Slider track inside a slider item rectangle: x, width and center y.
    pub(crate) fn slider_track(r: Rect, s: f32) -> (f32, f32, f32) {
        (r.x + 16.0 * s, r.w - 32.0 * s, r.y + r.h * 0.5)
    }

    /// Extra height above the menu buttons for the level line on touch.
    pub(crate) fn menu_head(&self) -> f32 {
        if self.touch_ui && self.screen == Screen::Playing { 22.0 } else { 0.0 }
    }

    pub(crate) fn menu_layout(&self) -> PanelLayout {
        let touch = self.touch_ui && self.screen == Screen::Playing;
        let mut items = vec![Ui::Resume, Ui::Restart, Ui::LevelSelect, Ui::Settings, Ui::Title];
        if touch && !self.ready && !self.world.nuked && self.shown_outcome() == Outcome::Running {
            items.insert(2, Ui::Nuke);
        }
        // touch: two columns, so a short landscape phone keeps full size buttons
        let cols = if touch { 2 } else { 1 };
        let rows = items.len().div_ceil(cols);
        let head = self.menu_head();
        let (bh, gap) = (50.0, 10.0);
        let w = if cols == 2 { 460.0 } else { 320.0 };
        let h = 22.0 + 38.0 + 14.0 + head + rows as f32 * (bh + gap) - gap + 22.0;
        let s = self.panel_scale(w, h);
        let panel = self.centered_panel(s, w, h);
        let iw = (w - 48.0 - (cols - 1) as f32 * gap) / cols as f32;
        let items = items
            .into_iter()
            .enumerate()
            .map(|(i, u)| {
                let (c, r) = ((i % cols) as f32, (i / cols) as f32);
                let y = panel.y + (74.0 + head + r * (bh + gap)) * s;
                (u, Rect::new(panel.x + (24.0 + c * (iw + gap)) * s, y, iw * s, bh * s))
            })
            .collect();
        PanelLayout { s, panel, items }
    }

    pub(crate) fn intro_layout(&self) -> PanelLayout {
        let s = self.panel_scale(460.0, 300.0);
        let panel = self.centered_panel(s, 460.0, 300.0);
        let (sw, sh) = self.renderer.size();
        PanelLayout { s, panel, items: vec![(Ui::Dismiss, Rect::new(0.0, 0.0, sw as f32, sh as f32))] }
    }

    /// Round buttons at the top right of the playfield: menu, then the hint button when the level has a hint.
    pub(crate) fn hud_buttons(&self) -> Vec<(Ui, Rect)> {
        self.hud().buttons
    }

    /// Result banner after a level ends: panel, scale and buttons.
    pub(crate) fn result_layout(&self) -> Option<PanelLayout> {
        let outcome = self.shown_outcome();
        if outcome == Outcome::Running || self.screen != Screen::Playing {
            return None;
        }
        let hud = self.hud();
        let s = hud.s;
        let it = hud.view.y;
        let avail = hud.band_top - it - 20.0 * s;
        let title_w = self.bold_font().map_or(0.0, |b| b.measure(self.result_title().0, 40.0));
        let w = (title_w + 80.0).max(580.0);
        let h = RESULT_H;
        let s = s.min(avail / h).min(self.safe_rect().w / (w + 20.0));
        let sw = self.renderer.size().0 as f32;
        let panel = Rect::new((sw - w * s) * 0.5, (it + hud.band_top - h * s) * 0.5, w * s, h * s);
        let last = self.level_index + 1 >= self.levels.len();
        let buttons: &[Ui] = match outcome {
            Outcome::Won if last => &[Ui::Levels, Ui::Title],
            Outcome::Won => &[Ui::Next, Ui::Retry, Ui::Levels],
            _ => &[Ui::Retry, Ui::Levels],
        };
        let (bw, gap) = (if outcome == Outcome::Won && last { 230.0 } else { 160.0 } * s, 14.0 * s);
        let total = buttons.len() as f32 * bw + (buttons.len() - 1) as f32 * gap;
        let x0 = panel.x + (panel.w - total) * 0.5;
        let y = panel.y + panel.h - (22.0 + 54.0) * s;
        let items = buttons.iter().enumerate().map(|(i, &u)| (u, Rect::new(x0 + i as f32 * (bw + gap), y, bw, 54.0 * s))).collect();
        Some(PanelLayout { s, panel, items })
    }

    /// Result banner title and color.
    pub(crate) fn result_title(&self) -> (&'static str, [f32; 4]) {
        let last = self.level_index + 1 >= self.levels.len();
        match self.shown_outcome() {
            Outcome::Won if last => ("You did it!", ACCENT),
            Outcome::Won if self.levels[self.level_index+1].group != self.level.group => ("World complete", ACCENT),
            Outcome::Won => ("Level complete", GOOD),
            _ if self.world.saved + 2 >= self.level.quota => ("So close!", ACCENT),
            _ => ("Try again", BAD),
        }
    }

    /// Seconds since the level ended.
    pub(crate) fn result_t(&self) -> f32 {
        (self.time - self.outcome_since) as f32
    }

    /// Length of the saved count-up: 25 a second, 0.4 to 1.2 seconds.
    pub(crate) fn count_secs(&self) -> f32 {
        (self.world.saved as f32 / 25.0).clamp(0.4, 1.2)
    }

    /// Saved number the count-up shows at result time `t`.
    pub(crate) fn count_at(&self, t: f32) -> f32 {
        self.world.saved as f32 * ((t - RESULT_COUNT_AT) / self.count_secs()).clamp(0.0, 1.0)
    }

    /// Result time at which the count-up reaches `n`.
    pub(crate) fn count_time(&self, n: u32) -> f32 {
        RESULT_COUNT_AT + self.count_secs() * (n as f32 / self.world.saved.max(1) as f32).min(1.0)
    }

    /// Result time at which the buttons appear and take presses.
    pub(crate) fn buttons_at(&self) -> f32 {
        RESULT_COUNT_AT + self.count_secs() + 0.15
    }

    /// True once the result buttons show and may be pressed.
    pub(crate) fn result_ready(&self) -> bool {
        self.result_t() as f64 >= (self.buttons_at() as f64).max(RESULT_HOLD_SECS)
    }

    /// The attempt that just ended earns the star.
    pub(crate) fn star_earned_now(&self) -> bool {
        self.shown_outcome() == Outcome::Won && self.world.saved >= self.star_target
    }

    /// Plays the one-shot moments of the result sequence: a tap when the count passes the
    /// quota, the star chime when it reaches the star target.
    pub(crate) fn update_result(&mut self) {
        let o = self.shown_outcome();
        if o == Outcome::Running || self.seen_outcome != o {
            return;
        }
        let t = self.result_t();
        if o == Outcome::Won && self.result_flags & 1 == 0 && t >= self.count_time(self.level.quota) {
            self.result_flags |= 1;
            self.emit(crate::Feedback::Haptic(crate::Haptic::Light));
        }
        if self.star_earned_now() && self.result_flags & 2 == 0 && t >= self.count_time(self.star_target) {
            self.result_flags |= 2;
            self.emit(crate::Feedback::Sound(crate::Cue::Star));
            self.emit(crate::Feedback::Haptic(crate::Haptic::Success));
        }
    }

    /// Every item that reacts to a press on the current screen, top-most panel only.
    pub(crate) fn ui_items(&self) -> Vec<(Ui, Rect)> {
        match self.overlay {
            Some(Overlay::Menu) => self.menu_layout().items,
            Some(Overlay::Settings) => self.settings_layout().items,
            Some(Overlay::JobIntro) => self.intro_layout().items,
            None => match self.screen {
                Screen::Title => self.title_layout().buttons,
                Screen::Levels => {
                    let l = self.levels_layout();
                    let mut out = l.nav;
                    out.extend(l.cards.into_iter().map(|(i, r)| (Ui::Card(i), r)));
                    out
                }
                Screen::Playing => {
                    let mut out = self.hud_buttons();
                    if let Some(r) = self.result_layout() {
                        out.extend(r.items);
                    }
                    out
                }
            },
        }
    }

    pub(crate) fn hit_ui(&self, x: f32, y: f32) -> Option<(Ui, Rect)> {
        self.ui_items().into_iter().find(|(_, r)| r.contains(x, y))
    }
}

/// Runs of consecutive levels in the same world: first and last index of each.
pub(crate) fn group_runs(levels: &[sim::Level]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (i, l) in levels.iter().enumerate() {
        match out.last_mut() {
            Some((first, last)) if levels[*first].group.trim() == l.group.trim() => *last = i,
            _ => out.push((i, i)),
        }
    }
    out
}
