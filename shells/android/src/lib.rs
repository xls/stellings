//! Android shell: NativeActivity host for the game. All game logic lives in the `game` crate.
//!
//! The Java side (`app/src/main/java/com/example/stellings/MainActivity.java`) subclasses
//! NativeActivity for immersive mode, safe area insets and the back gesture. This library is
//! the activity's native code (`android.app.lib_name` = `stellings_android`).

#![cfg(target_os = "android")]

mod assets;
mod platform;

use std::time::{Duration, Instant};

use android_activity::input::{InputEvent, KeyAction, Keycode, MotionAction};
use android_activity::{AndroidApp, InputStatus, MainEvent, PollEvent};
use game::render::wgpu;
use game::{Feedback, Game, Key, TouchPhase};

use crate::assets::Assets;
use crate::platform::Platform;

/// Longest frame step after a stall, in seconds, so the game does not jump ahead.
const MAX_DT: f64 = 0.1;

struct Shell {
    app: AndroidApp,
    platform: Platform,
    instance: wgpu::Instance,
    assets: Option<Assets>,
    game: Option<Game>,
    /// Level to restore when the game is created again for a new window.
    level_index: usize,
    size: (u32, u32),
    ui_scale: f32,
    insets_generation: u64,
    last: Option<Instant>,
    quit: bool,
}

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("stellings"),
    );
    log::info!("android_main start, sdk {}", AndroidApp::sdk_version());

    let platform = Platform::new(&app);
    let assets = match Assets::load(&app.asset_manager()) {
        Ok(a) => Some(a),
        Err(e) => {
            log::error!("assets not loaded, using built-in level and placeholders: {e}");
            None
        }
    };
    let mut shell = Shell {
        platform,
        instance: wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle()),
        assets,
        game: None,
        level_index: 0,
        size: (0, 0),
        ui_scale: 1.0,
        insets_generation: 0,
        last: None,
        quit: false,
        app: app.clone(),
    };

    while !shell.quit {
        // Block while there is nothing to draw, otherwise poll and draw every frame.
        let timeout = if shell.game.is_some() {
            Some(Duration::ZERO)
        } else {
            None
        };
        app.poll_events(timeout, |event| {
            if let PollEvent::Main(main) = event {
                shell.main_event(main);
            }
        });
        shell.input();
        if shell.platform.take_back()
            && let Some(g) = shell.game.as_mut()
        {
            // back opens the menu in play, goes back from level select and settings, closes panels
            g.key(Key::Menu);
        }
        shell.frame();
    }
    log::info!("android_main end");
}

impl Shell {
    fn main_event(&mut self, event: MainEvent<'_>) {
        match event {
            MainEvent::InitWindow { .. } => self.attach_window(),
            MainEvent::TerminateWindow { .. } => self.detach_window(),
            MainEvent::WindowResized { .. }
            | MainEvent::ConfigChanged { .. }
            | MainEvent::ContentRectChanged { .. }
            | MainEvent::InsetsChanged { .. }
            | MainEvent::RedrawNeeded { .. } => self.update_metrics(),
            MainEvent::Resume { .. } | MainEvent::Pause => self.last = None,
            MainEvent::Destroy => self.quit = true,
            _ => {}
        }
    }

    /// Creates the surface and the game for a new native window.
    fn attach_window(&mut self) {
        // A second InitWindow without TerminateWindow: keep the level index of the old game.
        self.detach_window();
        let Some(window) = self.app.native_window() else {
            return;
        };
        let (w, h) = (window.width().max(1) as u32, window.height().max(1) as u32);
        // The surface owns a reference to the window, so it stays valid until the surface drops.
        let surface = match self
            .instance
            .create_surface(wgpu::SurfaceTarget::Window(Box::new(window)))
        {
            Ok(s) => s,
            Err(e) => {
                log::error!("create surface: {e}");
                return;
            }
        };
        // SURFACE SWAP: once the game crate can take a new surface, keep the Game alive across
        // windows and hand the surface over here instead, so the level in progress survives:
        //     if let Some(g) = self.game.as_mut() { g.attach_surface(surface, w, h); return; }
        let mut game = match pollster::block_on(Game::create(&self.instance, surface, w, h)) {
            Ok(g) => g,
            Err(e) => {
                log::error!("game startup failed: {e}");
                return;
            }
        };
        if let Some(a) = &self.assets {
            a.apply(&mut game);
        }
        // progress and settings live in the app's internal files folder
        match self.app.internal_data_path() {
            Some(dir) => game.set_storage(Box::new(game::FileStorage::new(dir))),
            None => log::warn!("no internal data path, progress is not saved"),
        }
        if self.level_index < game.level_count() {
            game.select_level(self.level_index);
        }
        self.size = (w, h);
        self.ui_scale = density_scale(&self.app);
        game.set_ui_scale(self.ui_scale);
        let (serial, [l, t, r, b]) = self.platform.insets();
        self.insets_generation = serial;
        game.set_safe_area(l, t, r, b);
        self.game = Some(game);
        self.last = None;
        log::info!("window attached {w}x{h}, scale {}", self.ui_scale);
    }

