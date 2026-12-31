//! Input routing: keys, mouse and touch, by screen and open panel.

use sim::{Job, Outcome, State};

use crate::ui::*;
use crate::{Button, Cue, Feedback, Game, Grab, Haptic, Key, MOUSE_ID, Touch, TouchPhase, Tune};

impl Game {
    pub fn key(&mut self, k: Key) {
        if self.pending.is_some() {
            return;
        }
        if k == Key::Mute {
            self.settings.muted = !self.settings.muted;
            self.save_settings();
            self.emit(Feedback::Haptic(Haptic::Selection));
            return;
        }
        if let Some(ov) = self.overlay {
            match (ov, k) {
                (Overlay::JobIntro, _) => self.activate(Ui::Dismiss),
                (_, Key::Menu) | (Overlay::Menu, Key::Pause) => self.back(),
                _ => {}
            }
            return;
        }
        match self.screen {
            Screen::Title => {
                if k == Key::NextLevel {
                    self.activate(Ui::Play);
                }
            }
            Screen::Levels => {
                match k {
                    Key::Menu => self.activate(Ui::Back),
                    Key::Job(n) => {
                        if let Some(&(first, _)) = group_runs(&self.levels).get(n) {
                            self.activate(Ui::World(first));
                        }
                    }
                    Key::NextLevel => {
                        let cards = self.levels_layout().cards;
                        let target = cards.iter().find(|(i, _)| self.unlocked(*i) && !self.cleared(*i));
                        self.activate(Ui::Card(target.map_or(self.map_first, |c| c.0)));
                    }
                    _ => {}
                }
            }
            Screen::Playing => self.play_key(k),
        }
    }

    /// Keys on the playing screen with no panel open.
    fn play_key(&mut self, k: Key) {
        if k == Key::Menu {
            self.overlay = Some(Overlay::Menu);
            self.emit(Feedback::Sound(Cue::Click));
            return;
        }
        if self.ready && !matches!(k, Key::Job(_)) {
            return self.start_level();
        }
        match k {
            Key::Pause => {
                self.paused = !self.paused;
                self.emit(Feedback::Sound(Cue::Click));
            }
            Key::FastForward => {
                self.speed = self.speed % 3 + 1;
                self.emit(Feedback::Sound(Cue::Click));
            }
            Key::Restart => {
                self.restart();
                self.emit(Feedback::Sound(Cue::Click));
            }
            Key::Job(n) => {
                // key n picks the nth card: the level's jobs in their usual order
                if let Some(j) = crate::hud::stocked_jobs(&self.level.job_stock).get(n).map(|&i| Job::ALL[i]) {
                    self.selected = j;
                    self.coach_card(j);
                    self.emit(Feedback::Sound(Cue::Select));
                    self.emit(Feedback::Haptic(Haptic::Selection));
                }
            }
            Key::Nuke => {
                if self.world.nuked || self.shown_outcome() != Outcome::Running {
                    return;
                }
                if self.time < self.nuke_armed_until {
                    self.world.nuke();
                    self.nuke_armed_until = 0.0;
                    self.start_shake(5.0, 0.25);
                    self.emit(Feedback::Sound(Cue::Nuke));
                    self.emit(Feedback::Haptic(Haptic::Heavy));
                } else {
                    self.nuke_armed_until = self.time + NUKE_CONFIRM_SECS;
                    self.emit(Feedback::Sound(Cue::Click));
                    self.emit(Feedback::Haptic(Haptic::Medium));
                }
            }
            Key::NextLevel if self.shown_outcome() == Outcome::Running => {
                if self.world.finish() {
                    self.emit(Feedback::Sound(Cue::Click));
                }
            }
            // the banner shows for a moment first, so a press meant for Finish does not skip it
            Key::NextLevel if self.seen_outcome == Outcome::Running || !self.result_ready() => {}
            Key::NextLevel => {
                let next = self.level_index + 1;
                if next < self.levels.len() && self.unlocked(next) {
                    self.play_level(next);
                } else if self.shown_outcome() == Outcome::Lost {
                    self.restart();
                }
            }
            Key::PrevLevel => {
                if self.level_index > 0 {
                    self.play_level(self.level_index - 1);
                }
            }
            Key::Mute | Key::Menu => {}
        }
    }

