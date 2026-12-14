//! Web shell: canvas, browser events and frame timing for wasm32. All game logic lives in the `game` crate.
//! WebGPU is the first choice. Without it, wgpu falls back to WebGL2. Add `?webgl` to the URL to force WebGL2.

#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;
use std::rc::Rc;

use game::render::wgpu;
use game::{Arrow, Button, Feedback, Game, Haptic, Key, MixerSettings, TouchPhase};
use serde::Deserialize;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    AddEventListenerOptions, Document, Event, HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Response, WheelEvent,
    Window,
};

/// Largest canvas side in physical pixels. Keeps the surface inside every adapter's texture limit.
const MAX_SIDE: u32 = 4096;

/// Asset list written at build time to assets/manifest.json. Paths are relative to the assets folder.
#[derive(Deserialize)]
struct Manifest {
    font: String,
    #[serde(default)]
    bold_font: Option<String>,
    sprites: Vec<SpritePage>,
    levels: Vec<String>,
    /// Terrain texture images, `terrain/<name>.png`. Optional: without them the terrain is procedural.
    #[serde(default)]
    terrain: Vec<String>,
    /// Ambient critter atlas. Optional: without it the levels have no critters.
    #[serde(default)]
    ambient: Option<SpritePage>,
}

#[derive(Deserialize)]
struct SpritePage {
    json: String,
    image: String,
}

struct App {
    game: Game,
    canvas: HtmlCanvasElement,
    window: Window,
    document: Document,
    /// Set by the resize observer, applied at the next frame.
    size_dirty: bool,
    /// Safe area insets last given to the game.
    insets: [f32; 4],
    /// `?debug` in the URL: log tap mapping and draw a crosshair where the game sees the pointer.
    debug_taps: bool,
    dpr: f64,
    last_ts: Option<f64>,
    /// Mouse buttons held, as the `MouseEvent.buttons` bit mask.
    mouse_buttons: u16,
    can_vibrate: bool,
    /// Vibrate only after a touch, so desktop browsers do not log blocked calls.
    touched: bool,
    /// SID audio engine. Feedback goes here from the start; the device opens on the first gesture.
    audio: std::sync::Arc<std::sync::Mutex<game::sound::Audio>>,
    output: Option<audio::OutputHandle>,
    /// Mixer settings last applied to the audio engine.
    mixer: Option<MixerSettings>,
}

/// Progress and settings in the browser's localStorage, under keys prefixed with `stellings.`.
struct LocalStorage(web_sys::Storage);

impl game::Storage for LocalStorage {
    fn load(&self, key: &str) -> Option<String> {
        self.0.get_item(&format!("stellings.{key}")).ok().flatten()
    }

    fn save(&mut self, key: &str, value: &str) {
        if let Err(e) = self.0.set_item(&format!("stellings.{key}"), value) {
            log(&format!("save {key}: {}", js_err(e)));
        }
    }
}

#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
    wasm_bindgen_futures::spawn_local(async {
        if let Err(e) = run().await {
            log(&format!("startup failed: {e}"));
            show_error(&e);
        }
    });
}

fn log(s: &str) {
    web_sys::console::log_1(&s.into());
}

fn js_err(e: JsValue) -> String {
    e.as_string().or_else(|| js_sys::JSON::stringify(&e).ok().and_then(|s| s.as_string())).unwrap_or_else(|| format!("{e:?}"))
}

/// Shows the HTML error panel from index.html with a detail line.
fn show_error(detail: &str) {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
    if let Some(el) = doc.get_element_by_id("error-detail") {
        el.set_text_content(Some(detail));
    }
    let d = detail.to_ascii_lowercase();
    let graphics = ["gpu", "adapter", "webgl", "surface", "device"].iter().any(|k| d.contains(k));
    set_hidden(&doc, "msg-gpu", !graphics);
    set_hidden(&doc, "msg-load", graphics);
    set_hidden(&doc, "error", false);
    set_hidden(&doc, "loading", true);
}

fn set_hidden(doc: &Document, id: &str, hidden: bool) {
    if let Some(el) = doc.get_element_by_id(id).and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
        el.set_hidden(hidden);
    }
}