    /// Drops the surface before Android destroys the window. Without a surface swap in the game
    /// crate this drops the whole game; the level index is kept and restored on the next window.
    fn detach_window(&mut self) {
        // SURFACE SWAP: once the game crate can release its surface, call that here and keep
        // the Game:     if let Some(g) = self.game.as_mut() { g.release_surface(); return; }
        if let Some(g) = self.game.take() {
            self.level_index = g.level_index();
        }
        self.last = None;
        log::info!("window detached, level {}", self.level_index + 1);
    }

    /// Picks up size, density and safe area changes: rotation, fold, multi-window resize.
    fn update_metrics(&mut self) {
        let Some(game) = self.game.as_mut() else {
            return;
        };
        if let Some(window) = self.app.native_window() {
            let size = (window.width().max(1) as u32, window.height().max(1) as u32);
            if size != self.size {
                self.size = size;
                game.resize(size.0, size.1);
            }
        }
        let scale = density_scale(&self.app);
        if scale != self.ui_scale {
            self.ui_scale = scale;
            game.set_ui_scale(scale);
        }
    }

    fn input(&mut self) {
        let Ok(mut iter) = self.app.input_events_iter() else {
            return;
        };
        let game = &mut self.game;
        let platform = &self.platform;
        loop {
            let more = iter.next(|event| match event {
                InputEvent::MotionEvent(m) => {
                    let Some(g) = game.as_mut() else {
                        return InputStatus::Unhandled;
                    };
                    let single = |phase| {
                        let p = m.pointer_at_index(m.pointer_index());
                        (phase, p.pointer_id(), p.x(), p.y())
                    };
                    match m.action() {
                        MotionAction::Down | MotionAction::PointerDown => {
                            let (ph, id, x, y) = single(TouchPhase::Start);
                            g.touch(id as u64, ph, x, y);
                        }
                        MotionAction::Up | MotionAction::PointerUp => {
                            let (ph, id, x, y) = single(TouchPhase::End);
                            g.touch(id as u64, ph, x, y);
                        }
                        MotionAction::Move => {
                            for p in m.pointers() {
                                g.touch(p.pointer_id() as u64, TouchPhase::Move, p.x(), p.y());
                            }
                        }
                        MotionAction::Cancel => {
                            for p in m.pointers() {
                                g.touch(p.pointer_id() as u64, TouchPhase::Cancel, p.x(), p.y());
                            }
                        }
                        _ => return InputStatus::Unhandled,
                    }
                    InputStatus::Handled
                }
                InputEvent::KeyEvent(k) => match k.key_code() {
                    Keycode::Back => {
                        if k.action() == KeyAction::Up {
                            platform.request_back();
                        }
                        InputStatus::Handled
                    }
                    _ => InputStatus::Unhandled,
                },
                _ => InputStatus::Unhandled,
            });
            if !more {
                break;
            }
        }
    }

    fn frame(&mut self) {
        self.update_metrics();
        let Some(game) = self.game.as_mut() else {
            return;
        };
        let (serial, [l, t, r, b]) = self.platform.insets();
        if serial != self.insets_generation {
            self.insets_generation = serial;
            game.set_safe_area(l, t, r, b);
        }
        let now = Instant::now();
        let dt = self
            .last
            .map_or(0.0, |l| (now - l).as_secs_f64())
            .min(MAX_DT);
        self.last = Some(now);
        game.frame(dt);
        for fb in game.drain_feedback() {
            match fb {
                Feedback::Haptic(h) => self.platform.haptic(&self.app, h),
                other => route_audio(other),
            }
        }
    }
}

/// AUDIO HOOK: route Sound and Music events to the audio crate here once it lands
/// (cpal with the AAudio or Oboe backend). Called on the native main thread once per event.
fn route_audio(fb: Feedback) {
    match fb {
        Feedback::Sound(_cue) => {}
        Feedback::Music(_tune) => {}
        Feedback::Haptic(_) => {}
    }
}

/// Physical pixels per density-independent pixel (dpi / 160).
fn density_scale(app: &AndroidApp) -> f32 {
    app.config().density().map_or(1.0, |dpi| dpi as f32 / 160.0)
}
