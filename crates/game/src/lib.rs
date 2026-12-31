//! Platform-neutral game layer. Shells feed it a wgpu surface, input events and frame ticks,
//! and drain feedback events (sound, music, haptics) each frame.

use render::{Quad, Renderer, Space};
use sim::{Job, Level, Outcome, State, Walker, World, walker};

mod anim;
mod camera;
mod coach;
mod draw;
pub mod feedback;
mod hud;
mod input;
mod juice;
pub mod save;
mod screens;
mod scenery;
mod landscape;
pub mod sound;
pub mod ambient;
pub mod sprites;
pub mod text;
mod ui;

pub use feedback::{Cue, Feedback, Haptic, Tune};
pub use render;
pub use save::{FileStorage, Storage};
pub use sound::MixerSettings;
pub use sprites::Sprites;
pub use text::Font;

/// Terrain texture names, loaded from `assets/terrain/<name>.png`: soil, rock, plank, crystal, grass cap.
pub const TERRAIN_TEXTURES: [&str; 5] = ["soil", "rock", "plank", "crystal", "grass"];

use crate::save::{Progress, Settings};
use crate::juice::{Fx, Particle, Prev};
use crate::ui::*;

const STEP_SECS: f64 = 1.0 / sim::TICK_RATE as f64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Primary,
    Secondary,
}

/// Arrow keys, held to move the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrow {
    Left,
    Right,
    Up,
    Down,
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
    /// Number key n+1: the nth job card, counting only the jobs this level hands out.
    Job(usize),
    /// First press arms, second press within a few seconds fires.
    Nuke,
    /// Next level when the level is over; Finish when the quota is met. Play on the title screen.
    NextLevel,
    PrevLevel,
    /// Toggles all sound.
    Mute,
    /// Opens the in-game menu, or goes back one step from a menu or screen.
    Menu,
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

/// A press on a menu item, slider or scrolling list, followed until release.
#[derive(Clone, Copy)]
struct Grab {
    /// Touch id, or `MOUSE_ID` for the primary mouse button.
    id: u64,
    item: Option<Ui>,
    start: (f32, f32),
    moved: bool,
}

const MOUSE_ID: u64 = u64::MAX;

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
    /// game speed multiplier, 1 to 3
    speed: u8,
    acc: f64,
    /// Seconds since start, real time.
    time: f64,
    pointer: (f32, f32),
    /// Walkers to save for the level's star: what its reference solution saves.
    pub(crate) star_target: u32,
    /// Draws a crosshair at `pointer`, for checking input mapping on a device.
    debug_pointer: bool,
    pointer_is_touch: bool,
    /// Latched on the first touch: touch layout and fit-to-height zoom.
    touch_ui: bool,
    /// Show the walker highlight at the last tap until this time.
    tap_highlight_until: f64,
    terrain_full_upload: bool,
    quads: Vec<Quad>,
    sprites: Option<Sprites>,
    /// Ambient critter atlas. Optional: without it the level has no critters.
    ambient_sprites: Option<Sprites>,
    /// Cosmetic critters; they read the world and never change it.
    ambient: ambient::Ambient,
    font: Option<Font>,
    /// Heavier font for titles and numbers; falls back to `font`.
    bold: Option<Font>,
    /// The bold font at title size, holding only the glyphs of the game name.
    title_font: Option<Font>,
    ui_scale: f32,
    /// Safe area insets in physical pixels: left, top, right, bottom.
    insets: [f32; 4],
    sprite_page_base: Option<usize>,
    /// Player zoom as a multiple of the fit zoom (1 = whole level). None: the default for the screen.
    view_zoom: Option<f32>,
    /// World point at the center of the view, once the player moved it. None: follow the crowd.
    view_center: Option<(f32, f32)>,
    /// Smoothed view center of the follow camera.
    follow_center: (f32, f32),
    /// Held arrow keys: left, right, up, down.
    arrows: [bool; 4],
    /// Last tap that hit no walker: time and place, for the double tap that toggles the whole-level view.
    empty_tap: Option<(f64, f32, f32)>,
    /// Stopper waiting for a second tap to release it, and when the first tap came.
    release_ask: Option<(usize, f64)>,
    /// Narrow pits in the terrain (x, y, width, depth), outlined so they are easy to see.
    pits: Vec<[i32; 4]>,
    pits_dirty: bool,
    pits_at: f64,
    /// Opened with a debug screen: no auto-pause on focus loss.
    debug_view: bool,
    touches: Vec<Touch>,
    pinch: Option<(f32, f32)>,
    mouse_pan: Option<(f32, f32)>,
    nuke_armed_until: f64,
    /// Time the current result banner appeared; presses right after it are ignored.
    outcome_since: f64,
    feedback: Vec<Feedback>,
    seen: Vec<Seen>,
    seen_springs: usize,
    seen_outcome: Outcome,
    particles: Vec<Particle>,
    rng: u32,
    /// Walker positions before the last tick, for draw interpolation.
    prev: Vec<Prev>,
    /// Real time of the last dig, tunnel or plank cue.
    last_work_cue: f64,
    seen_saved: u32,
    /// Real time the saved count last went up, for the chip pop.
    saved_pop_at: f64,

    screen: Screen,
    overlay: Option<Overlay>,
    grab: Option<Grab>,
    /// Index of the first level on the current world map.
    map_first: usize,
    scenery: Option<usize>,
    flora_page: render::Page,
    gate_page: render::Page,
    landscape: landscape::Landscape,
    /// Elapsed display time for the portals, independent of the simulation rate.
    portal_time: f64,
    plants: Vec<(i32, i32, f32)>,
    /// Touch held on a job card: touch id, job index, start time.
    long_press: Option<(u64, usize, f64)>,
    /// The level waits for a tap before the portal opens.
    ready: bool,
    /// Level hint shown; closes on the first successful job.
    hint_open: bool,
    /// Jobs of this level the player has not been introduced to yet.
    intro_queue: Vec<Job>,
    storage: Option<Box<dyn Storage>>,
    progress: Progress,
    settings: Settings,

    // ---- interface motion, all on the real-time clock `time` ----
    /// Screen change waiting for the fade-out to end: the item to run and when it was pressed.
    pending: Option<(Ui, f64)>,
    /// When the fade back in from a screen change started.
    fade_in_at: f64,
    /// Panel shown in the last frame, and when the current one opened.
    overlay_seen: Option<Overlay>,
    overlay_since: f64,
    /// Screen shown in the last frame, and when the level list opened for the first time.
    screen_seen: Screen,
    levels_since: f64,
    levels_staggered: bool,
    /// Last item released after a press, and when: its button springs back.
    released: Option<(Ui, f64)>,
    /// Best result of this level before the attempt that just ended.
    result_best_before: u32,
    /// One-shot moments of the result sequence already played: 1 quota passed, 2 star earned.
    result_flags: u8,
    /// Short tap effects on the playfield: assign rings, missed taps.
    marks: Vec<juice::Mark>,
    /// Real time each walker last took a job, by walker index, for the squash.
    assigned_at: Vec<f64>,
    /// Walker that just took a job, and when: its highlight stays good.
    last_assign: Option<(usize, f64)>,
    /// Walker that just refused a job, and when: its highlight shakes.
    denied: Option<(usize, f64)>,
    /// Job stock last frame, and when each count last changed, for the badge bump.
    stock_seen: [u32; Job::COUNT],
    stock_bump: [f64; Job::COUNT],
    /// When the level started: the camera eases from the whole level to the close view.
    intro_at: f64,
    /// Coach marks on a tutorial level, until the player used the taught job once.
    coach: Option<coach::Coach>,
    /// Stars flying from the gate to the Saved pill: start time and world start point.
    save_stars: Vec<(f64, f32, f32)>,
    /// Real time of the last save haptic, so a rush of saves does not buzz without end.
    save_haptic_at: f64,
    /// When the quota was met in this attempt: the gate flashes.
    quota_at: f64,
    /// Screen shake: start time, strength in logical pixels, length in seconds.
    shake: (f64, f32, f32),
}