async fn run() -> Result<(), String> {
    let window = web_sys::window().ok_or("no window")?;
    let document = window.document().ok_or("no document")?;
    let canvas: HtmlCanvasElement = document
        .get_element_by_id("game")
        .ok_or("no canvas with id game")?
        .dyn_into()
        .map_err(|_| "element game is not a canvas")?;

    // Start every asset download now, while the GPU starts up.
    let base = "assets/";
    let manifest_text = fetch_text(&window, &format!("{base}manifest.json")).await?;
    let manifest: Manifest = serde_json::from_str(&manifest_text).map_err(|e| format!("manifest.json: {e}"))?;
    let font_req = fetch(&window, &format!("{base}{}", manifest.font));
    let bold_req = manifest.bold_font.as_ref().map(|f| fetch(&window, &format!("{base}{f}")));
    let sprite_reqs: Vec<_> = manifest
        .sprites
        .iter()
        .map(|p| (fetch(&window, &format!("{base}{}", p.json)), fetch(&window, &format!("{base}{}", p.image))))
        .collect();
    let level_reqs: Vec<_> = manifest.levels.iter().map(|l| fetch(&window, &format!("{base}{l}"))).collect();
    let terrain_reqs: Vec<_> = manifest.terrain.iter().map(|t| fetch(&window, &format!("{base}{t}"))).collect();
    let ambient_req =
        manifest.ambient.as_ref().map(|p| (fetch(&window, &format!("{base}{}", p.json)), fetch(&window, &format!("{base}{}", p.image))));

    let dpr = window.device_pixel_ratio();
    let (w, h) = canvas_size(&canvas, dpr);
    canvas.set_width(w);
    canvas.set_height(h);

    let debug_taps = window.location().search().unwrap_or_default().contains("debug");
    let force_gl = window.location().search().unwrap_or_default().contains("webgl");
    let webgpu = !force_gl && wgpu::util::is_browser_webgpu_supported().await;
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = if webgpu { wgpu::Backends::BROWSER_WEBGPU } else { wgpu::Backends::GL };
    log(if webgpu { "graphics: WebGPU" } else { "graphics: WebGL2 fallback" });
    let instance = wgpu::Instance::new(desc);
    let surface = instance
        .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
        .map_err(|e| format!("cannot create a drawing surface: {e}"))?;
    let mut game = Game::create(&instance, surface, w, h).await?;
    game.set_ui_scale(dpr as f32);

    match bytes(font_req).await.and_then(|b| game.load_font(&b)) {
        Ok(()) => {}
        Err(e) => log(&format!("font not loaded: {e}")),
    }
    if let Some(req) = bold_req
        && let Err(e) = bytes(req).await.and_then(|b| game.load_bold_font(&b))
    {
        log(&format!("bold font not loaded: {e}"));
    }
    let mut pages = Vec::new();
    for (json, png) in sprite_reqs {
        pages.push((text(json).await?, bytes(png).await?));
    }
    let refs: Vec<(&str, &[u8])> = pages.iter().map(|(j, p)| (j.as_str(), p.as_slice())).collect();
    match game.load_sprites(&refs) {
        Ok(()) => log(&format!("loaded {} atlas pages", refs.len())),
        Err(e) => log(&format!("sprites not loaded, using placeholders: {e}")),
    }
    drop(refs);
    drop(pages);
    let mut terrain = Vec::new();
    for (path, req) in manifest.terrain.iter().zip(terrain_reqs) {
        let name = path.rsplit('/').next().unwrap_or(path).trim_end_matches(".png");
        match bytes(req).await {
            Ok(b) => terrain.push((name, b)),
            Err(e) => log(&format!("terrain texture not loaded: {e}")),
        }
    }
    let refs: Vec<(&str, &[u8])> = terrain.iter().map(|(n, b)| (*n, b.as_slice())).collect();
    match game.load_terrain_textures(&refs) {
        Ok(n) => log(&format!("loaded {n} terrain textures")),
        Err(e) => log(&format!("terrain textures not loaded, using the procedural look: {e}")),
    }
    drop(refs);
    drop(terrain);
    if let Some((json, png)) = ambient_req {
        let loaded = match (text(json).await, bytes(png).await) {
            (Ok(j), Ok(p)) => game.load_ambient(&j, &p),
            (Err(e), _) | (_, Err(e)) => Err(e),
        };
        match loaded {
            Ok(()) => log("loaded the ambient critters"),
            Err(e) => log(&format!("ambient critters not loaded, levels have none: {e}")),
        }
    }
    let mut levels = Vec::new();
    for req in level_reqs {
        levels.push(text(req).await?);
    }
    let refs: Vec<&str> = levels.iter().map(String::as_str).collect();
    match game.load_levels(&refs) {
        Ok(n) => log(&format!("loaded {n} levels")),
        Err(e) => log(&format!("levels not loaded, using the built-in level: {e}")),
    }
    // localStorage can be missing or blocked (private modes, storage settings): progress then lives in memory
    match window.local_storage() {
        Ok(Some(s)) => game.set_storage(Box::new(LocalStorage(s))),
        _ => log("no localStorage, progress is not saved"),
    }

    let navigator = window.navigator();
    let can_vibrate = js_sys::Reflect::has(&navigator, &"vibrate".into()).unwrap_or(false);
    game.set_debug_pointer(debug_taps);
    let app = Rc::new(RefCell::new(App {
        game,
        canvas: canvas.clone(),
        window: window.clone(),
        document: document.clone(),
        size_dirty: true,
        insets: [0.0; 4],
        debug_taps,
        dpr,
        last_ts: None,
        mouse_buttons: 0,
        can_vibrate,
        audio: std::sync::Arc::new(std::sync::Mutex::new(game::sound::Audio::new(48_000))),
        output: None,
        mixer: None,
        touched: false,
    }));
    install_events(&app)?;
    set_hidden(&document, "loading", true);
    start_loop(app);
    Ok(())
}

