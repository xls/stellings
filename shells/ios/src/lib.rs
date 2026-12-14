//! iOS and iPadOS shell: a C ABI over `game::Game` for the native UIKit host app in `shells/ios/App`.
//! No winit. The Swift side owns the CAMetalLayer, the CADisplayLink, touches, haptics and lifecycle.
//!
//! Threading: call every function on the main thread only.
//! The C declarations live in `include/stellings.h`. Keep both files in step.

use std::collections::VecDeque;
use std::ffi::{CStr, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use game::{Cue, Feedback, Game, Haptic, Key, TouchPhase, Tune};

/// Opaque handle passed to the host as `StellingsGame *`.
pub struct Handle {
    game: Game,
    /// Lifecycle pause from the host. While set, `frame` draws nothing and submits no GPU work.
    suspended: bool,
    /// Feedback drained from the game and not yet polled by the host.
    pending: VecDeque<u32>,
    size: (u32, u32),
    /// SID engine shared with the CoreAudio output thread.
    audio: Arc<Mutex<game::sound::Audio>>,
    /// Keeps the output stream open. None when no audio device is available.
    output: Option<audio::OutputHandle>,
    /// Mixer settings last applied to the audio engine.
    mixer: Option<game::MixerSettings>,
}

// ---- feedback codes (mirror include/stellings.h) ----

pub const FEEDBACK_HAPTIC: u32 = 0x100;
pub const FEEDBACK_SOUND: u32 = 0x200;
pub const FEEDBACK_MUSIC: u32 = 0x300;

/// Encodes a feedback event as `kind | value`. Kind is in bits 8 to 15, value in bits 0 to 7.
pub fn feedback_code(f: Feedback) -> u32 {
    match f {
        Feedback::Haptic(h) => {
            FEEDBACK_HAPTIC
                | match h {
                    Haptic::Selection => 0,
                    Haptic::Light => 1,
                    Haptic::Medium => 2,
                    Haptic::Heavy => 3,
                    Haptic::Success => 4,
                    Haptic::Error => 5,
                }
        }
        Feedback::Sound(c) => {
            FEEDBACK_SOUND
                | match c {
                    Cue::Spawn => 0,
                    Cue::Select => 1,
                    Cue::Assign => 2,
                    Cue::Denied => 3,
                    Cue::Dig => 4,
                    Cue::Tunnel => 5,
                    Cue::Plank => 6,
                    Cue::SpringPlace => 7,
                    Cue::SpringLaunch => 8,
                    Cue::Stop => 9,
                    Cue::Release => 10,
                    Cue::Freeze => 11,
                    Cue::Splat => 12,
                    Cue::Drown => 13,
                    Cue::Saved => 14,
                    Cue::Shrug => 15,
                    Cue::GlideOpen => 16,
                    Cue::ClimbOver => 17,
                    Cue::Click => 18,
                    Cue::Explode => 19,
                    Cue::Countdown => 20,
                    Cue::Nuke => 21,
                    Cue::PlankLow => 22,
                    Cue::Star => 23,
                }
        }
        Feedback::Music(t) => {
            FEEDBACK_MUSIC
                | match t {
                    Tune::Title => 0,
                    Tune::Win => 1,
                    Tune::Lose => 2,
                    Tune::Level(n) => 0x10 + u32::from(n & 0x0f),
                }
        }
    }
}

// ---- asset loading (same rules as shells/desktop) ----

/// Loads the font, the bold font, the atlas pages and the levels from `dir`.
/// `dir` holds `fonts/`, `full/`, `levels/`, `terrain/` and `ambient/`. Missing parts fall back to built-in defaults.
fn load_assets(game: &mut Game, dir: &Path) {
    match std::fs::read(dir.join("fonts").join("Fredoka.ttf")).map_err(|e| e.to_string()).and_then(|t| game.load_font(&t)) {
        Ok(()) => {}
        Err(e) => eprintln!("font not loaded: {e}"),
    }
    match std::fs::read(dir.join("fonts").join("Fredoka-Bold.ttf")).map_err(|e| e.to_string()).and_then(|t| game.load_bold_font(&t)) {
        Ok(()) => {}
        Err(e) => eprintln!("bold font not loaded: {e}"),
    }
    match load_sprites(game, &dir.join("full")) {
        Ok(n) => eprintln!("loaded {n} atlas pages"),
        Err(e) => eprintln!("sprites not loaded, using placeholders: {e}"),
    }
    match load_terrain(game, &dir.join("terrain")) {
        Ok(n) => eprintln!("loaded {n} terrain textures"),
        Err(e) => eprintln!("terrain textures not loaded, using the procedural look: {e}"),
    }
    match load_ambient(game, &dir.join("ambient")) {
        Ok(()) => eprintln!("loaded the ambient critters"),
        Err(e) => eprintln!("ambient critters not loaded, levels have none: {e}"),
    }
    match load_levels(game, &dir.join("levels")) {
        Ok(n) => eprintln!("loaded {n} levels"),
        Err(e) => eprintln!("levels not loaded, using the built-in level: {e}"),
    }
}

fn sorted_jsons(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    Ok(files)
}

/// Loads every atlas page: each json that names its own image in meta.image.
fn load_sprites(game: &mut Game, dir: &Path) -> Result<usize, String> {
    let mut pages = Vec::new();
    for p in sorted_jsons(dir)? {
        let json = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let Ok(image) = game::Sprites::page_image(&json) else { continue };
        let png = std::fs::read(dir.join(&image)).map_err(|e| format!("{image}: {e}"))?;
        pages.push((json, png));
    }
    let refs: Vec<(&str, &[u8])> = pages.iter().map(|(j, p)| (j.as_str(), p.as_slice())).collect();
    game.load_sprites(&refs)?;
    Ok(refs.len())
}

/// Loads terrain/<name>.png for each name in game::TERRAIN_TEXTURES. Missing files are skipped.
fn load_terrain(game: &mut Game, dir: &Path) -> Result<usize, String> {
    let files: Vec<(&str, Vec<u8>)> =
        game::TERRAIN_TEXTURES.iter().filter_map(|n| std::fs::read(dir.join(format!("{n}.png"))).ok().map(|b| (*n, b))).collect();
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(n, b)| (*n, b.as_slice())).collect();
    game.load_terrain_textures(&refs)
}