impl Game {
    pub async fn create(
        instance: &render::wgpu::Instance,
        surface: render::wgpu::Surface<'static>,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let mut renderer = Renderer::new(instance, surface, width, height).await?;
        let (flora, w, h) = sprites::decode_png(include_bytes!("../../../assets/worlds/flora.png"))?;
        let flora_page = renderer.add_atlas_page(&flora, w, h, render::Filter::Linear)?;
        let (gate, w, h) = sprites::decode_png(include_bytes!("../../../assets/worlds/star-gate.png"))?;
        let gate_page = renderer.add_atlas_page(&gate, w, h, render::Filter::Linear)?;
        let landscape = landscape::Landscape::load(&mut renderer)?;
        let level = Level::first_slice();
        let ambient = ambient::Ambient::new(&World::new(level.clone()));
        let mut game = Self {
            renderer,
            levels: vec![level.clone()],
            level_index: 0,
            world: World::new(level.clone()),
            level,
            selected: Job::Dig,
            paused: false,
            speed: 1,
            acc: 0.0,
            time: 0.0,
            pointer: (-1.0, -1.0),
            debug_pointer: false,
            star_target: u32::MAX,
            pointer_is_touch: false,
            touch_ui: false,
            tap_highlight_until: 0.0,
            terrain_full_upload: true,
            quads: Vec::new(),
            sprites: None,
            ambient_sprites: None,
            ambient,
            font: None,
            bold: None,
            title_font: None,
            ui_scale: 1.0,
            insets: [0.0; 4],
            sprite_page_base: None,
            view_zoom: None,
            view_center: None,
            follow_center: (0.0, 0.0),
            arrows: [false; 4],
            empty_tap: None,
            release_ask: None,
            pits: Vec::new(),
            pits_dirty: true,
            pits_at: -10.0,
            debug_view: false,
            touches: Vec::new(),
            pinch: None,
            mouse_pan: None,
            nuke_armed_until: 0.0,
            outcome_since: 0.0,
            feedback: Vec::new(),
            seen: Vec::new(),
            seen_springs: 0,
            seen_outcome: Outcome::Running,
            particles: Vec::new(),
            rng: 0x9e37_79b9,
            prev: Vec::new(),
            last_work_cue: -10.0,
            seen_saved: 0,
            saved_pop_at: -10.0,
            screen: Screen::Title,
            overlay: None,
            grab: None,
            map_first: 0,
            scenery: None,
            flora_page,
            gate_page,
            landscape,
            portal_time: 0.0,
            plants: Vec::new(),
            long_press: None,
            ready: true,
            hint_open: false,
            intro_queue: Vec::new(),
            storage: None,
            progress: Progress::default(),
            settings: Settings::default(),
            pending: None,
            fade_in_at: -10.0,
            overlay_seen: None,
            overlay_since: -10.0,
            screen_seen: Screen::Title,
            levels_since: -10.0,
            levels_staggered: false,
            released: None,
            result_best_before: 0,
            result_flags: 0,
            marks: Vec::new(),
            assigned_at: Vec::new(),
            last_assign: None,
            denied: None,
            stock_seen: [0; Job::COUNT],
            stock_bump: [-10.0; Job::COUNT],
            intro_at: -10.0,
            coach: None,
            save_stars: Vec::new(),
            save_haptic_at: -10.0,
            quota_at: -10.0,
            shake: (-10.0, 0.0, 0.0),
        };
        game.restart();
        game.play_music(Tune::Title);
        Ok(game)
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
        // pages added after the base are gone now; shells load the ambient atlas again
        self.ambient_sprites = None;
        self.sprites = Some(Sprites::load(&mut self.renderer, pages)?);
        Ok(())
    }

