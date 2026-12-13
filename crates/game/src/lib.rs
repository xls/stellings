//! Platform-neutral game layer. Shells feed it a wgpu surface, input events and frame ticks,
//! and drain feedback events (sound, music, haptics) each frame.

use render::{Camera, Quad, Renderer, Space};
use sim::{Job, Level, Outcome, State, Walker, World, walker};

pub mod feedback;
pub mod sound;
pub mod sprites;
pub mod text;

pub use feedback::{Cue, Feedback, Haptic, Tune};
pub use render;
pub use sprites::Sprites;
pub use text::Font;

const STEP_SECS: f64 = 1.0 / sim::TICK_RATE as f64;

// Interface metrics in logical pixels, multiplied by the interface scale.
const BAR_H: f32 = 108.0;
const SLOT_W: f32 = 78.0;
const SLOT_H: f32 = 88.0;
const CTRL_W: f32 = 70.0;
const CTRL_ROW_H: f32 = 64.0;
const GAP: f32 = 8.0;
const MARGIN: f32 = 10.0;
const RADIUS: f32 = 12.0;
/// Extra picking reach around a walker, in logical pixels.
const PICK_MOUSE: f32 = 6.0;
const PICK_TOUCH: f32 = 22.0;
/// A touch that moves further than this, in logical pixels, pans instead of tapping.
const TAP_SLOP: f32 = 12.0;
const MAX_VIEW_ZOOM: f32 = 6.0;
const NUKE_CONFIRM_SECS: f64 = 2.5;

