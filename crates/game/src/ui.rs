//! Interface metrics, layout and hit-testing.

use sim::{Job, Outcome};

use crate::Game;

// Interface metrics in logical pixels, multiplied by the interface scale.
pub(crate) const BAR_H: f32 = 108.0;
pub(crate) const SLOT_W: f32 = 78.0;
pub(crate) const SLOT_H: f32 = 88.0;
pub(crate) const CTRL_W: f32 = 70.0;
pub(crate) const CTRL_ROW_H: f32 = 64.0;
pub(crate) const GAP: f32 = 8.0;
pub(crate) const MARGIN: f32 = 10.0;
pub(crate) const PANEL: [f32; 4] = [0.08, 0.09, 0.15, 0.94];
pub(crate) const CARD: [f32; 4] = [0.16, 0.18, 0.27, 1.0];
pub(crate) const CARD_HOVER: [f32; 4] = [0.22, 0.25, 0.37, 1.0];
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
/// A touch that moves further than this, in logical pixels, pans instead of tapping.
pub(crate) const TAP_SLOP: f32 = 12.0;
pub(crate) const MAX_VIEW_ZOOM: f32 = 6.0;
pub(crate) const NUKE_CONFIRM_SECS: f64 = 2.5;
/// Hold time on a job card before its description shows on touch screens.
pub(crate) const LONG_PRESS_SECS: f64 = 0.45;
/// Size of the round buttons at the top right of the playfield.
pub(crate) const HUD_BTN: f32 = 46.0;
/// Smallest safe area, in logical pixels, that menus are designed for. Menus scale down below it.
pub(crate) const MENU_W: f32 = 560.0;
pub(crate) const MENU_H: f32 = 380.0;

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
}

impl Ui {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Ui::Play => "Play",
            Ui::Levels => "Levels",
            Ui::Settings => "Settings",
            Ui::Back => "Back",
            Ui::Done => "Done",
            Ui::Resume => "Resume",
            Ui::Restart => "Restart",
            Ui::LevelSelect => "Level select",
            Ui::Title => "Title screen",
            Ui::Next => "Next level",
            Ui::Retry => "Retry",
            Ui::Mute => "Sound",
            Ui::Music => "Music",
            Ui::Effects => "Effects",
            Ui::Card(_) | Ui::Menu | Ui::Hint | Ui::Dismiss => "",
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
    /// Bottom edge of the header band.
    pub header_bottom: f32,
    pub back: Rect,
    /// Card rectangles after scrolling, one per level.
    pub cards: Vec<Rect>,
    pub max_scroll: f32,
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
    pub(crate) fn grow(&self, d: f32) -> Rect {
        Rect::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }
}

impl Game {
    // ---- layout ----

    /// Interface scale and whether the compact two-row bar is used.
    pub(crate) fn layout(&self) -> (f32, bool) {
        let [l, _, r, _] = self.insets;
        let sw = self.renderer.size().0 as f32 - l - r;
        let jobs = 2.0 * MARGIN + GAP + Job::COUNT as f32 * (SLOT_W + GAP);
        let full = jobs + GAP + 4.0 * (CTRL_W + GAP);
        if self.ui_scale * full <= sw {
            (self.ui_scale, false)
        } else if sw / full >= self.ui_scale * 0.8 {
            (sw / full, false)
        } else {
            (self.ui_scale.min(sw / jobs), true)
        }
    }

    pub(crate) fn bar_height(&self) -> f32 {
        let (s, compact) = self.layout();
        (if compact { BAR_H + CTRL_ROW_H + GAP } else { BAR_H }) * s
    }

    pub(crate) fn bar_top(&self) -> f32 {
        self.renderer.size().1 as f32 - self.insets[3] - self.bar_height()
    }

    pub(crate) fn bar_rect(&self) -> Rect {
        let (s, _) = self.layout();
        let [l, _, r, b] = self.insets;
        let (sw, sh) = self.renderer.size();
        let h = self.bar_height();
        Rect::new(l + MARGIN * s, sh as f32 - b - h + MARGIN * s, sw as f32 - l - r - 2.0 * MARGIN * s, h - 2.0 * MARGIN * s)
    }