    /// Closes the top panel, or goes back one screen.
    fn back(&mut self) {
        match self.overlay {
            Some(Overlay::Settings) => {
                self.overlay = if self.screen == Screen::Playing { Some(Overlay::Menu) } else { None };
            }
            Some(Overlay::Menu) => self.overlay = None,
            Some(Overlay::JobIntro) => return self.activate(Ui::Dismiss),
            None if self.screen == Screen::Levels => self.screen = Screen::Title,
            None => return,
        }
        self.emit(Feedback::Sound(Cue::Click));
    }

    /// Runs the action of an interface item. Items that change the screen or restart the level
    /// fade out first; `update_motion` runs them when the screen is covered.
    fn activate(&mut self, item: Ui) {
        if self.pending.is_some() {
            return;
        }
        let fades = match item {
            Ui::Play | Ui::Levels | Ui::LevelSelect | Ui::Title | Ui::Retry | Ui::Restart => true,
            Ui::Back => self.overlay.is_none() && self.screen == Screen::Levels,
            Ui::Next => self.level_index + 1 < self.levels.len(),
            Ui::Card(i) => self.unlocked(i),
            _ => false,
        };
        if fades {
            self.emit(Feedback::Haptic(Haptic::Selection));
            self.emit(Feedback::Sound(Cue::Click));
            self.pending = Some((item, self.time));
            return;
        }
        self.run(item);
    }

    /// Ends a screen change once the fade-out covers the screen. Also notes panel and screen
    /// changes for their opening motion.
    pub(crate) fn update_motion(&mut self) {
        if let Some((item, t0)) = self.pending
            && self.time - t0 >= crate::anim::FADE_OUT_SECS
        {
            self.pending = None;
            // the press already clicked
            let n = self.feedback.len();
            self.run(item);
            let mut k = n;
            while k < self.feedback.len() {
                if matches!(self.feedback[k], Feedback::Sound(Cue::Click) | Feedback::Haptic(Haptic::Selection)) {
                    self.feedback.remove(k);
                } else {
                    k += 1;
                }
            }
            self.fade_in_at = self.time;
        }
        if self.overlay != self.overlay_seen {
            if self.overlay.is_some() {
                self.overlay_since = self.time;
            }
            self.overlay_seen = self.overlay;
        }
        if self.screen != self.screen_seen {
            if self.screen == Screen::Levels && !self.levels_staggered {
                self.levels_since = self.time;
                self.levels_staggered = true;
            }
            self.screen_seen = self.screen;
        }
    }