    /// Loads the ambient critter atlas, a (json, png bytes) pair. Load it after the sprites.
    /// Optional: without it the levels have no critters.
    pub fn load_ambient(&mut self, json: &str, png: &[u8]) -> Result<(), String> {
        self.ambient_sprites = None;
        self.ambient_sprites = Some(Sprites::load(&mut self.renderer, &[(json, png)])?);
        Ok(())
    }

    /// Loads the tileable terrain textures, each a (name, png bytes) pair with a name from
    /// `TERRAIN_TEXTURES`. Missing materials keep the procedural look. Returns the number used.
    pub fn load_terrain_textures(&mut self, files: &[(&str, &[u8])]) -> Result<usize, String> {
        let mut decoded: [Option<(Vec<u8>, u32, u32)>; 5] = Default::default();
        for (name, png) in files {
            let i = TERRAIN_TEXTURES.iter().position(|n| n == name).ok_or_else(|| format!("unknown terrain texture {name}"))?;
            decoded[i] = Some(sprites::decode_png(png).map_err(|e| format!("terrain {name}: {e}"))?);
        }
        let images = decoded.each_ref().map(|d| d.as_ref().map(|(rgba, width, height)| render::TerrainImage { rgba, width: *width, height: *height }));
        let [soil, rock, plank, crystal, grass] = images;
        self.renderer.set_terrain_textures([soil, rock, plank, crystal], grass)?;
        Ok(decoded.iter().flatten().count())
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
        self.title_font = Some(Font::load_title(&mut self.renderer, ttf, GAME_NAME)?);
        Ok(())
    }

    fn title_font(&self) -> Option<&Font> {
        self.title_font.as_ref().or(self.bold_font())
    }

    fn bold_font(&self) -> Option<&Font> {
        self.bold.as_ref().or(self.font.as_ref())
    }

    /// Loads level files (JSON text) in play order and makes the first one current.
    /// Returns the number loaded. Invalid files are an error, naming the file index.
    pub fn load_levels(&mut self, jsons: &[&str]) -> Result<usize, String> {
        let levels =
            jsons.iter().enumerate().map(|(i, j)| Level::from_json(j).map_err(|e| format!("level {i}: {e}"))).collect::<Result<Vec<_>, _>>()?;
        if levels.is_empty() {
            return Err("no levels".into());
        }
        self.levels = levels;
        self.map_first = 0;
        self.migrate_records();
        self.select_level(0);
        Ok(self.levels.len())
    }

    /// Gives the game a place to keep progress and settings, and loads both from it.
    /// Without storage, progress lives in memory until the game ends.
    /// Unreadable saves are kept under a backup key before anything can overwrite them.
    pub fn set_storage(&mut self, mut storage: Box<dyn Storage>) {
        self.progress = save::load(storage.as_mut(), save::PROGRESS_KEY);
        self.settings = save::load(storage.as_mut(), save::SETTINGS_KEY);
        self.storage = Some(storage);
        self.migrate_records();
        self.refresh_intro();
    }

    /// Marks the Save-all goal on records from older saves that already reached it.
    fn migrate_records(&mut self) {
        for l in &self.levels {
            if let Some(r) = self.progress.levels.get_mut(&l.name)
                && r.cleared
                && r.best >= l.walker_count
            {
                r.all = true;
            }
        }
    }

    fn save_progress(&mut self) {
        if let (Some(st), Ok(text)) = (self.storage.as_mut(), serde_json::to_string_pretty(&self.progress)) {
            st.save(save::PROGRESS_KEY, &text);
        }
    }

    fn save_settings(&mut self) {
        if let (Some(st), Ok(text)) = (self.storage.as_mut(), serde_json::to_string_pretty(&self.settings)) {
            st.save(save::SETTINGS_KEY, &text);
        }
    }

    pub fn level_count(&self) -> usize {
        self.levels.len()
    }

    pub fn level_index(&self) -> usize {
        self.level_index
    }

    /// Makes level `index` current without leaving the current screen.
    pub fn select_level(&mut self, index: usize) {
        self.level_index = index.min(self.levels.len() - 1);
        self.level = self.levels[self.level_index].clone();
        self.map_first = group_runs(&self.levels).into_iter().find(|&(_, end)| self.level_index <= end).unwrap().0;
        self.star_target = star_target(&self.level);
        // an earlier best that already meets the star target earns the star now
        let target = self.star_target;
        if let Some(r) = self.progress.levels.get_mut(&self.level.name)
            && r.cleared
            && !r.all
            && r.best >= target
        {
            r.all = true;
            self.save_progress();
        }
        self.speed = 1;
        self.restart();
    }

    /// Starts level `index` on the playing screen, locked or not.
    pub fn play_level(&mut self, index: usize) {
        self.screen = Screen::Playing;
        self.overlay = None;
        self.select_level(index);
    }

    /// Physical pixels per logical pixel, from the platform.
    pub fn set_ui_scale(&mut self, scale: f32) {
        self.ui_scale = scale.clamp(0.5, 4.0);
    }

    /// Safe area insets in physical pixels (left, top, right, bottom): notches, rounded corners, hinges.
    pub fn set_safe_area(&mut self, left: f32, top: f32, right: f32, bottom: f32) {
        self.insets = [left.max(0.0), top.max(0.0), right.max(0.0), bottom.max(0.0)];
    }

    /// Touch screen layout: fit-to-height zoom and long-press job descriptions.
    /// Set by the first touch event; shells on touch-only platforms may set it at startup.
    pub fn set_touch_ui(&mut self, on: bool) {
        if self.touch_ui != on {
            self.touch_ui = on;
            // the zoom rule and the playfield change with the layout
            if self.view_center.is_none() {
                self.view_zoom = None;
            }
        }
    }