    pub(crate) fn controls(&self) -> Vec<(Ctrl, Rect)> {
        let (s, compact) = self.layout();
        let bar = self.bar_rect();
        let mut out = Vec::new();
        let jobs_y = bar.y + if compact { GAP * s } else { (bar.h - SLOT_H * s) * 0.5 };
        for i in 0..Job::COUNT {
            out.push((Ctrl::Job(i), Rect::new(bar.x + GAP * s + i as f32 * (SLOT_W + GAP) * s, jobs_y, SLOT_W * s, SLOT_H * s)));
        }
        let ctrls = [Ctrl::Pause, Ctrl::Speed, Ctrl::Nuke, Ctrl::Restart];
        if compact {
            let y = jobs_y + SLOT_H * s + GAP * s;
            let w = (bar.w - GAP * s * 5.0) / 4.0;
            for (k, c) in ctrls.into_iter().enumerate() {
                out.push((c, Rect::new(bar.x + GAP * s + k as f32 * (w + GAP * s), y, w, CTRL_ROW_H * s - GAP * s)));
            }
        } else {
            let right = bar.x + bar.w - GAP * s;
            for (k, c) in ctrls.into_iter().rev().enumerate() {
                let x = right - (k as f32 + 1.0) * (CTRL_W + GAP) * s + GAP * s;
                out.push((c, Rect::new(x, jobs_y, CTRL_W * s, SLOT_H * s)));
            }
        }
        out
    }