// ---- assets ----

fn fetch(window: &Window, url: &str) -> (String, js_sys::Promise) {
    (url.to_string(), window.fetch_with_str(url))
}

async fn response(req: (String, js_sys::Promise)) -> Result<Response, String> {
    let (url, promise) = req;
    let resp: Response = JsFuture::from(promise).await.map_err(|e| format!("{url}: {}", js_err(e)))?.unchecked_into();
    if !resp.ok() {
        return Err(format!("{url}: HTTP {}", resp.status()));
    }
    Ok(resp)
}

async fn bytes(req: (String, js_sys::Promise)) -> Result<Vec<u8>, String> {
    let url = req.0.clone();
    let resp = response(req).await?;
    let buf = JsFuture::from(resp.array_buffer().map_err(js_err)?).await.map_err(|e| format!("{url}: {}", js_err(e)))?;
    Ok(js_sys::Uint8Array::new(&buf).to_vec())
}

async fn text(req: (String, js_sys::Promise)) -> Result<String, String> {
    let url = req.0.clone();
    String::from_utf8(bytes(req).await?).map_err(|e| format!("{url}: {e}"))
}

async fn fetch_text(window: &Window, url: &str) -> Result<String, String> {
    text(fetch(window, url)).await
}

// ---- size ----

/// Canvas backing size in physical pixels from its CSS size and the device pixel ratio.
fn canvas_size(canvas: &HtmlCanvasElement, dpr: f64) -> (u32, u32) {
    let r = canvas.get_bounding_client_rect();
    let side = |v: f64| ((v * dpr).round() as u32).clamp(1, MAX_SIDE);
    (side(r.width()), side(r.height()))
}

impl App {
    fn apply_size(&mut self) {
        let dpr = self.window.device_pixel_ratio();
        // iOS Safari can rotate or collapse its toolbars without a resize event the
        // observer catches in time, so compare the real canvas size every frame.
        let (w, h) = canvas_size(&self.canvas, dpr);
        let insets = self.safe_area();
        let stale = self.canvas.width() != w || self.canvas.height() != h || insets != self.insets;
        if !self.size_dirty && !stale && dpr == self.dpr {
            return;
        }
        self.size_dirty = false;
        self.dpr = dpr;
        let (w, h) = canvas_size(&self.canvas, dpr);
        if self.canvas.width() != w || self.canvas.height() != h {
            self.canvas.set_width(w);
            self.canvas.set_height(h);
        }
        self.game.set_ui_scale(dpr as f32);
        let insets = self.safe_area();
        self.insets = insets;
        let [l, t, r, b] = insets;
        self.game.set_safe_area(l, t, r, b);
        self.game.resize(w, h);
    }

    /// Safe area insets in physical pixels, read from the #safe-area probe element in index.html.
    fn safe_area(&self) -> [f32; 4] {
        let Some(el) = self.document.get_element_by_id("safe-area") else { return [0.0; 4] };
        let Ok(Some(style)) = self.window.get_computed_style(&el) else { return [0.0; 4] };
        let scale = self.css_to_px();
        let px = |name: &str| {
            style.get_property_value(name).ok().and_then(|v| v.trim_end_matches("px").trim().parse::<f32>().ok()).unwrap_or(0.0) * scale
        };
        [px("padding-left"), px("padding-top"), px("padding-right"), px("padding-bottom")]
    }