    /// New surface size, also on rotation and fold changes. The view keeps its world center.
    /// Walkers to save for the star on the current level.
    pub fn star_target(&self) -> u32 {
        self.star_target
    }

    /// Draws a crosshair where the game sees the pointer or the last touch.
    pub fn set_debug_pointer(&mut self, on: bool) {
        self.debug_pointer = on;
    }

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

    fn play_music(&mut self, t: Tune) {
        self.feedback.retain(|f| !matches!(f, Feedback::Music(_)));
        self.feedback.push(Feedback::Music(t));
    }

    pub fn restart(&mut self) {
        // The ready screen already waits for a tap. Never require a second resume.
        self.paused = false;
        self.world = World::new(self.level.clone());
        self.ambient = ambient::Ambient::new(&self.world);
        self.landscape.reset(&self.world.terrain, &self.level);
        self.plant_scenery();
        self.terrain_full_upload = true;
        self.pits_dirty = true;
        self.release_ask = None;
        self.empty_tap = None;
        self.marks.clear();
        self.assigned_at.clear();
        self.last_assign = None;
        self.denied = None;
        self.stock_seen = self.world.job_stock;
        self.stock_bump = [-10.0; Job::COUNT];
        self.reset_view();
        self.acc = 0.0;
        self.seen.clear();
        self.seen_springs = 0;
        self.seen_outcome = Outcome::Running;
        self.particles.clear();
        self.prev.clear();
        self.seen_saved = 0;
        self.saved_pop_at = -10.0;
        self.save_stars.clear();
        self.quota_at = -10.0;
        self.shake = (-10.0, 0.0, 0.0);
        self.nuke_armed_until = 0.0;
        self.ready = true;
        self.hint_open = !self.level.hint.is_empty();
        self.long_press = None;
        if let Some(j) = Job::ALL.iter().find(|j| self.world.job_stock[**j as usize] > 0) {
            self.selected = *j;
        }
        self.refresh_intro();
        self.setup_coach();
        if self.screen == Screen::Playing {
            self.play_music(Tune::Level((self.level_index % 10) as u8));
        }
    }

    /// Queues introduction cards for jobs in this level the player has not seen, and shows the first.
    fn refresh_intro(&mut self) {
        self.intro_queue = Job::ALL
            .iter()
            .copied()
            .filter(|j| self.world.job_stock[*j as usize] > 0 && !self.progress.seen_jobs.iter().any(|k| k == j.key()))
            .collect();
        if self.screen == Screen::Playing && self.world.tick == 0 && matches!(self.overlay, None | Some(Overlay::JobIntro)) {
            self.overlay = (!self.intro_queue.is_empty()).then_some(Overlay::JobIntro);
        }
    }

    /// Leaves the ready state: the portal opens and the world runs.
    fn start_level(&mut self) {
        if !self.ready {
            return;
        }
        self.ready = false;
        self.intro_at = self.time;
        // a pan or zoom before the start must not pin the whole-level view
        if self.view_zoom.is_some_and(|z| z <= 1.01) {
            self.view_zoom = None;
            self.view_center = None;
        }
        // On compact routes keep both portals visible at desktop size.
        // The fit control still switches to the close tracking camera.
        if !self.touch_ui && self.view_zoom.is_none() && self.default_view_zoom() <= 1.7 {
            self.view_zoom = Some(1.0);
        }
        if self.pause_tip_due() {
            self.progress.tips.push(save::TIP_PAUSE.to_string());
            self.save_progress();
        }
        self.emit(Feedback::Sound(Cue::Click));
    }

    /// The one-time tip about giving jobs while paused: level 2, or the first level with a stopper.
    fn pause_tip_due(&self) -> bool {
        (self.level_index >= 1 || self.level.job_stock[Job::Stop as usize] > 0)
            && !self.progress.tips.iter().any(|t| t == save::TIP_PAUSE)
    }

    /// Stores the best result and, on a win, marks the level cleared.
    fn record_result(&mut self, won: bool) {
        let all = won && self.world.saved >= self.star_target;
        let rec = self.progress.levels.entry(self.level.name.clone()).or_default();
        let best = rec.best.max(self.world.saved);
        let changed = best != rec.best || (won && !rec.cleared) || (all && !rec.all);
        rec.best = best;
        rec.cleared |= won;
        rec.all |= all;
        if changed {
            self.save_progress();
        }
    }

    fn record(&self, index: usize) -> Option<&save::LevelRecord> {
        self.levels.get(index).and_then(|l| self.progress.levels.get(&l.name))
    }

    fn cleared(&self, index: usize) -> bool {
        self.record(index).is_some_and(|r| r.cleared)
    }

    /// The first level is always open; every other opens once the one before it is cleared.
    fn unlocked(&self, index: usize) -> bool {
        index == 0 || self.cleared(index - 1) || self.cleared(index)
    }

    /// True when the player muted all sound.
    pub fn muted(&self) -> bool {
        self.settings.muted
    }

    /// Mixer settings from the player's volume and mute choices. Shells apply them when they change.
    pub fn mixer(&self) -> MixerSettings {
        self.settings.mixer()
    }

    /// Hidden entry points for screenshots: title, levels, settings, play, running, menu, intro, won, lost,
    /// and `solve:N[:Z]`, which plays the level's stored solution for N ticks with effects, then pauses,
    /// zoomed in Z times on the newest particles when Z is given (then it runs on to the next effect).
    /// `idle:N[:Z]` does the same without giving any jobs.
    #[doc(hidden)]
    pub fn debug_screen(&mut self, name: &str) {
        self.debug_screen_inner(name);
        self.settle_motion();
    }

    /// Ends every interface motion at once, so a debug screen shows its final state.
    fn settle_motion(&mut self) {
        self.pending = None;
        self.fade_in_at = -10.0;
        self.overlay_seen = self.overlay;
        self.overlay_since = -10.0;
        self.screen_seen = self.screen;
        self.levels_since = -10.0;
        self.levels_staggered = true;
        self.result_flags = u8::MAX;
        self.intro_at = -10.0;
    }