    fn run(&mut self, item: Ui) {
        self.emit(Feedback::Haptic(Haptic::Selection));
        match item {
            Ui::Play => {
                match (0..self.levels.len()).find(|&i| !self.cleared(i)) {
                    Some(i) => self.play_level(i),
                    None => self.screen = Screen::Levels,
                }
                self.emit(Feedback::Sound(Cue::Click));
            }
            Ui::Levels | Ui::LevelSelect => {
                let from_game = self.screen == Screen::Playing;
                self.screen = Screen::Levels;
                self.overlay = None;
                let index = if from_game { self.level_index } else {
                    (0..self.levels.len()).find(|&i| !self.cleared(i)).unwrap_or(self.level_index)
                };
                self.map_first = group_runs(&self.levels).into_iter().find(|&(_, last)| index <= last).unwrap().0;
                self.levels_since = self.time;
                if from_game {
                    self.play_music(Tune::Title);
                }
                self.emit(Feedback::Sound(Cue::Click));
            }
            Ui::Settings => {
                self.overlay = Some(Overlay::Settings);
                self.emit(Feedback::Sound(Cue::Click));
            }
            Ui::Back | Ui::Done => self.back(),
            Ui::World(first) => {
                if first != self.map_first {
                    self.map_first = first;
                    self.levels_since = self.time;
                    self.emit(Feedback::Sound(Cue::Click));
                }
            }
            Ui::Card(i) => {
                if self.unlocked(i) {
                    self.play_level(i);
                    self.emit(Feedback::Sound(Cue::Click));
                } else {
                    self.emit(Feedback::Sound(Cue::Denied));
                    self.emit(Feedback::Haptic(Haptic::Error));
                }
            }
            Ui::Music | Ui::Effects => {}
            Ui::Mute => {
                self.settings.muted = !self.settings.muted;
                self.save_settings();
                self.emit(Feedback::Sound(Cue::Click));
            }
            Ui::Motion => {
                self.settings.reduce_motion = !self.settings.reduce_motion;
                self.save_settings();
                self.emit(Feedback::Sound(Cue::Click));
            }
            Ui::Menu => {
                self.overlay = Some(Overlay::Menu);
                self.emit(Feedback::Sound(Cue::Click));
            }
            Ui::Hint => {
                self.hint_open = !self.hint_open;
                self.emit(Feedback::Sound(Cue::Click));
            }
            Ui::Fit => {
                self.toggle_fit();
                self.emit(Feedback::Sound(Cue::Click));
            }
            Ui::Resume => self.back(),
            Ui::Nuke => {
                // first press arms, a second within a few seconds fires and closes the menu
                self.play_key(Key::Nuke);
                if self.world.nuked {
                    self.overlay = None;
                    self.paused = false;
                }
            }
            Ui::Restart | Ui::Retry => {
                self.overlay = None;
                self.restart();
                self.emit(Feedback::Sound(Cue::Click));
            }
            Ui::Title => {
                self.screen = Screen::Title;
                self.overlay = None;
                self.play_music(Tune::Title);
                self.emit(Feedback::Sound(Cue::Click));
            }
            Ui::Next => {
                let next = self.level_index + 1;
                if next < self.levels.len() {
                    self.play_level(next);
                }
                self.emit(Feedback::Sound(Cue::Click));
            }
            Ui::Dismiss => {
                if !self.intro_queue.is_empty() {
                    let job = self.intro_queue.remove(0);
                    if !self.progress.seen_jobs.iter().any(|k| k == job.key()) {
                        self.progress.seen_jobs.push(job.key().to_string());
                        self.save_progress();
                    }
                }
                if self.intro_queue.is_empty() {
                    self.overlay = None;
                }
                self.emit(Feedback::Sound(Cue::Click));
            }
        }
    }

    pub(crate) fn turn_map(&mut self, delta: isize) {
        let groups = group_runs(&self.levels);
        let i = groups.iter().position(|g| g.0 == self.map_first).unwrap_or(0);
        if let Some(&(first, _)) = groups.get(i.wrapping_add_signed(delta)) {
            self.activate(Ui::World(first));
        }
    }

    /// True when presses go to menus and panels only, not to the playfield.
    fn modal(&self) -> bool {
        self.overlay.is_some() || self.screen != Screen::Playing
    }

    /// Starts a grab when (x, y) hits an interface item, or always while a menu screen or panel is up.
    fn press_ui(&mut self, id: u64, x: f32, y: f32) -> bool {
        let hit = self.hit_ui(x, y).map(|(u, _)| u);
        // the result buttons wait a moment, so a tap meant for a walker does not skip the banner
        let fresh_result = !self.result_ready();
        let hit = hit.filter(|u| !(fresh_result && matches!(u, Ui::Next | Ui::Retry | Ui::Levels | Ui::Title) && self.screen == Screen::Playing));
        if hit.is_none() && !self.modal() {
            return false;
        }
        self.grab = Some(Grab { id, item: hit, start: (x, y), moved: false });
        if let Some(u) = hit.filter(|u| u.is_slider()) {
            self.set_slider(u, x);
        }
        true
    }