/// Loads ambient/ambient.json and its image. Optional.
fn load_ambient(game: &mut Game, dir: &Path) -> Result<(), String> {
    let json = std::fs::read_to_string(dir.join("ambient.json")).map_err(|e| format!("ambient.json: {e}"))?;
    let image = game::Sprites::page_image(&json)?;
    let png = std::fs::read(dir.join(&image)).map_err(|e| format!("{image}: {e}"))?;
    game.load_ambient(&json, &png)
}

/// Loads levels/*.json in file name order.
fn load_levels(game: &mut Game, dir: &Path) -> Result<usize, String> {
    let texts = sorted_jsons(dir)?
        .iter()
        .map(|p| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display())))
        .collect::<Result<Vec<_>, _>>()?;
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    game.load_levels(&refs)
}

// ---- surface ----

#[cfg(target_vendor = "apple")]
fn create_game(layer: *mut c_void, width: u32, height: u32) -> Result<Game, String> {
    use game::render::wgpu;
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(desc);
    // SAFETY: the host passes a live CAMetalLayer. wgpu retains it for the life of the surface.
    let surface = unsafe { instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer)) }
        .map_err(|e| e.to_string())?;
    pollster::block_on(Game::create(&instance, surface, width, height))
}

#[cfg(not(target_vendor = "apple"))]
fn create_game(_layer: *mut c_void, _width: u32, _height: u32) -> Result<Game, String> {
    Err("the iOS shell runs on Apple targets only".into())
}

/// Runs `f` on the handle and stops a panic at the FFI boundary.
fn with<R: Default>(h: *mut Handle, f: impl FnOnce(&mut Handle) -> R) -> R {
    // SAFETY: the host passes a handle from `stellings_create` that it has not destroyed, or null.
    let Some(h) = (unsafe { h.as_mut() }) else { return R::default() };
    match catch_unwind(AssertUnwindSafe(|| f(h))) {
        Ok(r) => r,
        Err(_) => {
            eprintln!("stellings: panic caught at the FFI boundary");
            R::default()
        }
    }
}

// ---- C ABI ----