    /// Physical pixels per CSS pixel of the canvas.
    fn css_to_px(&self) -> f32 {
        let r = self.canvas.get_bounding_client_rect();
        if r.width() > 0.0 { self.canvas.width() as f32 / r.width() as f32 } else { self.dpr as f32 }
    }

    /// Event position in canvas physical pixels.
    /// The canvas size is brought up to date first, so a rotation never leaves taps
    /// mapped against the old layout. loader.js pins the canvas to the visual viewport,
    /// so its client rect and the event client position share one coordinate space.
    fn event_px(&mut self, e: &web_sys::MouseEvent) -> (f32, f32) {
        self.apply_size();
        let r = self.canvas.get_bounding_client_rect();
        let sx = if r.width() > 0.0 { self.canvas.width() as f64 / r.width() } else { 1.0 };
        let sy = if r.height() > 0.0 { self.canvas.height() as f64 / r.height() } else { 1.0 };
        let x = ((e.client_x() as f64 - r.left()) * sx) as f32;
        let y = ((e.client_y() as f64 - r.top()) * sy) as f32;
        if self.debug_taps {
            log(&format!(
                "tap client {},{} rect {:.0},{:.0} {:.0}x{:.0} canvas {}x{} -> {:.0},{:.0}",
                e.client_x(), e.client_y(), r.left(), r.top(), r.width(), r.height(),
                self.canvas.width(), self.canvas.height(), x, y
            ));
        }
        (x, y)
    }

    fn frame(&mut self, ts: f64) {
        self.apply_size();
        let dt = self.last_ts.map_or(0.0, |l| (ts - l) / 1000.0);
        self.last_ts = Some(ts);
        self.game.frame(dt);
        let mixer = self.game.mixer();
        if self.mixer != Some(mixer)
            && let Ok(mut a) = self.audio.lock()
        {
            a.set_mixer_settings(mixer);
            self.mixer = Some(mixer);
        }
        for f in self.game.drain_feedback() {
            match f {
                Feedback::Haptic(h) => self.vibrate(h),
                Feedback::Sound(_) | Feedback::Music(_) => self.route_audio(f),
            }
        }
    }

    /// Every sound cue and music change goes to the SID engine.
    fn route_audio(&self, f: Feedback) {
        if let Ok(mut a) = self.audio.lock() {
            game::sound::play(&mut a, f);
        }
    }

    /// Browsers allow audio only from a user gesture: open or resume the device here.
    fn unlock_audio(&mut self) {
        match &self.output {
            Some(o) => {
                let _ = o.resume();
            }
            None => match audio::start_output(self.audio.clone()) {
                Ok(o) => {
                    log(&format!("audio: {} Hz", o.sample_rate()));
                    self.output = Some(o);
                }
                Err(e) => log(&format!("audio unavailable: {e}")),
            },
        }
    }

    fn vibrate(&self, h: Haptic) {
        if !self.can_vibrate || !self.touched {
            return;
        }
        let nav = self.window.navigator();
        let pattern: &[u32] = match h {
            Haptic::Selection => &[6],
            Haptic::Light => &[10],
            Haptic::Medium => &[20],
            Haptic::Heavy => &[40],
            Haptic::Success => &[15, 60, 25],
            Haptic::Error => &[30, 40, 30],
        };
        let arr: js_sys::Array = pattern.iter().map(|&ms| JsValue::from(ms)).collect();
        let _ = nav.vibrate_with_pattern(&arr);
    }
}


// ---- events ----

fn mouse_button(button: i16) -> Button {
    if button == 0 { Button::Primary } else { Button::Secondary }
}

/// `MouseEvent.button` index to its `MouseEvent.buttons` bit.
fn button_bit(button: i16) -> u16 {
    match button {
        0 => 1,
        1 => 4,
        2 => 2,
        3 => 8,
        4 => 16,
        _ => 0,
    }
}

/// Arrow keys pan the view while held.
fn arrow_for(code: &str) -> Option<Arrow> {
    Some(match code {
        "ArrowLeft" => Arrow::Left,
        "ArrowRight" => Arrow::Right,
        "ArrowUp" => Arrow::Up,
        "ArrowDown" => Arrow::Down,
        _ => return None,
    })
}