    fn debug_screen_inner(&mut self, name: &str) {
        self.debug_view = true;
        // terrain:X:Y:ZOOM[:TICK] revisits a join at an exact camera scale.
        // An optional solution tick also reproduces a cut through a platform.
        if let Some(view) = name.strip_prefix("terrain:") {
            let mut fields = view.split(':');
            let mut coord = || fields.next()?.parse::<f32>().ok().filter(|f| f.is_finite());
            if let (Some(x), Some(y), Some(zoom)) = (coord(), coord(), coord()) {
                let tick = fields.next().and_then(|n| n.parse::<u32>().ok()).unwrap_or(0).min(30 * 60 * 10);
                self.debug_screen_inner(&format!("solve:{tick}"));
                // The capture path renders exactly one zero-delta frame.
                // Suppress the pause label over the terrain under inspection.
                self.paused = false;
                self.view_zoom = Some(zoom);
                self.view_center = Some((x, y));
            }
            return;
        }
        // live:N: like solve:N, then the level runs on unpaused
        if let Some(n) = name.strip_prefix("live:") {
            self.debug_screen_inner(&format!("solve:{n}"));
            self.paused = false;
            return;
        }
        // coach-card, coach-spot: a tutorial level a few seconds in, with that coach step showing
        if let Some(step) = name.strip_prefix("coach-") {
            self.debug_screen_inner("idle:200");
            self.setup_coach();
            if let Some(c) = self.coach.as_mut() {
                c.step = if step == "spot" { coach::CoachStep::Spot } else { coach::CoachStep::Card };
            }
            return;
        }
        let idle = name.starts_with("idle:");
        let rest = name.strip_prefix("solve:").or_else(|| name.strip_prefix("idle:"));
        let mut parts = rest.map(|r| r.split(':')).into_iter().flatten();
        let ticks = parts.next().and_then(|n| n.parse::<u64>().ok());
        let zoom = parts.next().and_then(|z| z.parse::<f32>().ok());
        // solve:N:ZOOM:live keeps the level running after the jump, for store screenshots
        let live = parts.next() == Some("live");
        if let Some(n) = ticks {
            let i = self.level_index;
            self.play_level(i);
            self.overlay = None;
            self.ready = false;
            let steps = if idle { Vec::new() } else { self.level.solution.clone() };
            let mut next = 0;
            // with a zoom, run on past N until an effect starts, so the shot shows it
            let mut stop_at = None;
            for t in 0..n + if zoom.is_some() { 900 } else { 0 } {
                self.time += STEP_SECS;
                self.portal_time += STEP_SECS;
                if steps.get(next).is_some_and(|st| sim::solution::fire(&mut self.world, st)) {
                    next += 1;
                }
                self.capture_prev();
                self.world.step();
                let before = self.particles.len();
                self.observe();
                let spawned = self.particles.len() > before;
                self.update_particles(STEP_SECS as f32);
                if t >= n && spawned && stop_at.is_none() {
                    // a few ticks more, so the particles spread
                    stop_at = Some(t + 5);
                }
                if stop_at == Some(t) {
                    break;
                }
            }
            self.check_outcome();
            self.outcome_since = -10.0;
            self.feedback.clear();
            self.paused = !live;
            self.hint_open = false;
            if let (Some(z), Some(p)) = (zoom, self.particles.last()) {
                let z = (z * self.default_view_zoom()).clamp(1.0, self.max_view_zoom());
                self.view_zoom = Some(z);
                self.view_center = Some((p.x, p.y));
            }
            return;
        }
        match name {
            "title" | "levels" => {
                self.screen = if name == "title" { Screen::Title } else { Screen::Levels };
                self.overlay = None;
            }
            "settings" => self.overlay = Some(Overlay::Settings),
            "play" | "running" | "menu" | "intro" | "won" | "lost" | "release" | "fit" | "nuked" | "hover" | "assign" => {
                let i = self.level_index;
                self.play_level(i);
                if name == "intro" {
                    self.intro_queue = Job::ALL.iter().copied().filter(|j| self.world.job_stock[*j as usize] > 0).collect();
                    self.overlay = Some(Overlay::JobIntro);
                    return;
                }
                self.overlay = None;
                if name == "play" {
                    return;
                }
                self.ready = false;
                match name {
                    "won" => {
                        let (_, world) = sim::solution::run_world(&self.level, 30 * 60 * 10);
                        self.world = world;
                        self.terrain_full_upload = true;
                    }
                    "nuked" => {
                        for _ in 0..30 * 12 {
                            self.world.step();
                        }
                        self.world.nuke();
                        for _ in 0..30 * 4 {
                            self.world.step();
                        }
                    }
                    "lost" => {
                        self.world.nuke();
                        for _ in 0..30 * 60 * 10 {
                            if self.world.outcome() != Outcome::Running {
                                break;
                            }
                            self.world.step();
                        }
                    }
                    _ => {
                        for _ in 0..30 * 12 {
                            self.world.step();
                        }
                    }
                }
                self.seen.clear();
                self.prev.clear();
                self.observe();
                self.check_outcome();
                self.outcome_since = -10.0;
                self.follow_center = self.follow_target();
                match name {
                    "menu" => self.overlay = Some(Overlay::Menu),
                    "hover" => {
                        // the mouse over the walker furthest along, for the highlight and its facing arrow
                        self.paused = true;
                        self.hint_open = false;
                        if let Some(i) = (0..self.world.walkers.len()).filter(|&i| self.world.walkers[i].is_active()).max_by_key(|&i| self.world.walkers[i].x) {
                            let [l, t, r, b] = self.draw_bounds(i);
                            let cam = self.camera();
                            self.pointer = Self::to_screen(&cam, (l + r) * 0.5, (t + b) * 0.5);
                            self.pointer_is_touch = false;
                        }
                    }
                    "fit" => self.toggle_fit(),
                    "assign" => {
                        // the first walker that can take the selected job takes it, for the assign effect
                        self.paused = true;
                        self.hint_open = false;
                        if let Some(i) = (0..self.world.walkers.len()).find(|&i| self.world.can_assign(i, self.selected)) {
                            let job = self.selected;
                            self.world.assign(i, job);
                            self.mark_assign(i, job);
                            let [l, t, r, b] = self.draw_bounds(i);
                            self.pointer = Self::to_screen(&self.camera(), (l + r) * 0.5, (t + b) * 0.5);
                            self.pointer_is_touch = true;
                            self.tap_highlight_until = f64::INFINITY;
                        }
                    }
                    "release" => {
                        // a stopper with another card selected, after its first tap: the Release bubble
                        let i = (0..self.world.walkers.len()).find(|&i| self.world.can_assign(i, Job::Stop));
                        if let Some(i) = i.filter(|&i| self.world.assign(i, Job::Stop)) {
                            self.world.step();
                            self.selected = Job::ALL.iter().copied().find(|j| *j != Job::Stop && self.world.job_stock[*j as usize] > 0).unwrap_or(Job::Dig);
                            self.release_ask = Some((i, f64::INFINITY));
                            self.paused = true;
                            let (x, y) = (self.world.walkers[i].x as f32, self.world.walkers[i].y as f32);
                            self.view_center = Some((x, y));
                        }
                    }
                    _ => {}
                }
            }
            _ => eprintln!("unknown screen {name}"),
        }
    }