/// Creates the game on `metal_layer` (a `CAMetalLayer *`).
/// `width` and `height` are the drawable size in physical pixels, `scale` is the view's contentScaleFactor.
/// `asset_dir` is a UTF-8 path that holds `fonts/`, `full/` and `levels/`, or null.
/// Returns null on failure.
///
/// # Safety
/// `metal_layer` must be a live CAMetalLayer. `asset_dir` must be null or a valid NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stellings_create(
    metal_layer: *mut c_void,
    width: u32,
    height: u32,
    scale: f32,
    asset_dir: *const c_char,
) -> *mut Handle {
    if metal_layer.is_null() {
        return std::ptr::null_mut();
    }
    let dir = if asset_dir.is_null() {
        None
    } else {
        // SAFETY: checked for null above, the caller guarantees NUL termination.
        Some(PathBuf::from(unsafe { CStr::from_ptr(asset_dir) }.to_string_lossy().into_owned()))
    };
    let (width, height) = (width.max(1), height.max(1));
    let result = catch_unwind(AssertUnwindSafe(|| {
        let mut game = create_game(metal_layer, width, height)?;
        game.set_ui_scale(if scale > 0.0 { scale } else { 1.0 });
        match &dir {
            Some(d) => load_assets(&mut game, d),
            None => eprintln!("no asset folder given, using built-in defaults"),
        }
        Ok::<Game, String>(game)
    }));
    match result {
        Ok(Ok(game)) => {
            let audio = Arc::new(Mutex::new(game::sound::Audio::new(48_000)));
            let output = match audio::start_output(audio.clone()) {
                Ok(o) => Some(o),
                Err(e) => {
                    eprintln!("audio unavailable: {e}");
                    None
                }
            };
            Box::into_raw(Box::new(Handle { game, suspended: false, pending: VecDeque::new(), size: (width, height), audio, output, mixer: None }))
        }
        Ok(Err(e)) => {
            eprintln!("startup failed: {e}");
            std::ptr::null_mut()
        }
        Err(_) => {
            eprintln!("startup panicked");
            std::ptr::null_mut()
        }
    }
}

/// Destroys the game. Null is ignored.
///
/// # Safety
/// `game` must be null or a handle from `stellings_create` that is not yet destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stellings_destroy(game: *mut Handle) {
    if !game.is_null() {
        // SAFETY: the caller passes ownership of a handle from `stellings_create`.
        drop(unsafe { Box::from_raw(game) });
    }
}

/// New drawable size in physical pixels. Zero sizes and unchanged sizes are ignored.
#[unsafe(no_mangle)]
pub extern "C" fn stellings_resize(game: *mut Handle, width: u32, height: u32) {
    with(game, |h| {
        if width == 0 || height == 0 || h.size == (width, height) {
            return;
        }
        h.size = (width, height);
        h.game.resize(width, height);
    })
}

/// Physical pixels per point. Changes when a window moves to another screen.
#[unsafe(no_mangle)]
pub extern "C" fn stellings_set_scale(game: *mut Handle, scale: f32) {
    with(game, |h| {
        if scale > 0.0 {
            h.game.set_ui_scale(scale);
        }
    })
}

/// Safe area insets in physical pixels.
#[unsafe(no_mangle)]
pub extern "C" fn stellings_set_safe_area(game: *mut Handle, left: f32, top: f32, right: f32, bottom: f32) {
    with(game, |h| h.game.set_safe_area(left, top, right, bottom))
}

/// Advances by `dt` seconds and draws one frame. Does nothing while paused by the lifecycle.
/// Feedback from this frame is queued for `stellings_poll_feedback`.
#[unsafe(no_mangle)]
pub extern "C" fn stellings_frame(game: *mut Handle, dt: f64) {
    with(game, |h| {
        if h.suspended {
            return;
        }
        h.game.frame(dt);
        // Sound and music play here in Rust. Every code still goes to the host, which uses only haptics.
        let feedback = h.game.drain_feedback();
        if let Ok(mut a) = h.audio.lock() {
            let mixer = h.game.mixer();
            if h.mixer != Some(mixer) {
                a.set_mixer_settings(mixer);
                h.mixer = Some(mixer);
            }
            for &f in &feedback {
                game::sound::play(&mut a, f);
            }
        }
        h.pending.extend(feedback.into_iter().map(feedback_code));
    })
}