const PANEL: [f32; 4] = [0.08, 0.09, 0.15, 0.94];
const CARD: [f32; 4] = [0.16, 0.18, 0.27, 1.0];
const CARD_HOVER: [f32; 4] = [0.22, 0.25, 0.37, 1.0];
const ACCENT: [f32; 4] = [1.0, 0.80, 0.30, 1.0];
const TEXT: [f32; 4] = [0.95, 0.96, 1.0, 1.0];
const MUTED: [f32; 4] = [0.60, 0.64, 0.76, 1.0];
const DARK: [f32; 4] = [0.07, 0.07, 0.10, 1.0];
const GOOD: [f32; 4] = [0.40, 0.90, 0.55, 1.0];
const BAD: [f32; 4] = [0.96, 0.42, 0.42, 1.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Primary,
    Secondary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchPhase {
    Start,
    Move,
    End,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Pause,
    FastForward,
    Restart,
    Job(usize),
    /// First press arms, second press within a few seconds fires.
    Nuke,
    /// Next level when the level is over; Finish when the quota is met.
    NextLevel,
    PrevLevel,
    /// Toggles all sound.
    Mute,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ctrl {
    Job(usize),
    Pause,
    Speed,
    Nuke,
    Restart,
}

#[derive(Clone, Copy, Debug, Default)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
    fn grow(&self, d: f32) -> Rect {
        Rect::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }
}

struct Touch {
    id: u64,
    start: (f32, f32),
    last: (f32, f32),
    /// Moved past the tap slop, or part of a pinch: no tap on release.
    moved: bool,
    /// Started on an interface control, which already handled it.
    consumed: bool,
}

struct Particle {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    life: f32,
    max: f32,
    size: f32,
    color: [f32; 3],
}

/// What the observer remembers about a walker between ticks.
#[derive(Clone, Copy)]
struct Seen {
    state: State,
    x: i32,
    y: i32,
    fuse_secs: Option<u16>,
}

pub struct Game {
    renderer: Renderer,
    levels: Vec<Level>,
    level_index: usize,
    level: Level,
    world: World,
    selected: Job,
    paused: bool,
    fast: bool,
    acc: f64,
    /// Seconds since start, real time.
    time: f64,
    pointer: (f32, f32),
    pointer_is_touch: bool,
    /// Show the walker highlight at the last tap until this time.
    tap_highlight_until: f64,
    terrain_full_upload: bool,
    quads: Vec<Quad>,
    sprites: Option<Sprites>,
    font: Option<Font>,
    /// Heavier font for titles and numbers; falls back to `font`.
    bold: Option<Font>,
    ui_scale: f32,
    /// Safe area insets in physical pixels: left, top, right, bottom.
    insets: [f32; 4],
    sprite_page_base: Option<usize>,
    /// Player zoom on top of the fit-to-screen zoom, 1 = whole level visible.
    view_zoom: f32,
    /// World point at the center of the view.
    view_center: Option<(f32, f32)>,
    touches: Vec<Touch>,
    pinch: Option<(f32, f32)>,
    mouse_pan: Option<(f32, f32)>,
    nuke_armed_until: f64,
    /// Time the current result banner appeared; taps right after it are ignored.
    outcome_since: f64,
    muted: bool,
    feedback: Vec<Feedback>,
    seen: Vec<Seen>,
    seen_springs: usize,
    seen_outcome: Outcome,
    particles: Vec<Particle>,
    rng: u32,
}

impl Game {
    pub async fn create(
        instance: &render::wgpu::Instance,
        surface: render::wgpu::Surface<'static>,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let renderer = Renderer::new(instance, surface, width, height).await?;
        let level = Level::first_slice();
        Ok(Self {
            renderer,
            levels: vec![level.clone()],
            level_index: 0,
            world: World::new(level.clone()),
            level,
            selected: Job::Dig,
            paused: false,
            fast: false,
            acc: 0.0,
            time: 0.0,
            pointer: (-1.0, -1.0),
            pointer_is_touch: false,
            tap_highlight_until: 0.0,
            terrain_full_upload: true,
            quads: Vec::new(),
            sprites: None,
            font: None,
            bold: None,
            ui_scale: 1.0,
            insets: [0.0; 4],
            sprite_page_base: None,
            view_zoom: 1.0,
            view_center: None,
            touches: Vec::new(),
            pinch: None,
            mouse_pan: None,
            nuke_armed_until: 0.0,
            outcome_since: 0.0,
            muted: false,
            feedback: Vec::new(),
            seen: Vec::new(),
            seen_springs: 0,
            seen_outcome: Outcome::Running,
            particles: Vec::new(),
            rng: 0x9e37_79b9,
        })
    }

    // ---- setup ----

    /// Loads or reloads the sprite atlas pages, each a (json, png bytes) pair.
    /// Without sprites the game draws placeholder shapes.
    pub fn load_sprites(&mut self, pages: &[(&str, &[u8])]) -> Result<(), String> {
        match self.sprite_page_base {
            Some(base) => self.renderer.truncate_pages(base),
            None => self.sprite_page_base = Some(self.renderer.page_count()),
        }
        self.sprites = None;
        self.sprites = Some(Sprites::load(&mut self.renderer, pages)?);
        Ok(())
    }

    /// Loads the interface font (TrueType or OpenType bytes). Load it before the sprites.
    pub fn load_font(&mut self, ttf: &[u8]) -> Result<(), String> {
        if self.sprite_page_base.is_some() {
            return Err("load the font before the sprites".into());
        }
        self.font = Some(Font::load(&mut self.renderer, ttf)?);
        Ok(())
    }

    /// Loads the bold font for titles and numbers. Optional. Load it before the sprites.
    pub fn load_bold_font(&mut self, ttf: &[u8]) -> Result<(), String> {
        if self.sprite_page_base.is_some() {
            return Err("load the bold font before the sprites".into());
        }
        self.bold = Some(Font::load(&mut self.renderer, ttf)?);
        Ok(())
    }

    fn bold_font(&self) -> Option<&Font> {
        self.bold.as_ref().or(self.font.as_ref())
    }

    /// Loads level files (JSON text) in play order and starts the first one.
    /// Returns the number loaded. Invalid files are an error, naming the file index.
    pub fn load_levels(&mut self, jsons: &[&str]) -> Result<usize, String> {
        let levels =
            jsons.iter().enumerate().map(|(i, j)| Level::from_json(j).map_err(|e| format!("level {i}: {e}"))).collect::<Result<Vec<_>, _>>()?;
        if levels.is_empty() {
            return Err("no levels".into());
        }
        self.levels = levels;
        self.select_level(0);
        Ok(self.levels.len())
    }

    pub fn level_count(&self) -> usize {
        self.levels.len()
    }

    pub fn level_index(&self) -> usize {
        self.level_index
    }

    pub fn select_level(&mut self, index: usize) {
        self.level_index = index.min(self.levels.len() - 1);
        self.level = self.levels[self.level_index].clone();
        self.view_zoom = 1.0;
        self.view_center = None;
        // every level starts at normal speed, unpaused
        self.fast = false;
        self.paused = false;
        self.restart();
    }

    /// Physical pixels per logical pixel, from the platform.
    pub fn set_ui_scale(&mut self, scale: f32) {
        self.ui_scale = scale.clamp(0.5, 4.0);
    }

    /// Safe area insets in physical pixels (left, top, right, bottom): notches, rounded corners, hinges.
    pub fn set_safe_area(&mut self, left: f32, top: f32, right: f32, bottom: f32) {
        self.insets = [left.max(0.0), top.max(0.0), right.max(0.0), bottom.max(0.0)];
    }

    /// New surface size, also on rotation and fold changes. The view keeps its world center.
    pub fn resize(&mut self, width: u32, height: u32) {
        self.renderer.resize(width, height);
    }

    /// Sounds, music and haptics requested since the last call.
    pub fn drain_feedback(&mut self) -> Vec<Feedback> {
        std::mem::take(&mut self.feedback)
    }

    fn emit(&mut self, f: Feedback) {
        if !self.feedback.contains(&f) {
            self.feedback.push(f);
        }
    }

    pub fn restart(&mut self) {
        self.world = World::new(self.level.clone());
        self.terrain_full_upload = true;
        self.acc = 0.0;
        self.seen.clear();
        self.seen_springs = 0;
        self.seen_outcome = Outcome::Running;
        self.particles.clear();
        self.nuke_armed_until = 0.0;
        if let Some(j) = Job::ALL.iter().find(|j| self.world.job_stock[**j as usize] > 0) {
            self.selected = *j;
        }
        self.feedback.retain(|f| !matches!(f, Feedback::Music(_)));
        self.feedback.push(Feedback::Music(Tune::Level((self.level_index % 10) as u8)));
    }

    /// True when the player muted all sound. Shells apply it to the audio mixer.
    pub fn muted(&self) -> bool {
        self.muted
    }

    // ---- input ----

    pub fn key(&mut self, k: Key) {
        match k {
            Key::Pause => {
                self.paused = !self.paused;
                self.emit(Feedback::Sound(Cue::Click));
            }
            Key::FastForward => {
                self.fast = !self.fast;
                self.emit(Feedback::Sound(Cue::Click));
            }
            Key::Restart => {
                self.restart();
                self.emit(Feedback::Sound(Cue::Click));
            }
            Key::Job(i) => {
                if let Some(j) = Job::ALL.get(i) {
                    self.selected = *j;
                    self.emit(Feedback::Sound(Cue::Select));
                    self.emit(Feedback::Haptic(Haptic::Selection));
                }
            }
            Key::Nuke => {
                if self.world.nuked || self.world.outcome() != Outcome::Running {
                    return;
                }
                if self.time < self.nuke_armed_until {
                    self.world.nuke();
                    self.nuke_armed_until = 0.0;
                    self.emit(Feedback::Sound(Cue::Nuke));
                    self.emit(Feedback::Haptic(Haptic::Heavy));
                } else {
                    self.nuke_armed_until = self.time + NUKE_CONFIRM_SECS;
                    self.emit(Feedback::Sound(Cue::Click));
                    self.emit(Feedback::Haptic(Haptic::Medium));
                }
            }
            Key::Mute => {
                self.muted = !self.muted;
                self.emit(Feedback::Haptic(Haptic::Selection));
            }
            Key::NextLevel if self.world.outcome() == Outcome::Running => {
                if self.world.finish() {
                    self.emit(Feedback::Sound(Cue::Click));
                }
            }
            Key::NextLevel => {
                if self.level_index + 1 < self.levels.len() {
                    self.select_level(self.level_index + 1);
                }
            }
            Key::PrevLevel => {
                if self.level_index > 0 {
                    self.select_level(self.level_index - 1);
                }
            }
        }
    }

    pub fn pointer(&self) -> (f32, f32) {
        self.pointer
    }

    /// Mouse moved. Touch input uses `touch` instead.
    pub fn pointer_moved(&mut self, x: f32, y: f32) {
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
        match button {
            Button::Primary => {
                if !self.press_control(x, y) {
                    self.tap(x, y, false);
                }
            }
            Button::Secondary => self.mouse_pan = Some((x, y)),
        }
    }

    pub fn pointer_up(&mut self, _x: f32, _y: f32, button: Button) {
        if button == Button::Secondary {
            self.mouse_pan = None;
        }
    }

    /// Mouse wheel or trackpad zoom: positive `steps` zooms in around (x, y).
    pub fn scroll(&mut self, steps: f32, x: f32, y: f32) {
        self.zoom_at(1.15f32.powf(steps), x, y);
    }

    /// Touch input. One finger taps or pans, two fingers pinch to zoom.
    pub fn touch(&mut self, id: u64, phase: TouchPhase, x: f32, y: f32) {
        self.pointer = (x, y);
        self.pointer_is_touch = true;
        let slop = TAP_SLOP * self.layout().0;
        match phase {
            TouchPhase::Start => {
                let consumed = self.touches.is_empty() && self.press_control(x, y);
                self.touches.push(Touch { id, start: (x, y), last: (x, y), moved: false, consumed });
                if self.touches.len() == 2 {
                    for t in &mut self.touches {
                        t.moved = true;
                    }
                    self.pinch = Some((self.touch_spread(), self.view_zoom));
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
                    }
                    if t.moved && !t.consumed {
                        self.pan(x - lx, y - ly);
                    }
                } else if let Some((d0, z0)) = self.pinch {
                    let d = self.touch_spread();
                    let (mx, my) = self.touch_mid();
                    if d0 > 1.0 {
                        let factor = (z0 * d / d0) / self.view_zoom;
                        self.zoom_at(factor, mx, my);
                    }
                    // two-finger drag pans too
                    let n = self.touches.len() as f32;
                    self.pan((x - lx) / n, (y - ly) / n);
                }
            }
            TouchPhase::End | TouchPhase::Cancel => {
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

    /// Handles a press on an interface control. Returns true when one was hit.
    fn press_control(&mut self, x: f32, y: f32) -> bool {
        let Some((c, _)) = self.controls().into_iter().find(|(_, r)| r.contains(x, y)) else {
            return false;
        };
        match c {
            Ctrl::Job(i) => self.key(Key::Job(i)),
            Ctrl::Pause => self.key(Key::Pause),
            Ctrl::Speed => self.key(Key::FastForward),
            Ctrl::Nuke => self.key(Key::Nuke),
            Ctrl::Restart => self.key(Key::Restart),
        }
        if !matches!(c, Ctrl::Job(_)) {
            self.emit(Feedback::Haptic(Haptic::Selection));
        }
        true
    }

    /// A tap or click on the playfield.
    fn tap(&mut self, x: f32, y: f32, touch: bool) {
        if y >= self.bar_top() {
            return;
        }
        if self.world.can_finish() && self.finish_rect().is_some_and(|r| r.contains(x, y)) {
            return self.key(Key::NextLevel);
        }
        let outcome = self.world.outcome();
        if outcome != Outcome::Running && self.time - self.outcome_since < 0.6 {
            return;
        }
        match outcome {
            Outcome::Running => {}
            Outcome::Won => return self.key(if self.level_index + 1 < self.levels.len() { Key::NextLevel } else { Key::Restart }),
            Outcome::Lost => return self.key(Key::Restart),
        }
        self.tap_highlight_until = self.time + 0.8;
        let Some(i) = self.walker_at(x, y, touch) else { return };
        if self.world.walkers[i].state == State::Stopping {
            // only release with the Stopper card selected, so a near miss does not free the crowd
            if self.selected == Job::Stop && self.world.release(i) {
                self.emit(Feedback::Sound(Cue::Release));
                self.emit(Feedback::Haptic(Haptic::Light));
            }
            return;
        }
        let job = self.selected;
        if self.world.assign(i, job) {
            self.emit(Feedback::Sound(if job == Job::Stop { Cue::Stop } else { Cue::Assign }));
            self.emit(Feedback::Haptic(Haptic::Light));
        } else {
            self.emit(Feedback::Sound(Cue::Denied));
            self.emit(Feedback::Haptic(Haptic::Error));
        }
    }

    // ---- frame ----

    /// Advances the simulation by real time `dt` seconds and draws one frame.
    pub fn frame(&mut self, dt: f64) {
        let dt = dt.clamp(0.0, 0.25);
        self.time += dt;
        let speed = if self.fast { 3.0 } else { 1.0 };
        if !self.paused {
            self.acc += dt * speed;
            while self.acc >= STEP_SECS {
                self.world.step();
                self.observe();
                self.acc -= STEP_SECS;
            }
            self.update_particles(dt as f32 * speed as f32);
        }
        self.upload_terrain();
        let cam = self.camera();
        let mut q = std::mem::take(&mut self.quads);
        q.clear();
        self.draw_world(&mut q, &cam);
        self.draw_ui(&mut q, &cam);
        self.renderer.render(cam, &q, [0.03, 0.04, 0.08, 1.0]);
        self.quads = q;
    }

    /// Compares the world with the last tick and turns changes into feedback and particles.
    fn observe(&mut self) {
        let mut out = Vec::new();
        let mut bursts = Vec::new();
        let mut countdown = false;
        for (i, w) in self.world.walkers.iter().enumerate() {
            let fuse_secs = w.fuse.map(|f| f.div_ceil(30));
            let now = Seen { state: w.state, x: w.x, y: w.y, fuse_secs };
            let Some(old) = self.seen.get(i).copied() else {
                // no spawn sound: a cue every couple of seconds wore on players
                self.seen.push(now);
                continue;
            };
            self.seen[i] = now;
            if std::mem::discriminant(&old.state) != std::mem::discriminant(&w.state) {
                match w.state {
                    State::Splat { .. } => {
                        out.push(Feedback::Sound(Cue::Splat));
                        out.push(Feedback::Haptic(Haptic::Light));
                    }
                    State::Vanishing { .. } => out.push(Feedback::Sound(Cue::Drown)),
                    State::Exploding { .. } => {
                        out.push(Feedback::Sound(Cue::Explode));
                        out.push(Feedback::Haptic(Haptic::Light));
                        bursts.push((w.x, w.y));
                    }
                    State::Exiting { .. } => out.push(Feedback::Sound(Cue::Saved)),
                    State::Shrug { .. } => out.push(Feedback::Sound(Cue::Shrug)),
                    State::Gliding => out.push(Feedback::Sound(Cue::GlideOpen)),
                    State::ClimbOver { .. } => out.push(Feedback::Sound(Cue::ClimbOver)),
                    State::Launched { .. } => out.push(Feedback::Sound(Cue::SpringLaunch)),
                    State::Frozen => {
                        out.push(Feedback::Sound(Cue::Freeze));
                        out.push(Feedback::Haptic(Haptic::Medium));
                    }
                    _ => {}
                }
            } else {
                match (old.state, w.state) {
                    (State::Digging { .. }, State::Digging { .. }) if old.y != w.y => out.push(Feedback::Sound(Cue::Dig)),
                    (State::Tunneling { .. }, State::Tunneling { .. }) if old.x != w.x && w.x % 3 == 0 => {
                        out.push(Feedback::Sound(Cue::Tunnel))
                    }
                    (State::Building { planks: a, .. }, State::Building { planks: b, .. }) if b < a => {
                        out.push(Feedback::Sound(Cue::Plank))
                    }
                    _ => {}
                }
            }
            if fuse_secs.is_some() && fuse_secs != old.fuse_secs {
                countdown = true;
            }
        }
        if countdown {
            out.push(Feedback::Sound(Cue::Countdown));
        }
        if self.world.springs.len() > self.seen_springs {
            out.push(Feedback::Sound(Cue::SpringPlace));
        }
        self.seen_springs = self.world.springs.len();
        let outcome = self.world.outcome();
        if outcome != self.seen_outcome {
            match outcome {
                Outcome::Won => {
                    out.push(Feedback::Music(Tune::Win));
                    out.push(Feedback::Haptic(Haptic::Success));
                }
                Outcome::Lost => {
                    out.push(Feedback::Music(Tune::Lose));
                    out.push(Feedback::Haptic(Haptic::Error));
                }
                Outcome::Running => {}
            }
            self.seen_outcome = outcome;
            self.outcome_since = self.time;
        }
        for f in out {
            self.emit(f);
        }
        for (x, y) in bursts {
            self.burst(x as f32 + 0.5, y as f32 - walker::HEIGHT as f32 * 0.5);
        }
    }

    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng & 0xffff) as f32 / 65535.0
    }

    fn burst(&mut self, x: f32, y: f32) {
        const COLORS: [[f32; 3]; 4] = [[0.45, 0.95, 0.95], [1.0, 0.85, 0.35], [1.0, 1.0, 1.0], [0.6, 0.75, 1.0]];
        for _ in 0..32 {
            let a = self.rand() * std::f32::consts::TAU;
            let v = 20.0 + self.rand() * 55.0;
            let max = 0.5 + self.rand() * 0.8;
            let c = COLORS[(self.rand() * 3.99) as usize];
            let size = 0.8 + self.rand() * 1.4;
            self.particles.push(Particle { x, y, vx: a.cos() * v, vy: a.sin() * v - 25.0, life: max, max, size, color: c });
        }
    }

    fn update_particles(&mut self, dt: f32) {
        for p in &mut self.particles {
            p.vy += 90.0 * dt;
            p.vx *= 1.0 - 1.5 * dt;
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.life -= dt;
        }
        self.particles.retain(|p| p.life > 0.0);
    }

    fn upload_terrain(&mut self) {
        let t = &mut self.world.terrain;
        let dirty = t.take_dirty();
        let (w, h) = (t.width as u32, t.height as u32);
        let rect = if self.terrain_full_upload {
            self.terrain_full_upload = false;
            Some((0, 0, w, h))
        } else {
            dirty.map(|r| (r.x as u32, r.y as u32, r.w as u32, r.h as u32))
        };
        if let Some(r) = rect {
            self.renderer.upload_terrain(t.cells(), w, h, r);
        }
    }

    // ---- layout ----

    /// Interface scale and whether the compact two-row bar is used.
    fn layout(&self) -> (f32, bool) {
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

    fn bar_height(&self) -> f32 {
        let (s, compact) = self.layout();
        (if compact { BAR_H + CTRL_ROW_H + GAP } else { BAR_H }) * s
    }

    fn bar_top(&self) -> f32 {
        self.renderer.size().1 as f32 - self.insets[3] - self.bar_height()
    }

    fn bar_rect(&self) -> Rect {
        let (s, _) = self.layout();
        let [l, _, r, b] = self.insets;
        let (sw, sh) = self.renderer.size();
        let h = self.bar_height();
        Rect::new(l + MARGIN * s, sh as f32 - b - h + MARGIN * s, sw as f32 - l - r - 2.0 * MARGIN * s, h - 2.0 * MARGIN * s)
    }

    fn controls(&self) -> Vec<(Ctrl, Rect)> {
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
    fn finish_rect(&self) -> Option<Rect> {
        if !self.world.can_finish() || self.world.outcome() != Outcome::Running {
            return None;
        }
        let (s, _) = self.layout();
        let (w, h) = (230.0 * s, 56.0 * s);
        let sw = self.renderer.size().0 as f32;
        Some(Rect::new((sw - w) * 0.5, self.bar_top() - h - 14.0 * s, w, h))
    }

    fn base_zoom(&self) -> f32 {
        let (sw, _) = self.renderer.size();
        let view_h = (self.bar_top() - self.insets[1]).max(1.0);
        let (ww, wh) = (self.world.terrain.width as f32, self.world.terrain.height as f32);
        let fit = (sw as f32 / ww).min(view_h / wh);
        if fit >= 1.0 && self.view_zoom == 1.0 { fit.floor() } else { fit }
    }

    fn camera(&self) -> Camera {
        let (sw, sh) = self.renderer.size();
        let (sw, sh) = (sw as f32, sh as f32);
        let top = self.insets[1];
        let view_h = (self.bar_top() - top).max(1.0);
        let (ww, wh) = (self.world.terrain.width as f32, self.world.terrain.height as f32);
        let zoom = self.base_zoom() * self.view_zoom;
        let (vw, vh) = (sw / zoom, view_h / zoom);
        let (cx, cy) = self.view_center.unwrap_or((ww * 0.5, wh * 0.5));
        let cx = if vw >= ww { ww * 0.5 } else { cx.clamp(vw * 0.5, ww - vw * 0.5) };
        let cy = if vh >= wh { wh * 0.5 } else { cy.clamp(vh * 0.5, wh - vh * 0.5) };
        let origin = [cx - vw * 0.5, cy - vh * 0.5 - top / zoom];
        Camera { origin, zoom, _pad: 0.0, screen: [sw, sh], world: [ww, wh] }
    }

    /// Current view center after clamping, in world units.
    fn center(&self) -> (f32, f32) {
        let cam = self.camera();
        let (sw, _) = self.renderer.size();
        let top = self.insets[1];
        let view_h = (self.bar_top() - top).max(1.0);
        (cam.origin[0] + sw as f32 * 0.5 / cam.zoom, cam.origin[1] + (top + view_h * 0.5) / cam.zoom)
    }

    /// Moves the view by a screen-space drag.
    fn pan(&mut self, dx: f32, dy: f32) {
        let zoom = self.camera().zoom;
        let (cx, cy) = self.center();
        self.view_center = Some((cx - dx / zoom, cy - dy / zoom));
    }

    /// Zooms by `factor`, keeping the world point under screen (x, y) in place.
    fn zoom_at(&mut self, factor: f32, x: f32, y: f32) {
        let before = self.camera();
        let (wx, wy) = Self::to_world(&before, x, y);
        self.view_zoom = (self.view_zoom * factor).clamp(1.0, MAX_VIEW_ZOOM);
        let zoom = self.base_zoom() * self.view_zoom;
        let (sw, _) = self.renderer.size();
        let top = self.insets[1];
        let view_h = (self.bar_top() - top).max(1.0);
        let (ox, oy) = (wx - x / zoom, wy - y / zoom);
        self.view_center = Some((ox + sw as f32 * 0.5 / zoom, oy + (top + view_h * 0.5) / zoom));
    }

    fn to_world(cam: &Camera, x: f32, y: f32) -> (f32, f32) {
        (cam.origin[0] + x / cam.zoom, cam.origin[1] + y / cam.zoom)
    }

    fn to_screen(cam: &Camera, x: f32, y: f32) -> (f32, f32) {
        ((x - cam.origin[0]) * cam.zoom, (y - cam.origin[1]) * cam.zoom)
    }

    // ---- walkers ----

    fn anim_id(&self, w: &Walker) -> Option<&'static str> {
        Some(match w.state {
            State::Walking => "walk",
            State::Falling { dist } if dist > walker::SAFE_FALL => "fall_panic",
            State::Falling { dist } if w.x == self.level.spawn.0 && w.y - self.level.spawn.1 == dist && w.age < 12 => {
                "drop_in"
            }
            State::Falling { .. } => "fall",
            State::Gliding if w.age < 8 => "glide_open",
            State::Gliding => "glide",
            State::Launched { .. } => "launched",
            State::Climbing { .. } => "climb",
            State::ClimbOver { .. } => "climb_over",
            State::Digging { .. } => "dig",
            State::Tunneling { .. } => "tunnel",
            State::Building { .. } => "ramp",
            State::OutOfPlanks { .. } => "ramp_last",
            State::PlacingSpring { .. } => "spring_place",
            State::Stopping => "stop",
            State::Freezing { .. } => "freeze",
            State::Shrug { .. } => "shrug",
            State::Splat { .. } => "splat",
            State::Vanishing { .. } => "vanish",
            State::Exploding { .. } => "sparkle-burst",
            State::Exiting { .. } => "exit",
            State::Frozen | State::Exited | State::Dead => return None,
        })
    }

    /// World-space bounds used for picking and highlighting.
    fn walker_bounds(&self, w: &Walker) -> [f32; 4] {
        let (x, y) = (w.x as f32 + 0.5, w.y as f32 + 1.0);
        let hit = self
            .sprites
            .as_ref()
            .zip(self.anim_id(w))
            .and_then(|(sp, id)| sp.hit_rect(id, w.age, x, y, w.dir < 0))
            .filter(|r| r[2] > r[0] && r[3] > r[1]);
        hit.unwrap_or([x - 3.0, y - walker::HEIGHT as f32, x + 3.0, y])
    }

    /// Walker under screen point (x, y): inside its visible bounds plus a reach that is larger for touch.
    /// Prefers walkers that can take the selected job, then the closest.
    fn walker_at(&self, x: f32, y: f32, touch: bool) -> Option<usize> {
        let cam = self.camera();
        let (wx, wy) = Self::to_world(&cam, x, y);
        let s = self.layout().0;
        let pad = (if touch { PICK_TOUCH } else { PICK_MOUSE }) * s / cam.zoom;
        self.world
            .walkers
            .iter()
            .enumerate()
            .filter(|(_, w)| w.is_active())
            .filter_map(|(i, w)| {
                let [l, t, r, b] = self.walker_bounds(w);
                let inside = wx >= l - pad && wx <= r + pad && wy >= t - pad && wy <= b + pad;
                inside.then(|| {
                    let (cx, cy) = ((l + r) * 0.5, (t + b) * 0.5);
                    let d = (cx - wx).powi(2) + (cy - wy).powi(2);
                    let usable = self.world.can_assign(i, self.selected) || (w.state == State::Stopping && self.selected == Job::Stop);
                    (i, !usable, d)
                })
            })
            .min_by(|a, b| (a.1, a.2).partial_cmp(&(b.1, b.2)).unwrap())
            .map(|(i, _, _)| i)
    }

    // ---- drawing ----

    fn draw_world(&self, q: &mut Vec<Quad>, cam: &Camera) {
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
                for w in &self.world.walkers {
                    let (x, y) = (w.x as f32 + 0.5, w.y as f32 + 1.0);
                    if w.state == State::Frozen {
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

        for p in &self.particles {
            let a = (p.life / p.max).clamp(0.0, 1.0);
            let sz = p.size * (0.5 + 0.5 * a);
            q.push(Quad::rounded(Space::World, p.x - sz * 0.5, p.y - sz * 0.5, sz, sz, sz * 0.5, [p.color[0], p.color[1], p.color[2], a]));
        }

        // nuke countdown numbers
        if let Some(f) = self.bold_font() {
            let s = self.layout().0;
            for w in &self.world.walkers {
                let Some(fuse) = w.fuse else { continue };
                let n = fuse.div_ceil(30).to_string();
                let [l, t, r, _] = self.walker_bounds(w);
                let (cx, top) = Self::to_screen(cam, (l + r) * 0.5, t);
                let size = 18.0 * s;
                f.draw_shadowed(q, &n, cx - f.measure(&n, size) * 0.5, top - size - 2.0 * s, size, ACCENT);
            }
        }
    }

    fn draw_placeholders(&self, q: &mut Vec<Quad>) {
        let lv = &self.world.level;
        let (sx, sy) = lv.spawn;
        let e = lv.exit;
        q.push(Quad::new(Space::World, sx as f32 - 8.0, sy as f32 - 14.0, 16.0, 4.0, [0.5, 0.5, 0.9, 1.0]));
        q.push(Quad::new(Space::World, e.x as f32, e.y as f32, e.w as f32, e.h as f32, [0.95, 0.85, 0.3, 0.6]));
        for w in self.world.walkers.iter().filter(|w| w.is_active() || matches!(w.state, State::Exiting { .. })) {
            let h = walker::HEIGHT as f32;
            q.push(Quad::rounded(Space::World, w.x as f32 - 2.0, w.y as f32 + 1.0 - h, 4.0, h, 1.5, [0.35, 0.85, 0.95, 1.0]));
        }
        for s in &self.world.springs {
            q.push(Quad::new(Space::World, s.x as f32 - 3.0, s.y as f32 - 2.0, 6.0, 3.0, [0.9, 0.4, 0.5, 1.0]));
        }
    }

    fn draw_ui(&self, q: &mut Vec<Quad>, cam: &Camera) {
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
                let [l, t, r, b] = self.walker_bounds(w);
                let stopper = w.state == State::Stopping;
                let ok = if stopper { self.selected == Job::Stop } else { self.world.can_assign(i, self.selected) };
                let c = if ok { GOOD } else { BAD };
                let pad = 1.5;
                let (wl, wt, ww, wh) = (l - pad, t - pad, r - l + 2.0 * pad, b - t + 2.0 * pad);
                let edge = (2.0 / cam.zoom).max(0.2);
                q.push(Quad::rounded(Space::World, wl - edge, wt - edge, ww + 2.0 * edge, wh + 2.0 * edge, 3.0, [c[0], c[1], c[2], 0.9]));
                q.push(Quad::rounded(Space::World, wl, wt, ww, wh, 3.0 - edge, [0.05, 0.06, 0.11, 0.55]));
                if let (Some(sp), Some(id)) = (self.sprites.as_ref(), self.anim_id(w)) {
                    sp.draw(q, id, w.age, w.x as f32 + 0.5, w.y as f32 + 1.0, w.dir < 0);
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
            let out = self.world.out_count();
            let to_come = if self.world.nuked { 0 } else { self.level.walker_count - self.world.spawned };
            let saved_col = if self.world.saved >= self.level.quota { GOOD } else { TEXT };
            let chips: [(&str, String, [f32; 4]); 4] = [
                ("Level", format!("{} / {}", self.level_index + 1, self.levels.len()), TEXT),
                ("Out", out.to_string(), TEXT),
                ("Saved", format!("{} / {}", self.world.saved, self.level.quota), saved_col),
                ("To come", to_come.to_string(), TEXT),
            ];
            let mut x = il + MARGIN * s;
            let y = it + MARGIN * s;
            let chip_h = size + 16.0 * s;
            for (name, value, col) in chips {
                let nw = f.measure(name, size * 0.8);
                let vw = f.measure(&value, size);
                let w = nw + vw + 30.0 * s;
                if x + w > sw - ir {
                    break;
                }
                q.push(Quad::rounded(Space::Screen, x, y, w, chip_h, 10.0 * s, PANEL));
                f.draw(q, name, x + 10.0 * s, y + 8.0 * s + size * 0.12, size * 0.8, MUTED);
                bold.unwrap_or(f).draw(q, &value, x + 20.0 * s + nw, y + 8.0 * s, size, col);
                x += w + GAP * s;
            }
            // level name, then the hint for the first seconds
            let name = &self.level.name;
            let nw = f.measure(name, size);
            if x + nw + 2.0 * MARGIN * s < sw - ir {
                bold.unwrap_or(f).draw_shadowed(q, name, sw - ir - nw - MARGIN * 2.0 * s, y + 8.0 * s, size, MUTED);
            }
            if !self.level.hint.is_empty() && self.world.tick < 30 * 8 {
                let hs = 17.0 * s;
                let hw = f.measure(&self.level.hint, hs);
                let hx = (sw - hw) * 0.5;
                let hy = y + chip_h + GAP * s;
                q.push(Quad::rounded(Space::Screen, hx - 12.0 * s, hy, hw + 24.0 * s, hs + 14.0 * s, 10.0 * s, PANEL));
                f.draw(q, &self.level.hint, hx, hy + 6.0 * s, hs, ACCENT);
            }
            if self.paused {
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
                    let box_s = 64.0 * s;
                    let (ix, iy) = (r.x + (r.w - box_s) * 0.5, r.y + 4.0 * s);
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
                            ix + 16.0 * s,
                            iy + 16.0 * s,
                            32.0 * s,
                            32.0 * s,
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
                        if !self.pointer_is_touch {
                            let key = (i + 1).to_string();
                            f.draw(q, &key, r.x + 7.0 * s, r.y + r.h - 20.0 * s, 13.0 * s, MUTED);
                        }
                    }
                    if hover {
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
            let title = format!("{}  [{}]", job.name(), job as usize + 1);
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

        // result banner
        let outcome = self.world.outcome();
        if let (true, Some(f)) = (outcome != Outcome::Running, font) {
            let last = self.level_index + 1 >= self.levels.len();
            let (title, col, hint) = match outcome {
                Outcome::Won if last => ("Every level complete", GOOD, "Tap to play this level again"),
                Outcome::Won => ("Level complete", GOOD, "Tap or press Enter for the next level"),
                _ => ("Not enough walkers saved", BAD, "Tap or press R to try again"),
            };
            let line = format!("Saved {} of {}, needed {}", self.world.saved, self.level.walker_count, self.level.quota);
            let (ts, ls) = (38.0 * s, 20.0 * s);
            let w = bold.unwrap_or(f).measure(title, ts).max(f.measure(&line, ls)).max(f.measure(hint, ls)) + 64.0 * s;
            let h = ts + ls * 2.0 + 70.0 * s;
            let (x, y) = ((sw - w) * 0.5, (it + self.bar_top() - h) * 0.5);
            q.push(Quad::rounded(Space::Screen, x, y, w, h, 18.0 * s, PANEL));
            let b = bold.unwrap_or(f);
            b.draw(q, title, x + (w - b.measure(title, ts)) * 0.5, y + 20.0 * s, ts, col);
            f.draw(q, &line, x + (w - f.measure(&line, ls)) * 0.5, y + 30.0 * s + ts, ls, TEXT);
            f.draw(q, hint, x + (w - f.measure(hint, ls)) * 0.5, y + 40.0 * s + ts + ls, ls, MUTED);
        }
    }

    /// Draws a control's icon centered at (cx, cy) and returns its label.
    #[allow(clippy::too_many_arguments)]
    fn draw_ctrl_icon(&self, q: &mut Vec<Quad>, c: Ctrl, cx: f32, cy: f32, s: f32, card: [f32; 4], armed: bool) -> &'static str {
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

fn job_icon(job: Job) -> &'static str {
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

fn job_description(job: Job) -> &'static str {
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