    // ---- frame ----

    /// True when the world does not advance: paused, waiting to start, behind a panel, or off screen.
    fn frozen(&self) -> bool {
        self.paused || self.ready || self.overlay.is_some() || self.screen != Screen::Playing
    }

    /// Outcome as the player sees it: a nuked level keeps running until every fuse has burned down.
    pub(crate) fn shown_outcome(&self) -> Outcome {
        let o = self.world.outcome();
        let burning = self.world.nuked
            && self.world.walkers.iter().any(|w| w.fuse.is_some() || matches!(w.state, State::Exploding { .. }));
        if o == Outcome::Lost && burning { Outcome::Running } else { o }
    }

    /// Pauses a running level, for example when the window loses focus. Does nothing on other screens.
    pub fn auto_pause(&mut self) {
        self.arrows = [false; 4];
        self.mouse_pan = None;
        if self.debug_view || self.screen != Screen::Playing || self.ready || self.overlay.is_some() {
            return;
        }
        if self.shown_outcome() == Outcome::Running {
            self.paused = true;
        }
    }

    /// The window lost the keyboard focus: pauses a running level.
    pub fn focus_lost(&mut self) {
        self.auto_pause();
    }

    /// Arrow key pressed or released. Held arrows move the view, or scroll the level list.
    pub fn arrow(&mut self, a: Arrow, down: bool) {
        let k = match a {
            Arrow::Left => 0,
            Arrow::Right => 1,
            Arrow::Up => 2,
            Arrow::Down => 3,
        };
        if down && !self.arrows[k] && self.screen == Screen::Levels && self.overlay.is_none() {
            self.turn_map(if k == 0 || k == 2 { -1 } else { 1 });
        }
        self.arrows[k] = down;
    }

    /// Advances the simulation by real time `dt` seconds and draws one frame.
    pub fn frame(&mut self, dt: f64) {
        let cam = self.prepare_frame(dt);
        self.renderer.render(cam, &self.quads, [0.03, 0.04, 0.08, 1.0]);
    }