/// Copies up to `capacity` queued feedback codes into `out` and returns how many it wrote.
/// Codes not copied stay queued for the next call.
///
/// # Safety
/// `out` must be null or point to at least `capacity` writable `uint32_t` values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stellings_poll_feedback(game: *mut Handle, out: *mut u32, capacity: u32) -> u32 {
    if out.is_null() || capacity == 0 {
        return 0;
    }
    with(game, |h| {
        let n = h.pending.len().min(capacity as usize);
        for (i, code) in h.pending.drain(..n).enumerate() {
            // SAFETY: i < n <= capacity, and the caller guarantees `capacity` slots.
            unsafe { out.add(i).write(code) };
        }
        n as u32
    })
}

/// Touch input in physical pixels. `phase`: 0 began, 1 moved, 2 ended, 3 cancelled.
#[unsafe(no_mangle)]
pub extern "C" fn stellings_touch(game: *mut Handle, id: u64, phase: i32, x: f32, y: f32) {
    let phase = match phase {
        0 => TouchPhase::Start,
        1 => TouchPhase::Move,
        2 => TouchPhase::End,
        _ => TouchPhase::Cancel,
    };
    with(game, |h| h.game.touch(id, phase, x, y))
}

/// Folder for saved progress and settings, a UTF-8 path such as Application Support. The folder is
/// created on the first save. Call it once after `stellings_create`. Without it, progress lives in memory.
///
/// # Safety
/// `dir` must be null or a valid NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stellings_set_data_dir(game: *mut Handle, dir: *const c_char) {
    if dir.is_null() {
        return;
    }
    // SAFETY: checked for null above, the caller guarantees NUL termination.
    let dir = PathBuf::from(unsafe { CStr::from_ptr(dir) }.to_string_lossy().into_owned());
    with(game, |h| h.game.set_storage(Box::new(game::FileStorage::new(dir))))
}

/// Hardware keyboard command (iPad keyboards). See STELLINGS_KEY_* in the header.
#[unsafe(no_mangle)]
pub extern "C" fn stellings_key(game: *mut Handle, key: i32) {
    let k = match key {
        0 => Key::Pause,
        1 => Key::FastForward,
        2 => Key::Restart,
        3 => Key::Nuke,
        4 => Key::NextLevel,
        5 => Key::PrevLevel,
        6 => Key::Menu,
        0x10..=0x1f => Key::Job((key - 0x10) as usize),
        _ => return,
    };
    with(game, |h| h.game.key(k))
}

/// App lifecycle: the app resigns active or enters the background. Stops all frames and GPU work.
#[unsafe(no_mangle)]
pub extern "C" fn stellings_pause(game: *mut Handle) {
    with(game, |h| {
        h.suspended = true;
        if let Some(o) = &h.output {
            let _ = o.pause();
        }
    })
}

/// App lifecycle: the app is active again. The host must pass a small `dt` to the next frame.
#[unsafe(no_mangle)]
pub extern "C" fn stellings_resume(game: *mut Handle) {
    with(game, |h| {
        h.suspended = false;
        if let Some(o) = &h.output {
            let _ = o.resume();
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feedback_codes_are_distinct() {
        let mut all = vec![
            Feedback::Haptic(Haptic::Selection),
            Feedback::Haptic(Haptic::Light),
            Feedback::Haptic(Haptic::Medium),
            Feedback::Haptic(Haptic::Heavy),
            Feedback::Haptic(Haptic::Success),
            Feedback::Haptic(Haptic::Error),
            Feedback::Music(Tune::Title),
            Feedback::Music(Tune::Win),
            Feedback::Music(Tune::Lose),
        ];
        all.extend((0..4).map(|n| Feedback::Music(Tune::Level(n))));
        let mut codes: Vec<u32> = all.into_iter().map(feedback_code).collect();
        codes.sort();
        let len = codes.len();
        codes.dedup();
        assert_eq!(codes.len(), len);
        assert_eq!(feedback_code(Feedback::Haptic(Haptic::Error)), 0x105);
        assert_eq!(feedback_code(Feedback::Sound(Cue::Nuke)), 0x215);
        assert_eq!(feedback_code(Feedback::Music(Tune::Level(3))), 0x313);
    }
}
