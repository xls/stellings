//! Easing curves, timing and quad post-transforms for interface motion. One place for every
//! curve, so the game moves with one rhythm.

use render::Quad;

/// Screen change: fade to the backdrop, switch, fade back in.
pub(crate) const FADE_OUT_SECS: f64 = 0.14;
pub(crate) const FADE_IN_SECS: f64 = 0.18;
/// Panel open: dim fade and panel scale-in.
pub(crate) const DIM_SECS: f64 = 0.15;
pub(crate) const PANEL_IN_SECS: f64 = 0.2;
/// Button spring back after a release.
pub(crate) const SPRING_SECS: f64 = 0.16;
/// Level card stagger: delay per card and the length of one card's rise.
pub(crate) const STAGGER_SECS: f64 = 0.03;
pub(crate) const CARD_IN_SECS: f64 = 0.22;

pub(crate) fn clamp01(t: f32) -> f32 {
    t.clamp(0.0, 1.0)
}

/// Fraction of a `dur` second motion that started at `t0`, at time `now`, in 0..1.
pub(crate) fn progress(now: f64, t0: f64, dur: f64) -> f32 {
    if dur <= 0.0 {
        return 1.0;
    }
    clamp01(((now - t0) / dur) as f32)
}

pub(crate) fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - clamp01(t);
    1.0 - u * u * u
}

pub(crate) fn ease_in_out_cubic(t: f32) -> f32 {
    let t = clamp01(t);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) * 0.5 }
}

/// Ends at 1 after overshooting it once, by about 10 percent at the default strength.
pub(crate) fn ease_out_back(t: f32) -> f32 {
    let t = clamp01(t);
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

/// Damped spring from 0 to 1: one overshoot, then it settles.
pub(crate) fn spring(t: f32) -> f32 {
    let t = clamp01(t);
    if t >= 1.0 {
        return 1.0;
    }
    1.0 - (-6.0 * t).exp() * (t * 9.0).cos() * (1.0 - t)
}

/// Pop: 0 to `peak` to 1, the peak at `at` of the way through.
pub(crate) fn pop(t: f32, peak: f32, at: f32) -> f32 {
    let t = clamp01(t);
    if t < at { peak * ease_out_cubic(t / at) } else { peak + (1.0 - peak) * ease_in_out_cubic((t - at) / (1.0 - at)) }
}

/// Button scale after a release: from the pressed 0.94 past 1 once, then back to 1.
pub(crate) fn press_scale(t: f32) -> f32 {
    let t = clamp01(t);
    if t >= 1.0 {
        return 1.0;
    }
    1.0 - 0.06 * (-0.5 * t).exp() * (7.85 * t).cos() * (1.0 - t * t)
}

pub(crate) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Scales `q` about (cx, cy) by (sx, sy), moves it by (dx, dy) and multiplies its alpha by `a`.
/// Corner radii keep their size; at the small scales used here that does not show.
#[allow(clippy::too_many_arguments)]
pub(crate) fn transform(q: &mut [Quad], cx: f32, cy: f32, sx: f32, sy: f32, dx: f32, dy: f32, a: f32) {
    for k in q {
        k.pos[0] = cx + (k.pos[0] - cx) * sx + dx;
        k.pos[1] = cy + (k.pos[1] - cy) * sy + dy;
        k.size[0] *= sx;
        k.size[1] *= sy;
        k.color[3] *= a;
    }
}

/// Multiplies the alpha of `q` by `a`.
pub(crate) fn fade(q: &mut [Quad], a: f32) {
    for k in q {
        k.color[3] *= a;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_start_at_0_and_end_at_1() {
        for f in [ease_out_cubic, ease_in_out_cubic, ease_out_back, spring] {
            assert!(f(0.0).abs() < 1e-4);
            assert!((f(1.0) - 1.0).abs() < 1e-4);
        }
        assert!((pop(1.0, 1.2, 0.5) - 1.0).abs() < 1e-4);
        assert!((pop(0.5, 1.2, 0.5) - 1.2).abs() < 1e-4);
    }

    #[test]
    fn back_and_spring_overshoot() {
        assert!((0..100).map(|i| ease_out_back(i as f32 / 100.0)).fold(0.0, f32::max) > 1.05);
        assert!((0..100).map(|i| spring(i as f32 / 100.0)).fold(0.0, f32::max) > 1.02);
    }

    #[test]
    fn progress_clamps() {
        assert_eq!(progress(0.0, 1.0, 0.5), 0.0);
        assert_eq!(progress(2.0, 1.0, 0.5), 1.0);
        assert!((progress(1.25, 1.0, 0.5) - 0.5).abs() < 1e-6);
    }
}