    fn drag_ui(&mut self, x: f32, y: f32) {
        let slop = TAP_SLOP * self.menu_scale();
        let Some(g) = self.grab.as_mut() else { return };
        if !g.moved && ((x - g.start.0).powi(2) + (y - g.start.1).powi(2)).sqrt() > slop {
            g.moved = true;
        }
        if let Some(u) = g.item.filter(|u| u.is_slider()) {
            self.set_slider(u, x);
        }
    }

    fn release_ui(&mut self, x: f32, y: f32, ok: bool) {
        let Some(g) = self.grab.take() else { return };
        if ok && g.moved && self.screen == Screen::Levels && self.overlay.is_none() {
            let dx = x - g.start.0;
            if dx.abs() > 48.0 * self.menu_scale() && dx.abs() > (y - g.start.1).abs() {
                self.turn_map(if dx > 0.0 { -1 } else { 1 });
            }
            return;
        }
        if let Some(u) = g.item {
            self.released = Some((u, self.time));
        }
        match g.item {
            Some(u) if u.is_slider() => {
                self.save_settings();
                if u == Ui::Effects {
                    self.emit(Feedback::Sound(Cue::Select));
                }
            }
            Some(u) if ok && !g.moved && self.hit_ui(x, y).is_some_and(|(h, _)| h == u) => self.activate(u),
            _ => {}
        }
    }

    fn set_slider(&mut self, item: Ui, x: f32) {
        let l = self.settings_layout();
        let Some((_, r)) = l.items.iter().find(|(u, _)| *u == item) else { return };
        let (tx, tw, _) = Self::slider_track(*r, l.s);
        let v = ((x - tx) / tw.max(1.0)).clamp(0.0, 1.0);
        let v = (v * 20.0).round() / 20.0;
        match item {
            Ui::Music => self.settings.music = v,
            Ui::Effects => self.settings.effects = v,
            _ => {}
        }
    }

    pub fn pointer(&self) -> (f32, f32) {
        self.pointer
    }

    /// Mouse moved. Touch input uses `touch` instead.
    pub fn pointer_moved(&mut self, x: f32, y: f32) {
        if self.grab.is_some_and(|g| g.id == MOUSE_ID) {
            self.drag_ui(x, y);
        }
        if let Some((px, py)) = self.mouse_pan {
            self.pan(x - px, y - py);
            self.mouse_pan = Some((x, y));
        }
        self.pointer = (x, y);
        self.pointer_is_touch = false;
    }

    /// Mouse button pressed. Primary selects; secondary drags the view.
    pub fn pointer_down(&mut self, x: f32, y: f32, button: Button) {
        self.pointer = (x, y);
        self.pointer_is_touch = false;
        if self.pending.is_some() {
            return;
        }
        match button {
            Button::Primary => {
                // a release lost outside the window leaves a stale grab behind
                if self.grab.is_some_and(|g| g.id == MOUSE_ID) {
                    self.grab = None;
                }
                if self.grab.is_some() || self.press_ui(MOUSE_ID, x, y) {
                    return;
                }
                if self.press_control(x, y).is_none() {
                    self.tap(x, y, false);
                }
            }
            Button::Secondary if !self.modal() => self.mouse_pan = Some((x, y)),
            Button::Secondary => {}
        }
    }

    pub fn pointer_up(&mut self, x: f32, y: f32, button: Button) {
        match button {
            Button::Primary if self.grab.is_some_and(|g| g.id == MOUSE_ID) => self.release_ui(x, y, true),
            Button::Primary => {}
            Button::Secondary => self.mouse_pan = None,
        }
    }

    /// Mouse wheel or trackpad: positive `steps` zooms in around (x, y), or scrolls the level list up.
    pub fn scroll(&mut self, steps: f32, x: f32, y: f32) {
        if self.overlay.is_some() {
            return;
        }
        match self.screen {
            Screen::Title => {}
            Screen::Levels => {
                if steps.abs() > 0.01 && self.time - self.levels_since > 0.24 {
                    self.turn_map(if steps > 0.0 { -1 } else { 1 });
                }
            }
            Screen::Playing => self.zoom_at(1.15f32.powf(steps), x, y),
        }
    }