fn key_for(code: &str) -> Option<Key> {
    Some(match code {
        "KeyP" | "Space" => Key::Pause,
        "KeyF" => Key::FastForward,
        "KeyR" => Key::Restart,
        "KeyN" => Key::Nuke,
        "KeyM" => Key::Mute,
        "Escape" => Key::Menu,
        "Enter" | "NumpadEnter" | "PageDown" => Key::NextLevel,
        "PageUp" => Key::PrevLevel,
        "Digit1" => Key::Job(0),
        "Digit2" => Key::Job(1),
        "Digit3" => Key::Job(2),
        "Digit4" => Key::Job(3),
        "Digit5" => Key::Job(4),
        "Digit6" => Key::Job(5),
        "Digit7" => Key::Job(6),
        "Digit8" => Key::Job(7),
        _ => return None,
    })
}

fn listen<E: JsCast + 'static>(
    target: &web_sys::EventTarget,
    name: &str,
    passive: Option<bool>,
    f: impl FnMut(E) + 'static,
) -> Result<(), String> {
    let mut f = f;
    let cb = Closure::<dyn FnMut(Event)>::new(move |e: Event| f(e.unchecked_into::<E>()));
    let opts = AddEventListenerOptions::new();
    if let Some(p) = passive {
        opts.set_passive(p);
    }
    target.add_event_listener_with_callback_and_add_event_listener_options(name, cb.as_ref().unchecked_ref(), &opts).map_err(js_err)?;
    cb.forget();
    Ok(())
}