    /// Capture the current game without advancing the simulation.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn screenshot(&mut self, path: &std::path::Path) -> Result<(), String> {
        let cam = self.prepare_frame(0.0);
        let (width, height) = self.renderer.size();
        let rgba = self.renderer.capture(cam, &self.quads, [0.03, 0.04, 0.08, 1.0])?;
        let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&rgba).map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())
    }

    fn prepare_frame(&mut self, dt: f64) -> render::Camera {
        let dt = dt.clamp(0.0, 0.25);
        self.time += dt;
        if !self.settings.reduce_motion && self.overlay.is_none() && (self.screen == Screen::Title || !self.paused) {
            self.portal_time += dt;
        }
        self.update_motion();
        self.update_marks();
        self.update_coach();
        self.update_save_stars();
        let speed = f64::from(self.speed);
        if !self.frozen() {
            let speed = speed * self.coach_speed();
            self.acc += dt * speed;
            while self.acc >= STEP_SECS {
                self.capture_prev();
                self.world.step();
                self.observe();
                self.acc -= STEP_SECS;
            }
            self.update_particles(dt as f32 * speed as f32);
        }
        self.update_camera(dt as f32);
        if self.screen == Screen::Playing && self.ambient_sprites.is_some() {
            self.ambient.update((dt * speed) as f32, &self.world);
        }
        if self.screen == Screen::Playing {
            self.check_outcome();
            self.update_result();
            // confetti keeps falling while the result shows, even when the level ended paused
            if self.frozen() && self.shown_outcome() != Outcome::Running && self.overlay.is_none() {
                self.update_particles(dt as f32);
            }
        }
        self.upload_terrain();
        if self.pits_dirty && self.time - self.pits_at >= 0.5 {
            self.pits = juice::find_pits(&self.world.terrain);
            self.pits_dirty = false;
            self.pits_at = self.time;
        }
        self.update_scenery();
        let mut cam = self.camera();
        if self.screen == Screen::Playing {
            let (dx, dy) = self.shake_offset();
            cam.origin[0] += dx / cam.zoom;
            cam.origin[1] += dy / cam.zoom;
        }
        let mut q = std::mem::take(&mut self.quads);
        q.clear();
        match self.screen {
            Screen::Title => self.draw_title(&mut q),
            Screen::Levels => self.draw_levels(&mut q),
            Screen::Playing => {
                self.draw_world(&mut q, &cam);
                self.draw_ui(&mut q, &cam);
            }
        }
        match self.overlay {
            Some(Overlay::Menu) => self.draw_menu(&mut q),
            Some(Overlay::Settings) => self.draw_settings(&mut q),
            Some(Overlay::JobIntro) => self.draw_intro(&mut q),
            None => {}
        }
        self.draw_fade(&mut q);
        if self.debug_pointer {
            let (x, y) = self.pointer;
            let red = [1.0, 0.2, 0.3, 1.0];
            q.push(Quad::rounded(Space::Screen, x - 40.0, y - 1.5, 80.0, 3.0, 0.0, red));
            q.push(Quad::rounded(Space::Screen, x - 1.5, y - 40.0, 3.0, 80.0, 0.0, red));
        }
        self.renderer.set_time(self.time as f32);
        self.quads = q;
        cam
    }

    /// Turns a change of outcome into music, haptics and a saved result. Runs every frame, so a
    /// Finish pressed while paused is recorded too.
    fn check_outcome(&mut self) {
        let mut out = Vec::new();
        let outcome = self.shown_outcome();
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
            if outcome != Outcome::Running {
                self.result_best_before = self.record(self.level_index).map_or(0, |r| r.best);
                self.result_flags = 0;
                self.record_result(outcome == Outcome::Won);
            }
            if outcome == Outcome::Won {
                let e = self.level.exit;
                self.spawn_fx(Fx::Confetti { x: e.x + e.w / 2, y: e.y + e.h / 3, n: 20 });
            }
            self.seen_outcome = outcome;
            self.outcome_since = self.time;
        }
        for f in out {
            self.emit(f);
        }
    }

    /// Compares the world with the last tick and turns changes into feedback and particles.
    fn observe(&mut self) {
        let mut out = Vec::new();
        let mut fx = Vec::new();
        let mut countdown = false;
        let mut work = None;
        let mut moves = Vec::new();
        let mut stars = Vec::new();
        let mut shakes = Vec::new();
        for (i, w) in self.world.walkers.iter().enumerate() {
            let fuse_secs = w.fuse.map(|f| f.div_ceil(30));
            let now = Seen { state: w.state, x: w.x, y: w.y, fuse_secs };
            let Some(old) = self.seen.get(i).copied() else {
                // no spawn sound: a cue every couple of seconds wore on players
                self.seen.push(now);
                continue;
            };
            self.seen[i] = now;
            if old.x != w.x {
                moves.push((old.x, w.x, w.y, w.dir, w.state));
            }
            let mat = self.prev.get(i).map_or(sim::Material::Air, |p| p.mat);
            if std::mem::discriminant(&old.state) != std::mem::discriminant(&w.state) {
                match w.state {
                    State::Splat { .. } => {
                        out.push(Feedback::Sound(Cue::Splat));
                        out.push(Feedback::Haptic(Haptic::Light));
                        shakes.push((2.0, 0.1));
                        fx.push(Fx::Splat { x: w.x, y: w.y });
                    }
                    State::Vanishing { .. } => {
                        out.push(Feedback::Sound(Cue::Drown));
                        let top = self.world.level.water.iter().find(|r| r.contains(w.x, w.y)).map_or(w.y, |r| r.y);
                        fx.push(Fx::Splash { x: w.x, y: top });
                    }
                    State::Exploding { .. } => {
                        shakes.push((5.0, 0.25));
                        out.push(Feedback::Sound(Cue::Explode));
                        out.push(Feedback::Haptic(Haptic::Light));
                        fx.push(Fx::Burst { x: w.x, y: w.y });
                    }
                    State::Exiting { .. } => {
                        out.push(Feedback::Sound(Cue::Saved));
                        fx.push(Fx::Sparkle { x: w.x, y: w.y });
                        stars.push((w.x as f32, w.y as f32 - walker::HEIGHT as f32 * 0.6));
                    }
                    State::Shrug { .. } => out.push(Feedback::Sound(Cue::Shrug)),
                    State::Gliding => {
                        out.push(Feedback::Sound(Cue::GlideOpen));
                        fx.push(Fx::Leaves { x: w.x, y: w.y, dir: w.dir });
                    }
                    State::ClimbOver { .. } => out.push(Feedback::Sound(Cue::ClimbOver)),
                    State::Launched { .. } => {
                        out.push(Feedback::Sound(Cue::SpringLaunch));
                        fx.push(Fx::Spring { x: w.x, y: w.y });
                    }
                    State::Frozen => {
                        out.push(Feedback::Sound(Cue::Freeze));
                        out.push(Feedback::Haptic(Haptic::Medium));
                        fx.push(Fx::Shards { x: w.x, y: w.y });
                    }
                    _ => {}
                }
            } else {
                match (old.state, w.state) {
                    (State::Digging { .. }, State::Digging { .. }) if old.y != w.y => {
                        work = work.or(Some(Cue::Dig));
                        self.landscape.dig(w.x, w.y, self.time);
                        fx.push(Fx::Dig { x: w.x, y: w.y, mat });
                    }
                    (State::Tunneling { .. }, State::Tunneling { .. }) if old.x != w.x => {
                        if mat.diggable() {
                            if w.x % 3 == 0 {
                                work = work.or(Some(Cue::Tunnel));
                            }
                            fx.push(Fx::Tunnel { x: w.x, y: w.y, dir: w.dir, mat });
                        }
                    }
                    (State::Building { planks: a, .. }, State::Building { planks: b, .. }) if b < a => {
                        if a <= juice::RAMP_WARN_PLANKS {
                            // the flashing plank counter still warns above 1x
                            if self.speed == 1 {
                                out.push(Feedback::Sound(Cue::PlankLow));
                            }
                        } else {
                            work = work.or(Some(Cue::Plank));
                        }
                        fx.push(Fx::Plank { x: old.x, y: old.y, dir: w.dir });
                    }
                    _ => {}
                }
            }
            if fuse_secs.is_some() && fuse_secs != old.fuse_secs {
                countdown = true;
            }
        }
        if let Some(c) = work.filter(|_| juice::work_cue_allowed(self.speed > 1, self.time, self.last_work_cue)) {
            self.last_work_cue = self.time;
            out.push(Feedback::Sound(c));
        }
        // the numbers above the walkers still count above 1x
        if countdown && self.speed == 1 {
            out.push(Feedback::Sound(Cue::Countdown));
        }
        if self.world.springs.len() > self.seen_springs {
            out.push(Feedback::Sound(Cue::SpringPlace));
        }
        self.seen_springs = self.world.springs.len();
        for (x, y) in stars {
            self.save_stars.push((self.time, x, y));
            // a light tap per save, at most one every 120 ms
            if self.time - self.save_haptic_at >= 0.12 {
                self.save_haptic_at = self.time;
                out.push(Feedback::Haptic(Haptic::Light));
            }
        }
        for (amp, secs) in shakes {
            self.start_shake(amp, secs);
        }
        let quota = self.level.quota;
        if self.seen_saved < quota && self.world.saved >= quota {
            // the quota moment: the gate flashes, a small burst, the star chime
            self.quota_at = self.time;
            out.push(Feedback::Sound(Cue::Star));
            out.push(Feedback::Haptic(Haptic::Success));
            let e = self.level.exit;
            fx.push(Fx::Confetti { x: e.x + e.w / 2, y: e.y + e.h / 3, n: 10 });
        }
        self.seen_saved = self.world.saved;
        if self.coach.is_some() {
            for (ox, x, y, dir, st) in moves {
                self.coach_watch(ox, x, y, dir, st);
            }
        }
        for f in out {
            self.emit(f);
        }
        for f in fx {
            self.spawn_fx(f);
        }
    }

    /// Starts a screen shake unless a stronger one is still running, or motion is reduced.
    pub(crate) fn start_shake(&mut self, amp: f32, secs: f32) {
        if self.settings.reduce_motion {
            return;
        }
        let (t0, a0, d0) = self.shake;
        let left = a0 * (1.0 - ((self.time - t0) as f32 / d0.max(1e-3))).max(0.0);
        if amp >= left {
            self.shake = (self.time, amp, secs);
        }
    }

    /// Screen shake offset in physical pixels now, decaying to zero.
    fn shake_offset(&self) -> (f32, f32) {
        let (t0, amp, secs) = self.shake;
        let t = (self.time - t0) as f32;
        if t < 0.0 || t >= secs || self.settings.reduce_motion {
            return (0.0, 0.0);
        }
        let k = amp * (1.0 - t / secs) * self.play_scale();
        ((t * 97.0).sin() * k, (t * 71.0 + 1.3).cos() * k)
    }

    /// Ends stars that reached the Saved pill; each arrival bumps the pill.
    fn update_save_stars(&mut self) {
        let now = self.time;
        let before = self.save_stars.len();
        self.save_stars.retain(|(t0, _, _)| now - t0 < juice::STAR_FLY_SECS);
        if self.save_stars.len() < before {
            self.saved_pop_at = now;
        }
    }

    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng & 0xffff) as f32 / 65535.0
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
            self.landscape.rebuild(t, &self.level);
            self.pits_dirty = true;
        }
    }

    // ---- walkers ----

    pub(crate) fn anim_id(&self, w: &Walker) -> Option<&'static str> {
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
    pub(crate) fn walker_bounds(&self, w: &Walker) -> [f32; 4] {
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
    /// Prefers walkers that can take the selected job, then the nearest; in a two-way crowd, the one
    /// facing the side the pointer is on.
    pub(crate) fn walker_at(&self, x: f32, y: f32, touch: bool) -> Option<usize> {
        let cam = self.camera();
        let (wx, wy) = Self::to_world(&cam, x, y);
        let s = self.play_scale();
        let pad = (if touch { PICK_TOUCH } else { PICK_MOUSE }) * s / cam.zoom;
        let cands: Vec<hud::Cand> = self
            .world
            .walkers
            .iter()
            .enumerate()
            .filter(|(_, w)| w.is_active())
            .filter_map(|(i, w)| {
                // the drawn place, so the hover matches the interpolated sprite
                let [l, t, r, b] = self.draw_bounds(i);
                let inside = wx >= l - pad && wx <= r + pad && wy >= t - pad && wy <= b + pad;
                inside.then(|| {
                    let (cx, cy) = ((l + r) * 0.5, (t + b) * 0.5);
                    // horizontal distance counts double: crowds stand side by side
                    let d = (((cx - wx) * 2.0).powi(2) + (cy - wy).powi(2)).sqrt() * cam.zoom;
                    // a tap on a stopper always does something: release, or ask to release
                    let usable = self.world.can_assign(i, self.selected) || w.state == State::Stopping;
                    hud::Cand { index: i, cx: Self::to_screen(&cam, cx, cy).0, dist: d, dir: w.dir, usable }
                })
            })
            .collect();
        hud::pick(&cands, x, PICK_NEAR * s)
    }
}

/// The star goal of a level: as many walkers as its reference solution saves, so the star is
/// always reachable, even where crystals, stoppers or an early rush cost walkers. A level
/// without a solution asks for every walker.
/// The game name as the title screen draws it.
pub(crate) const GAME_NAME: &str = "Stellings";

pub(crate) fn star_target(level: &Level) -> u32 {
    if level.solution.is_empty() {
        return level.walker_count;
    }
    let saved = sim::solution::run(level, sim::solution::MAX_TICKS).saved;
    saved.clamp(level.quota, level.walker_count)
}