    /// Touch input. One finger taps or pans, two fingers pinch to zoom.
    pub fn touch(&mut self, id: u64, phase: TouchPhase, x: f32, y: f32) {
        self.pointer = (x, y);
        self.pointer_is_touch = true;
        self.set_touch_ui(true);
        if self.pending.is_some() && phase == TouchPhase::Start {
            return;
        }
        let slop = TAP_SLOP * self.play_scale();
        // a new first finger while a grab is held means its release was lost
        if phase == TouchPhase::Start && self.touches.is_empty() && self.grab.is_some_and(|g| g.id != id) {
            self.grab = None;
        }
        if let Some(g) = self.grab {
            // a menu grab owns the screen until its finger lifts; other fingers are ignored
            if g.id == id {
                match phase {
                    TouchPhase::Start => {}
                    TouchPhase::Move => self.drag_ui(x, y),
                    TouchPhase::End => self.release_ui(x, y, true),
                    TouchPhase::Cancel => self.release_ui(x, y, false),
                }
            }
            return;
        }
        match phase {
            TouchPhase::Start => {
                if self.touches.is_empty() && self.press_ui(id, x, y) {
                    return;
                }
                if self.modal() {
                    return;
                }
                let ctrl = if self.touches.is_empty() { self.press_control(x, y) } else { None };
                if let Some(Ctrl::Job(i)) = ctrl {
                    self.long_press = Some((id, i, self.time));
                }
                self.touches.push(Touch { id, start: (x, y), last: (x, y), moved: false, consumed: ctrl.is_some() });
                if self.touches.len() == 2 {
                    for t in &mut self.touches {
                        t.moved = true;
                    }
                    self.long_press = None;
                    self.pinch = Some((self.touch_spread(), self.view_zoom()));
                }
            }
            TouchPhase::Move => {
                let Some(i) = self.touches.iter().position(|t| t.id == id) else { return };
                let (lx, ly) = self.touches[i].last;
                self.touches[i].last = (x, y);
                if self.touches.len() == 1 {
                    let t = &mut self.touches[i];
                    let (sx, sy) = t.start;
                    if !t.moved && ((x - sx).powi(2) + (y - sy).powi(2)).sqrt() > slop {
                        t.moved = true;
                        self.long_press = None;
                    }
                    let t = &self.touches[i];
                    if t.moved && !t.consumed {
                        self.pan(x - lx, y - ly);
                    }
                } else if let Some((d0, z0)) = self.pinch {
                    let d = self.touch_spread();
                    let (mx, my) = self.touch_mid();
                    if d0 > 1.0 {
                        let factor = (z0 * d / d0) / self.view_zoom();
                        self.zoom_at(factor, mx, my);
                    }
                    // two-finger drag pans too
                    let n = self.touches.len() as f32;
                    self.pan((x - lx) / n, (y - ly) / n);
                }
            }
            TouchPhase::End | TouchPhase::Cancel => {
                if self.long_press.is_some_and(|(lid, _, _)| lid == id) {
                    self.long_press = None;
                }
                let Some(i) = self.touches.iter().position(|t| t.id == id) else { return };
                let t = self.touches.remove(i);
                if phase == TouchPhase::End && self.touches.is_empty() && !t.moved && !t.consumed {
                    self.tap(x, y, true);
                }
                if self.touches.len() < 2 {
                    self.pinch = None;
                }
            }
        }
    }

    fn touch_spread(&self) -> f32 {
        match self.touches.as_slice() {
            [a, b, ..] => ((a.last.0 - b.last.0).powi(2) + (a.last.1 - b.last.1).powi(2)).sqrt(),
            _ => 0.0,
        }
    }