fn install_events(app: &Rc<RefCell<App>>) -> Result<(), String> {
    let (canvas, window, document) = {
        let a = app.borrow();
        (a.canvas.clone(), a.window.clone(), a.document.clone())
    };
    let canvas_t: &web_sys::EventTarget = canvas.as_ref();

    let a = app.clone();
    listen(canvas_t, "pointerdown", Some(false), move |e: PointerEvent| {
        e.prevent_default();
        let mut s = a.borrow_mut();
        s.unlock_audio();
        let _ = s.canvas.set_pointer_capture(e.pointer_id());
        let _ = s.canvas.focus();
        let (x, y) = s.event_px(&e);
        if e.pointer_type() == "mouse" {
            s.mouse_buttons |= button_bit(e.button());
            s.game.pointer_moved(x, y);
            s.game.pointer_down(x, y, mouse_button(e.button()));
        } else {
            s.touched = true;
            s.game.touch(e.pointer_id() as u32 as u64, TouchPhase::Start, x, y);
        }
    })?;

    let a = app.clone();
    listen(canvas_t, "pointermove", Some(false), move |e: PointerEvent| {
        let mut s = a.borrow_mut();
        let (x, y) = s.event_px(&e);
        if e.pointer_type() == "mouse" {
            s.game.pointer_moved(x, y);
            // A second mouse button pressed or released while another is held arrives as a move.
            let bit = button_bit(e.button());
            if e.button() >= 0 && bit != 0 {
                let now = e.buttons() & bit != 0;
                let before = s.mouse_buttons & bit != 0;
                if now && !before {
                    s.game.pointer_down(x, y, mouse_button(e.button()));
                } else if !now && before {
                    s.game.pointer_up(x, y, mouse_button(e.button()));
                }
            }
            s.mouse_buttons = e.buttons();
        } else if e.buttons() != 0 {
            s.game.touch(e.pointer_id() as u32 as u64, TouchPhase::Move, x, y);
        }
    })?;

    for (name, cancel) in [("pointerup", false), ("pointercancel", true)] {
        let a = app.clone();
        listen(canvas_t, name, Some(false), move |e: PointerEvent| {
            let mut s = a.borrow_mut();
            // touch browsers grant audio permission on release, not on press
            if !cancel {
                s.unlock_audio();
            }
            let (x, y) = s.event_px(&e);
            if e.pointer_type() == "mouse" {
                let held = s.mouse_buttons;
                s.mouse_buttons = if cancel { 0 } else { e.buttons() };
                if cancel {
                    if held & 2 != 0 || held & 4 != 0 {
                        s.game.pointer_up(x, y, Button::Secondary);
                    }
                } else {
                    s.game.pointer_up(x, y, mouse_button(e.button()));
                }
            } else {
                let phase = if cancel { TouchPhase::Cancel } else { TouchPhase::End };
                s.game.touch(e.pointer_id() as u32 as u64, phase, x, y);
            }
        })?;
    }

    listen(canvas_t, "contextmenu", Some(false), |e: Event| e.prevent_default())?;

    let a = app.clone();
    listen(canvas_t, "wheel", Some(false), move |e: WheelEvent| {
        e.prevent_default();
        let mut s = a.borrow_mut();
        let (x, y) = s.event_px(&e);
        let dy = e.delta_y();
        let steps = match e.delta_mode() {
            WheelEvent::DOM_DELTA_LINE => -dy / 3.0,
            WheelEvent::DOM_DELTA_PAGE => -dy,
            _ => -dy / 100.0,
        };
        s.game.scroll(steps as f32, x, y);
    })?;

    let a = app.clone();
    listen(window.as_ref(), "keydown", Some(false), move |e: KeyboardEvent| {
        if e.ctrl_key() || e.meta_key() || e.alt_key() {
            return;
        }
        if let Some(arrow) = arrow_for(&e.code()) {
            e.prevent_default();
            a.borrow_mut().game.arrow(arrow, true);
            return;
        }
        let Some(k) = key_for(&e.code()) else { return };
        e.prevent_default();
        if !e.repeat() {
            let mut s = a.borrow_mut();
            s.unlock_audio();
            s.game.key(k);
        }
    })?;

    let a = app.clone();
    listen(window.as_ref(), "keyup", None, move |e: KeyboardEvent| {
        if let Some(arrow) = arrow_for(&e.code()) {
            a.borrow_mut().game.arrow(arrow, false);
        }
    })?;

    // A running level pauses when the page loses focus.
    let a = app.clone();
    listen(window.as_ref(), "blur", None, move |_e: web_sys::Event| {
        if let Ok(mut s) = a.try_borrow_mut() {
            s.game.focus_lost();
        }
    })?;

    // Silence the audio while the tab is hidden; the game loop stops there too.
    let a = app.clone();
    let doc_t: &web_sys::EventTarget = document.as_ref();
    listen(doc_t, "visibilitychange", None, move |_e: web_sys::Event| {
        let Ok(mut s) = a.try_borrow_mut() else { return };
        if s.document.hidden() {
            s.game.focus_lost();
        }
        if let Some(o) = &s.output {
            let _ = if s.document.hidden() { o.pause() } else { o.resume() };
        }
    })?;

    // Page pinch zoom and scroll: touch-action in CSS covers most browsers, these cover Safari.
    let doc_t: &web_sys::EventTarget = document.as_ref();
    for name in ["gesturestart", "gesturechange", "gestureend"] {
        listen(doc_t, name, Some(false), |e: Event| e.prevent_default())?;
    }
    listen(doc_t, "touchmove", Some(false), |e: Event| e.prevent_default())?;
    // iOS Safari unlocks audio on touchend and click; cover both anywhere on the page
    for name in ["touchend", "click"] {
        let a = app.clone();
        listen(doc_t, name, None, move |_e: Event| {
            if let Ok(mut s) = a.try_borrow_mut() {
                s.unlock_audio();
            }
        })?;
    }

    let a = app.clone();
    let on_resize = Closure::<dyn FnMut(js_sys::Array)>::new(move |_entries: js_sys::Array| {
        if let Ok(mut s) = a.try_borrow_mut() {
            s.size_dirty = true;
        }
    });
    let observer = web_sys::ResizeObserver::new(on_resize.as_ref().unchecked_ref()).map_err(js_err)?;
    observer.observe(&canvas);
    on_resize.forget();
    std::mem::forget(observer);

    // Fallback for browsers that skip the observer on some layout changes.
    let a = app.clone();
    listen(window.as_ref(), "resize", None, move |_: Event| {
        if let Ok(mut s) = a.try_borrow_mut() {
            s.size_dirty = true;
        }
    })?;
    Ok(())
}

// ---- frame loop ----

fn start_loop(app: Rc<RefCell<App>>) {
    let window = app.borrow().window.clone();
    type FrameSlot = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;
    let slot: FrameSlot = Rc::new(RefCell::new(None));
    let slot2 = slot.clone();
    let w2 = window.clone();
    *slot.borrow_mut() = Some(Closure::new(move |ts: f64| {
        app.borrow_mut().frame(ts);
        if let Some(cb) = slot2.borrow().as_ref() {
            let _ = w2.request_animation_frame(cb.as_ref().unchecked_ref());
        }
    }));
    if let Some(cb) = slot.borrow().as_ref() {
        let _ = window.request_animation_frame(cb.as_ref().unchecked_ref());
    }
}
