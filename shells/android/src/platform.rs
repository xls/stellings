//! JNI glue: haptics, safe area insets and the back gesture.
//!
//! Haptics call `View.performHapticFeedback(int)` on the window decor view, on the Java main
//! thread. This uses the system haptic setting and needs no VIBRATE permission. The constants
//! are read by name from `android.view.HapticFeedbackConstants`, newest first, skipping those
//! above the device API level.
//!
//! Insets and back presses come from `MainActivity.java` through the two `native` methods
//! exported at the end of this file.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::time::Instant;

use android_activity::{AndroidApp, AndroidAppWaker};
use game::Haptic;
use jni::objects::JObject;
use jni::sys::{JNIEnv, jclass, jint};
use jni::{JValue, jni_sig, jni_str};

/// Two back signals closer than this count as one (the key event and the back callback).
const BACK_DEBOUNCE_MS: u64 = 300;

static INSETS: [AtomicI32; 4] = [
    AtomicI32::new(0),
    AtomicI32::new(0),
    AtomicI32::new(0),
    AtomicI32::new(0),
];
static INSETS_GENERATION: AtomicU64 = AtomicU64::new(0);
static BACK_PENDING: AtomicBool = AtomicBool::new(false);
static LAST_BACK_MS: AtomicU64 = AtomicU64::new(0);
static WAKER: OnceLock<AndroidAppWaker> = OnceLock::new();
static EPOCH: OnceLock<Instant> = OnceLock::new();

/// HapticFeedbackConstants values per game haptic, -1 if none is available.
pub struct Platform {
    haptics: [jint; 6],
}

impl Platform {
    pub fn new(app: &AndroidApp) -> Self {
        let _ = WAKER.set(app.create_waker());
        let _ = EPOCH.set(Instant::now());
        let haptics = resolve_haptics(app);
        log::info!("haptic constants {haptics:?}");
        Self { haptics }
    }

    pub fn haptic(&self, app: &AndroidApp, h: Haptic) {
        let constant = self.haptics[haptic_slot(h)];
        if constant < 0 {
            return;
        }
        let app2 = app.clone();
        app.run_on_java_main_thread(Box::new(move || {
            if let Err(e) = perform_haptic(&app2, constant) {
                log::warn!("performHapticFeedback({constant}): {e}");
            }
        }));
    }

    /// Latest safe area insets in physical pixels (left, top, right, bottom) and a counter
    /// that changes whenever they change.
    pub fn insets(&self) -> (u64, [f32; 4]) {
        let serial = INSETS_GENERATION.load(Ordering::Acquire);
        (
            serial,
            INSETS.each_ref().map(|a| a.load(Ordering::Relaxed) as f32),
        )
    }

    /// Records a back press from the key event or from the Java back callback.
    pub fn request_back(&self) {
        request_back();
    }

    /// True once per back press since the last call.
    pub fn take_back(&self) -> bool {
        BACK_PENDING.swap(false, Ordering::AcqRel)
    }
}

fn request_back() {
    let now = EPOCH.get().map_or(0, |e| e.elapsed().as_millis() as u64) + BACK_DEBOUNCE_MS;
    let last = LAST_BACK_MS.swap(now, Ordering::AcqRel);
    if now.saturating_sub(last) >= BACK_DEBOUNCE_MS {
        BACK_PENDING.store(true, Ordering::Release);
        if let Some(w) = WAKER.get() {
            w.wake();
        }
    }
}

fn haptic_slot(h: Haptic) -> usize {
    match h {
        Haptic::Selection => 0,
        Haptic::Light => 1,
        Haptic::Medium => 2,
        Haptic::Heavy => 3,
        Haptic::Success => 4,
        Haptic::Error => 5,
    }
}

/// Candidate constants per slot, newest first: (field name, minimum API level, fallback value).
/// The fallback is used only for long-standing constants if the field lookup fails.
fn candidates(slot: usize) -> &'static [(&'static str, i32, jint)] {
    const SELECTION: &[(&str, i32, jint)] = &[("SEGMENT_TICK", 34, -1), ("CLOCK_TICK", 21, 4)];
    const LIGHT: &[(&str, i32, jint)] = &[("KEYBOARD_TAP", 8, 3)];
    const MEDIUM: &[(&str, i32, jint)] = &[("CONTEXT_CLICK", 23, 6), ("VIRTUAL_KEY", 5, 1)];
    const HEAVY: &[(&str, i32, jint)] = &[("LONG_PRESS", 3, 0)];
    const SUCCESS: &[(&str, i32, jint)] = &[("CONFIRM", 30, -1), ("VIRTUAL_KEY", 5, 1)];
    const ERROR: &[(&str, i32, jint)] = &[("REJECT", 30, -1), ("LONG_PRESS", 3, 0)];
    [SELECTION, LIGHT, MEDIUM, HEAVY, SUCCESS, ERROR][slot]
}

fn resolve_haptics(app: &AndroidApp) -> [jint; 6] {
    let sdk = AndroidApp::sdk_version();
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
    let found = vm.attach_current_thread(|env| -> jni::errors::Result<[jint; 6]> {
        let class = env.find_class(jni_str!("android/view/HapticFeedbackConstants"))?;
        let mut out = [-1; 6];
        for (slot, value) in out.iter_mut().enumerate() {
            for &(name, min_sdk, fallback) in candidates(slot) {
                if sdk < min_sdk {
                    continue;
                }
                let field = jni::strings::JNIString::from(name);
                match env
                    .get_static_field(&class, &field, jni_sig!("I"))
                    .and_then(|v| v.i())
                {
                    Ok(v) => {
                        *value = v;
                        break;
                    }
                    Err(_) => {
                        env.exception_clear();
                        if fallback >= 0 {
                            *value = fallback;
                            break;
                        }
                    }
                }
            }
        }
        Ok(out)
    });
    found.unwrap_or_else(|e| {
        log::warn!("haptic constants lookup failed, using fallbacks: {e}");
        [4, 3, 1, 0, 1, 0]
    })
}

fn perform_haptic(app: &AndroidApp, constant: jint) -> jni::errors::Result<()> {
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        // The activity pointer is a global reference owned by AndroidApp; it is not deleted here.
        let activity = unsafe { JObject::from_raw(env, app.activity_as_ptr().cast()) };
        let window = env
            .call_method(
                &activity,
                jni_str!("getWindow"),
                jni_sig!("()Landroid/view/Window;"),
                &[],
            )?
            .l()?;
        let decor = env
            .call_method(
                &window,
                jni_str!("getDecorView"),
                jni_sig!("()Landroid/view/View;"),
                &[],
            )?
            .l()?;
        env.call_method(
            &decor,
            jni_str!("performHapticFeedback"),
            jni_sig!("(I)Z"),
            &[JValue::Int(constant)],
        )?;
        Ok(())
    })
}

/// `MainActivity.nativeOnInsets(int, int, int, int)`: safe area insets in physical pixels.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_stellings_MainActivity_nativeOnInsets(
    _env: *mut JNIEnv,
    _class: jclass,
    left: jint,
    top: jint,
    right: jint,
    bottom: jint,
) {
    for (a, v) in INSETS.iter().zip([left, top, right, bottom]) {
        a.store(v.max(0), Ordering::Relaxed);
    }
    INSETS_GENERATION.fetch_add(1, Ordering::AcqRel);
    if let Some(w) = WAKER.get() {
        w.wake();
    }
}

/// `MainActivity.nativeOnBack()`: back gesture or back button through the Java dispatcher.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_stellings_MainActivity_nativeOnBack(
    _env: *mut JNIEnv,
    _class: jclass,
) {
    request_back();
}