    fn touch_mid(&self) -> (f32, f32) {
        match self.touches.as_slice() {
            [a, b, ..] => ((a.last.0 + b.last.0) * 0.5, (a.last.1 + b.last.1) * 0.5),
            _ => self.pointer,
        }
    }

    /// Handles a press on a bottom bar control. Returns the control that was hit.
    fn press_control(&mut self, x: f32, y: f32) -> Option<Ctrl> {
        let (c, _) = self.controls().into_iter().find(|(_, r)| r.contains(x, y))?;
        match c {
            Ctrl::Job(i) => {
                let slot = crate::hud::stocked_jobs(&self.level.job_stock).iter().position(|&j| j == i).unwrap_or(0);
                self.play_key(Key::Job(slot))
            }
            _ if self.ready => self.start_level(),
            Ctrl::Pause => self.play_key(Key::Pause),
            Ctrl::Speed => self.play_key(Key::FastForward),
            Ctrl::Nuke => self.play_key(Key::Nuke),
            Ctrl::Restart => self.play_key(Key::Restart),
        }
        if !matches!(c, Ctrl::Job(_)) {
            self.emit(Feedback::Haptic(Haptic::Selection));
        }
        Some(c)
    }

    /// A tap or click on the playfield.
    fn tap(&mut self, x: f32, y: f32, touch: bool) {
        if y >= self.bar_top() {
            return;
        }
        if self.ready {
            return self.start_level();
        }
        if self.world.can_finish() && self.finish_rect().is_some_and(|r| r.contains(x, y)) {
            return self.play_key(Key::NextLevel);
        }
        if self.shown_outcome() != Outcome::Running {
            return;
        }
        self.tap_highlight_until = self.time + 0.5;
        let Some(i) = self.walker_at(x, y, touch) else {
            // two taps on empty playfield switch between the whole level and the close view
            let reach = 40.0 * self.play_scale();
            let double = self
                .empty_tap
                .is_some_and(|(t0, x0, y0)| self.time - t0 < DOUBLE_TAP_SECS && (x - x0).hypot(y - y0) < reach);
            if double {
                self.empty_tap = None;
                self.toggle_fit();
                self.emit(Feedback::Sound(Cue::Click));
            } else {
                self.empty_tap = Some((self.time, x, y));
                let (wx, wy) = Self::to_world(&self.camera(), x, y);
                self.marks.push(crate::juice::Mark { kind: crate::juice::MarkKind::Miss, x: wx, y: wy, t0: self.time });
            }
            return;
        };
        self.empty_tap = None;
        if self.world.walkers[i].state == State::Stopping {
            // with the Stopper card one tap releases; with another card a second tap confirms,
            // so a near miss does not free the crowd
            let asked = self.release_ask.is_some_and(|(j, t0)| j == i && self.time - t0 < RELEASE_ASK_SECS);
            if self.selected == Job::Stop || asked {
                self.release_ask = None;
                if self.world.release(i) {
                    self.emit(Feedback::Sound(Cue::Release));
                    self.emit(Feedback::Haptic(Haptic::Light));
                } else {
                    self.emit(Feedback::Sound(Cue::Denied));
                    self.emit(Feedback::Haptic(Haptic::Error));
                }
            } else {
                self.release_ask = Some((i, self.time));
                self.emit(Feedback::Sound(Cue::Select));
                self.emit(Feedback::Haptic(Haptic::Selection));
            }
            return;
        }
        self.release_ask = None;
        let job = self.selected;
        if self.world.assign(i, job) {
            self.hint_open = false;
            self.mark_assign(i, job);
            self.coach_assigned(i, job);
            self.emit(Feedback::Sound(if job == Job::Stop { Cue::Stop } else { Cue::Assign }));
            self.emit(Feedback::Haptic(Haptic::Light));
        } else {
            self.denied = Some((i, self.time));
            self.emit(Feedback::Sound(Cue::Denied));
            self.emit(Feedback::Haptic(Haptic::Error));
        }
    }
}