    /// The Finish button, shown once the quota is met while the level still runs.
    pub(crate) fn finish_rect(&self) -> Option<Rect> {
        if !self.world.can_finish() || self.world.outcome() != Outcome::Running {
            return None;
        }
        let (s, _) = self.layout();
        let (w, h) = (230.0 * s, 56.0 * s);
        let sw = self.renderer.size().0 as f32;
        Some(Rect::new((sw - w) * 0.5, self.bar_top() - h - 14.0 * s, w, h))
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

    pub(crate) fn title_layout(&self) -> TitleLayout {
        let a = self.safe_rect();
        let s = self.menu_scale();
        let title_size = 96.0 * s;
        let title_y = a.y + a.h * 0.08;
        let (bw, bh, gap) = (168.0 * s, 58.0 * s, 16.0 * s);
        let total = 3.0 * bw + 2.0 * gap;
        let x0 = a.x + (a.w - total) * 0.5;
        let y = title_y + title_size * 1.2 + 52.0 * s;
        let buttons = [Ui::Play, Ui::Levels, Ui::Settings]
            .into_iter()
            .enumerate()
            .map(|(i, u)| (u, Rect::new(x0 + i as f32 * (bw + gap), y, bw, bh)))
            .collect();
        let ground_y = a.y + a.h - (a.h * 0.13).max(40.0 * s);
        TitleLayout { s, title_y, title_size, ground_y, buttons }
    }

    pub(crate) fn levels_layout(&self) -> LevelsLayout {
        let a = self.safe_rect();
        let s = self.menu_scale();
        let pad = 16.0 * s;
        let head_h = 72.0 * s;
        let gap = 14.0 * s;
        let cw = (176.0 * s).min(a.w - 2.0 * pad);
        let ch = 104.0 * s;
        let cols = ((a.w - 2.0 * pad + gap) / (cw + gap)).floor().max(1.0) as usize;
        let n = self.levels.len();
        let rows = n.div_ceil(cols);
        let grid_w = cols as f32 * cw + (cols - 1) as f32 * gap;
        let x0 = a.x + (a.w - grid_w) * 0.5;
        let header_bottom = a.y + head_h;
        let content_h = rows as f32 * (ch + gap) - gap + 2.0 * pad;
        let view_h = a.y + a.h - header_bottom;
        let max_scroll = (content_h - view_h).max(0.0);
        let scroll = self.levels_scroll.clamp(0.0, max_scroll);
        let y0 = header_bottom + pad - scroll;
        let cards = (0..n)
            .map(|i| {
                let (c, r) = ((i % cols) as f32, (i / cols) as f32);
                Rect::new(x0 + c * (cw + gap), y0 + r * (ch + gap), cw, ch)
            })
            .collect();
        let back = Rect::new(a.x + pad, a.y + (head_h - 50.0 * s) * 0.5, 116.0 * s, 50.0 * s);
        LevelsLayout { s, header_bottom, back, cards, max_scroll }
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
        let s = self.panel_scale(500.0, 356.0);
        let panel = self.centered_panel(s, 500.0, 356.0);
        let row = |i: f32| panel.y + 76.0 * s + i * 66.0 * s;
        let (sx, sw) = (panel.x + 150.0 * s, panel.w - 150.0 * s - 26.0 * s);
        let items = vec![
            (Ui::Music, Rect::new(sx, row(0.0), sw, 58.0 * s)),
            (Ui::Effects, Rect::new(sx, row(1.0), sw, 58.0 * s)),
            (Ui::Mute, Rect::new(sx + 12.0 * s, row(2.0) + 5.0 * s, 132.0 * s, 48.0 * s)),
            (Ui::Done, Rect::new(panel.x + (panel.w - 180.0 * s) * 0.5, panel.y + panel.h - 76.0 * s, 180.0 * s, 54.0 * s)),
        ];
        PanelLayout { s, panel, items }
    }

    /// Slider track inside a slider item rectangle: x, width and center y.
    pub(crate) fn slider_track(r: Rect, s: f32) -> (f32, f32, f32) {
        (r.x + 16.0 * s, r.w - 32.0 * s, r.y + r.h * 0.5)
    }

    pub(crate) fn menu_layout(&self) -> PanelLayout {
        let items = [Ui::Resume, Ui::Restart, Ui::LevelSelect, Ui::Settings, Ui::Title];
        let (bh, gap) = (50.0, 10.0);
        let h = 22.0 + 38.0 + 14.0 + items.len() as f32 * (bh + gap) - gap + 22.0;
        let s = self.panel_scale(320.0, h);
        let panel = self.centered_panel(s, 320.0, h);
        let items = items
            .into_iter()
            .enumerate()
            .map(|(i, u)| {
                let y = panel.y + (74.0 + i as f32 * (bh + gap)) * s;
                (u, Rect::new(panel.x + 24.0 * s, y, panel.w - 48.0 * s, bh * s))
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
        let (s, _) = self.layout();
        let [_, it, ir, _] = self.insets;
        let sw = self.renderer.size().0 as f32;
        let b = HUD_BTN * s;
        let x = sw - ir - MARGIN * s - b;
        let mut out = vec![(Ui::Menu, Rect::new(x, it + MARGIN * s, b, b))];
        if !self.level.hint.is_empty() {
            out.push((Ui::Hint, Rect::new(x - GAP * s - b, it + MARGIN * s, b, b)));
        }
        out
    }

    /// Result banner after a level ends: panel, scale and buttons.
    pub(crate) fn result_layout(&self) -> Option<PanelLayout> {
        let outcome = self.world.outcome();
        if outcome == Outcome::Running || self.screen != Screen::Playing {
            return None;
        }
        let (s, _) = self.layout();
        let it = self.insets[1];
        let avail = self.bar_top() - it - 20.0 * s;
        let title_w = self.bold_font().map_or(0.0, |b| b.measure(self.result_title().0, 40.0));
        let w = (title_w + 80.0).max(580.0);
        let h = 22.0 + 40.0 + 12.0 + 22.0 + 6.0 + 18.0 + 22.0 + 54.0 + 22.0;
        let s = s.min(avail / h).min(self.safe_rect().w / (w + 20.0));
        let sw = self.renderer.size().0 as f32;
        let panel = Rect::new((sw - w * s) * 0.5, (it + self.bar_top() - h * s) * 0.5, w * s, h * s);
        let has_next = outcome == Outcome::Won && self.level_index + 1 < self.levels.len();
        let buttons: &[Ui] = if has_next { &[Ui::Next, Ui::Retry, Ui::Levels] } else { &[Ui::Retry, Ui::Levels] };
        let (bw, gap) = (160.0 * s, 14.0 * s);
        let total = buttons.len() as f32 * bw + (buttons.len() - 1) as f32 * gap;
        let x0 = panel.x + (panel.w - total) * 0.5;
        let y = panel.y + panel.h - (22.0 + 54.0) * s;
        let items = buttons.iter().enumerate().map(|(i, &u)| (u, Rect::new(x0 + i as f32 * (bw + gap), y, bw, 54.0 * s))).collect();
        Some(PanelLayout { s, panel, items })
    }

    /// Result banner title and color.
    pub(crate) fn result_title(&self) -> (&'static str, [f32; 4]) {
        let last = self.level_index + 1 >= self.levels.len();
        match self.world.outcome() {
            Outcome::Won if last => ("Every level complete", GOOD),
            Outcome::Won => ("Level complete", GOOD),
            _ => ("Not enough walkers saved", BAD),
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
                    let mut out = vec![(Ui::Back, l.back)];
                    out.extend(
                        l.cards.iter().enumerate().filter(|(_, r)| r.y + r.h > l.header_bottom).map(|(i, r)| (Ui::Card(i), *r)),
                    );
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
        if self.screen == Screen::Levels && self.overlay.is_none() {
            let l = self.levels_layout();
            if y >= l.header_bottom {
                return self.ui_items().into_iter().find(|(u, r)| matches!(u, Ui::Card(_)) && r.contains(x, y));
            }
            return l.back.contains(x, y).then_some((Ui::Back, l.back));
        }
        self.ui_items().into_iter().find(|(_, r)| r.contains(x, y))
    }
}
