//! Desktop shell: window, events and frame timing. All game logic lives in the `game` crate.

mod platform;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use game::render::wgpu;
use game::{Arrow, Button, FileStorage, Game, Key, MixerSettings};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

struct App {
    window: Option<Arc<Window>>,
    game: Option<Game>,
    last: Option<Instant>,
    audio: Arc<std::sync::Mutex<game::sound::Audio>>,
    /// Mixer settings last applied to the audio engine.
    mixer: Option<MixerSettings>,
    /// Keeps the audio device open. None when no device is available.
    _output: Option<audio::OutputHandle>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        // hidden: --size WxH sets the window size in physical pixels, for screenshots
        let size = arg("--size").and_then(|s| s.split_once('x').and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))));
        let screenshot = arg("--screenshot").map(PathBuf::from);
        let attrs = Window::default_attributes().with_title("Stellings").with_visible(screenshot.is_none());
        let attrs = match size {
            Some((w, h)) => attrs.with_inner_size(winit::dpi::PhysicalSize::new(w, h)),
            None => attrs.with_inner_size(winit::dpi::LogicalSize::new(1280.0, 760.0)),
        };
        // hidden: --quiet opens the window without focus and off-screen, for screenshots
        let attrs = if std::env::args().any(|a| a == "--quiet") {
            attrs.with_active(false).with_position(winit::dpi::PhysicalPosition::new(-30000, 0))
        } else {
            attrs
        };
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        let size = window.inner_size();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance.create_surface(window.clone()).expect("create surface");
        let game = pollster::block_on(Game::create(&instance, surface, size.width, size.height));
        match game {
            Ok(mut g) => {
                g.set_ui_scale(scale_override().unwrap_or(window.scale_factor() as f32));
                // hidden: STELLINGS_INSETS=l,t,r,b fakes a safe area in physical pixels, for phone screenshots
                if let Some([l, t, r, b]) = insets_override() {
                    g.set_safe_area(l, t, r, b);
                }
                match load_font(&mut g) {
                    Ok(()) => {}
                    Err(e) => eprintln!("font not loaded: {e}"),
                }
                reload_sprites(&mut g);
                if let Some(path) = arg("--scenario").filter(|_| screenshot.is_some()) {
                    let json = std::fs::read_to_string(path).expect("read screenshot scenario");
                    g.load_levels(&[&json]).expect("load screenshot scenario");
                    g.play_level(0);
                } else {
                    match load_levels(&mut g) {
                        Ok(n) => println!("loaded {n} levels"),
                        Err(e) => eprintln!("levels not loaded, using the built-in level: {e}"),
                    }
                }
                // hidden: --data-dir PATH keeps saves somewhere else, for tests
                if screenshot.is_none() {
                    if let Some(dir) = arg("--data-dir").map(PathBuf::from).or_else(platform::data_dir) {
                        println!("saves in {}", dir.display());
                        g.set_storage(Box::new(FileStorage::new(dir)));
                    } else {
                        eprintln!("no data folder, progress is not saved");
                    }
                }
                if let Some(i) = arg("--level").and_then(|n| n.parse::<usize>().ok()) {
                    g.play_level(i.saturating_sub(1));
                }
                // hidden: --touch uses the touch screen layout without a touch screen, for screenshots
                if std::env::args().any(|a| a == "--touch") {
                    g.set_touch_ui(true);
                }
                // hidden: --screen NAME opens a screen directly, for screenshots
                if let Some(name) = arg("--screen") {
                    g.debug_screen(&name);
                }
                if let Some(path) = screenshot {
                    g.screenshot(&path).expect("write screenshot");
                    event_loop.exit();
                    return;
                }
                self.game = Some(g);
            }
            Err(e) => {
                eprintln!("startup failed: {e}");
                event_loop.exit();
                return;
            }
        }
        window.request_redraw();
        self.window = Some(window);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let (Some(game), Some(window)) = (self.game.as_mut(), self.window.as_ref()) else { return };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(s) => game.resize(s.width, s.height),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                game.set_ui_scale(scale_override().unwrap_or(scale_factor as f32))
            }
            WindowEvent::Focused(false) => game.focus_lost(),
            WindowEvent::CursorMoved { position, .. } => game.pointer_moved(position.x as f32, position.y as f32),
            WindowEvent::MouseInput { state: ElementState::Released, button, .. } => {
                let b = if button == MouseButton::Left { Button::Primary } else { Button::Secondary };
                let (x, y) = game.pointer();
                game.pointer_up(x, y, b);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 60.0,
                };
                let (x, y) = game.pointer();
                game.scroll(steps, x, y);
            }
            WindowEvent::Touch(t) => {
                let phase = match t.phase {
                    TouchPhase::Started => game::TouchPhase::Start,
                    TouchPhase::Moved => game::TouchPhase::Move,
                    TouchPhase::Ended => game::TouchPhase::End,
                    TouchPhase::Cancelled => game::TouchPhase::Cancel,
                };
                game.touch(t.id, phase, t.location.x as f32, t.location.y as f32);
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button, .. } => {
                if std::env::var_os("DEBUG_INPUT").is_some() {
                    eprintln!("mouse {button:?} at {:?}", game.pointer());
                }
                let b = if button == MouseButton::Left { Button::Primary } else { Button::Secondary };
                let (x, y) = game.pointer();
                game.pointer_down(x, y, b);
            }
            WindowEvent::KeyboardInput { event, .. } if arrow_for(event.physical_key).is_some() => {
                if let Some(a) = arrow_for(event.physical_key) {
                    game.arrow(a, event.state == ElementState::Pressed);
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !event.repeat => {
                if std::env::var_os("DEBUG_INPUT").is_some() {
                    eprintln!("key {:?}", event.physical_key);
                }
                let key = match event.physical_key {
                    PhysicalKey::Code(KeyCode::KeyP) | PhysicalKey::Code(KeyCode::Space) => Some(Key::Pause),
                    PhysicalKey::Code(KeyCode::KeyF) => Some(Key::FastForward),
                    PhysicalKey::Code(KeyCode::KeyR) => Some(Key::Restart),
                    PhysicalKey::Code(KeyCode::KeyN) => Some(Key::Nuke),
                    PhysicalKey::Code(KeyCode::Enter) | PhysicalKey::Code(KeyCode::PageDown) => Some(Key::NextLevel),
                    PhysicalKey::Code(KeyCode::PageUp) => Some(Key::PrevLevel),
                    PhysicalKey::Code(KeyCode::KeyM) => Some(Key::Mute),
                    PhysicalKey::Code(KeyCode::Digit1) => Some(Key::Job(0)),
                    PhysicalKey::Code(KeyCode::Digit2) => Some(Key::Job(1)),
                    PhysicalKey::Code(KeyCode::Digit3) => Some(Key::Job(2)),
                    PhysicalKey::Code(KeyCode::Digit4) => Some(Key::Job(3)),
                    PhysicalKey::Code(KeyCode::Digit5) => Some(Key::Job(4)),
                    PhysicalKey::Code(KeyCode::Digit6) => Some(Key::Job(5)),
                    PhysicalKey::Code(KeyCode::Digit7) => Some(Key::Job(6)),
                    PhysicalKey::Code(KeyCode::Digit8) => Some(Key::Job(7)),
                    PhysicalKey::Code(KeyCode::F5) => {
                        reload_sprites(game);
                        None
                    }
                    PhysicalKey::Code(KeyCode::Escape) => Some(Key::Menu),
                    _ => None,
                };
                if let Some(k) = key {
                    game.key(k);
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = self.last.map_or(0.0, |l| (now - l).as_secs_f64());
                self.last = Some(now);
                game.frame(dt);
                let events = game.drain_feedback();
                if let Ok(mut a) = self.audio.lock() {
                    let mixer = game.mixer();
                    if self.mixer != Some(mixer) {
                        a.set_mixer_settings(mixer);
                        self.mixer = Some(mixer);
                    }
                    for f in events {
                        game::sound::play(&mut a, f);
                    }
                }
                window.request_redraw();
            }
            _ => {}
        }
    }
}

/// Arrow keys pan the view while held.
fn arrow_for(key: PhysicalKey) -> Option<Arrow> {
    match key {
        PhysicalKey::Code(KeyCode::ArrowLeft) => Some(Arrow::Left),
        PhysicalKey::Code(KeyCode::ArrowRight) => Some(Arrow::Right),
        PhysicalKey::Code(KeyCode::ArrowUp) => Some(Arrow::Up),
        PhysicalKey::Code(KeyCode::ArrowDown) => Some(Arrow::Down),
        _ => None,
    }
}

/// Hidden: STELLINGS_SCALE sets the interface scale, for screenshots that stand in for a phone.
fn scale_override() -> Option<f32> {
    std::env::var("STELLINGS_SCALE").ok()?.parse().ok()
}

fn insets_override() -> Option<[f32; 4]> {
    let v: Vec<f32> = std::env::var("STELLINGS_INSETS").ok()?.split(',').filter_map(|p| p.trim().parse().ok()).collect();
    <[f32; 4]>::try_from(v).ok()
}

/// Value after a command line flag.
fn arg(flag: &str) -> Option<String> {
    std::env::args().skip_while(|a| a != flag).nth(1)
}

/// Finds an `assets` folder with a `full` atlas folder in or above one of the platform's search roots.
fn assets_dir() -> Option<PathBuf> {
    platform::asset_roots()
        .into_iter()
        .flat_map(|s| s.ancestors().map(|a| a.join("assets")).collect::<Vec<_>>())
        .find(|d| d.join("full").is_dir())
}

fn load_font(game: &mut Game) -> Result<(), String> {
    let dir = assets_dir().ok_or("no assets folder found")?;
    let ttf = std::fs::read(dir.join("fonts").join("Fredoka.ttf")).map_err(|e| e.to_string())?;
    game.load_font(&ttf)?;
    if let Ok(bold) = std::fs::read(dir.join("fonts").join("Fredoka-Bold.ttf")) {
        game.load_bold_font(&bold)?;
    }
    Ok(())
}

/// Loads every atlas page in assets/full: each json that names its own image in meta.image.
fn load_sprites(game: &mut Game) -> Result<(PathBuf, usize), String> {
    let dir = assets_dir().ok_or("no assets folder with a full folder found")?.join("full");
    let mut jsons: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    jsons.sort();
    let mut pages = Vec::new();
    for p in jsons {
        let json = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let Ok(image) = game::Sprites::page_image(&json) else { continue };
        let png = std::fs::read(dir.join(&image)).map_err(|e| format!("{image}: {e}"))?;
        pages.push((json, png));
    }
    let refs: Vec<(&str, &[u8])> = pages.iter().map(|(j, p)| (j.as_str(), p.as_slice())).collect();
    game.load_sprites(&refs)?;
    Ok((dir, refs.len()))
}

/// Loads assets/levels/*.json in file name order.
fn load_levels(game: &mut Game) -> Result<usize, String> {
    let dir = assets_dir().ok_or("no assets folder found")?.join("levels");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    let texts = files.iter().map(|p| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))).collect::<Result<Vec<_>, _>>()?;
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    game.load_levels(&refs)
}

/// Loads assets/terrain/<name>.png for each name in game::TERRAIN_TEXTURES. Missing files are skipped.
fn load_terrain(game: &mut Game) -> Result<usize, String> {
    let dir = assets_dir().ok_or("no assets folder found")?.join("terrain");
    let files: Vec<(&str, Vec<u8>)> =
        game::TERRAIN_TEXTURES.iter().filter_map(|n| std::fs::read(dir.join(format!("{n}.png"))).ok().map(|b| (*n, b))).collect();
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(n, b)| (*n, b.as_slice())).collect();
    game.load_terrain_textures(&refs)
}

fn reload_sprites(game: &mut Game) {
    match load_sprites(game) {
        Ok((dir, n)) => println!("loaded {n} atlas pages from {}", dir.display()),
        Err(e) => eprintln!("sprites not loaded, using placeholders: {e}"),
    }
    match load_terrain(game) {
        Ok(n) => println!("loaded {n} terrain textures"),
        Err(e) => eprintln!("terrain textures not loaded, using the procedural look: {e}"),
    }
    match load_ambient(game) {
        Ok(()) => println!("loaded the ambient critters"),
        Err(e) => eprintln!("ambient critters not loaded, levels have none: {e}"),
    }
}

/// Loads assets/ambient/ambient.json and its image. Optional.
fn load_ambient(game: &mut Game) -> Result<(), String> {
    let dir = assets_dir().ok_or("no assets folder found")?.join("ambient");
    let json = std::fs::read_to_string(dir.join("ambient.json")).map_err(|e| format!("ambient.json: {e}"))?;
    let image = game::Sprites::page_image(&json)?;
    let png = std::fs::read(dir.join(&image)).map_err(|e| format!("{image}: {e}"))?;
    game.load_ambient(&json, &png)
}

fn main() {
    let event_loop = EventLoop::new().expect("event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    let sound = Arc::new(std::sync::Mutex::new(game::sound::Audio::new(48_000)));
    let output = if arg("--screenshot").is_some() {
        None
    } else {
        match audio::start_output(sound.clone()) {
            Ok(o) => {
                println!("audio: {} Hz, {} channels", o.sample_rate(), o.channels());
                Some(o)
            }
            Err(e) => {
                eprintln!("audio unavailable: {e}");
                None
            }
        }
    };
    let mut app = App { window: None, game: None, last: None, audio: sound, mixer: None, _output: output };
    event_loop.run_app(&mut app).expect("run");
}
