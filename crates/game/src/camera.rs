//! View camera: fit-to-playfield zoom, a default close view that follows the crowd, player zoom and pan.

use render::Camera;
use sim::State;

use crate::Game;
use crate::hud::MAX_VIEW_ZOOM;
use crate::ui::Rect;

/// How fast the follow camera closes on its target, per second.
const FOLLOW_RATE: f32 = 2.5;
/// Camera ease from the whole level to the close view after the start.
pub(crate) const INTRO_SECS: f64 = 0.9;
/// Keyboard pan speed in logical pixels per second.
const KEY_PAN_SPEED: f32 = 700.0;

impl Game {
    fn world_size(&self) -> (f32, f32) {
        (self.world.terrain.width as f32, self.world.terrain.height as f32)
    }

    fn view_rect(&self) -> Rect {
        self.hud().overview(self.intro_blend())
    }

    /// Zoom that shows the whole level in the playfield. Fractional: terrain is shaded and sprites filtered.
    pub(crate) fn fit_zoom(&self) -> f32 {
        let (ww, wh) = self.world_size();
        self.view_rect().fit_zoom(ww, wh - self.landscape.sky)
    }

    /// View zoom (a multiple of the fit zoom) at the start of a level.
    pub(crate) fn default_view_zoom(&self) -> f32 {
        let (ww, wh) = self.world_size();
        let h = self.hud();
        let active = wh - self.landscape.sky;
        h.default_zoom(ww, active) / h.fit_zoom(ww, active)
    }

    pub(crate) fn max_view_zoom(&self) -> f32 {
        MAX_VIEW_ZOOM.max(self.default_view_zoom() * 2.5)
    }

    /// Current view zoom: the player's, or the default. Before the start the whole level shows,
    /// and the camera eases in to the default over the first moments.
    pub(crate) fn view_zoom(&self) -> f32 {
        let z = self.view_zoom.unwrap_or_else(|| crate::anim::lerp(1.0, self.default_view_zoom(), self.intro_blend()));
        z.clamp(1.0, self.max_view_zoom())
    }

    /// 0 while the level waits for its start, easing to 1 over `INTRO_SECS` after it.
    pub(crate) fn intro_blend(&self) -> f32 {
        if self.ready && self.screen == crate::ui::Screen::Playing {
            return 0.0;
        }
        // reduced motion cuts straight to the close view
        if self.settings.reduce_motion {
            return 1.0;
        }
        crate::anim::ease_in_out_cubic(crate::anim::progress(self.time, self.intro_at, INTRO_SECS))
    }

    pub(crate) fn camera(&self) -> Camera {
        let (sw, sh) = self.renderer.size();
        let v = self.view_rect();
        let (ww, wh) = self.world_size();
        let zoom = self.fit_zoom() * self.view_zoom();
        let (vw, vh) = (v.w / zoom, v.h / zoom);
        let (cx, cy) = self.view_center.unwrap_or_else(|| {
            let b = self.intro_blend();
            let (fx, fy) = self.follow_center;
            (crate::anim::lerp(ww * 0.5, fx, b), crate::anim::lerp((wh + self.landscape.sky) * 0.5, fy, b))
        });
        let cx = if vw >= ww { ww * 0.5 } else { cx.clamp(vw * 0.5, ww - vw * 0.5) };
        let cy = if vh >= wh - self.landscape.sky {
            // Keep the route grounded as the view expands above the scenery.
            let extra = (vh - (wh - self.landscape.sky)).max(0.0);
            (wh - vh * 0.5 + (extra * 0.6).min(18.0)).max(wh * 0.5)
        } else {
            cy.clamp(vh * 0.5, wh - vh * 0.5)
        };
        let origin = [cx - (v.x + v.w * 0.5) / zoom, cy - (v.y + v.h * 0.5) / zoom];
        Camera { origin, zoom, _pad: 0.0, screen: [sw as f32, sh as f32], world: [ww, wh] }
    }

    /// Current view center after clamping, in world units.
    pub(crate) fn center(&self) -> (f32, f32) {
        let cam = self.camera();
        let v = self.view_rect();
        (cam.origin[0] + (v.x + v.w * 0.5) / cam.zoom, cam.origin[1] + (v.y + v.h * 0.5) / cam.zoom)
    }

    /// Moves the view by a screen-space drag. The camera stops following the crowd.
    pub(crate) fn pan(&mut self, dx: f32, dy: f32) {
        let zoom = self.camera().zoom;
        let (cx, cy) = self.center();
        self.view_center = Some((cx - dx / zoom, cy - dy / zoom));
        self.view_zoom = Some(self.view_zoom());
    }

    /// Zooms by `factor`, keeping the world point under screen (x, y) in place.
    pub(crate) fn zoom_at(&mut self, factor: f32, x: f32, y: f32) {
        let before = self.camera();
        let (wx, wy) = Self::to_world(&before, x, y);
        let vz = (self.view_zoom() * factor).clamp(1.0, self.max_view_zoom());
        self.view_zoom = Some(vz);
        let zoom = self.fit_zoom() * vz;
        let v = self.view_rect();
        let (ox, oy) = (wx - x / zoom, wy - y / zoom);
        self.view_center = Some((ox + (v.x + v.w * 0.5) / zoom, oy + (v.y + v.h * 0.5) / zoom));
    }

    /// Switches between the whole level and the default close view that follows the crowd.
    pub(crate) fn toggle_fit(&mut self) {
        if self.view_zoom() > 1.01 {
            self.view_zoom = Some(1.0);
            self.view_center = Some(self.center());
        } else {
            self.view_zoom = None;
            self.view_center = None;
            self.follow_center = self.follow_target();
        }
    }

    /// Goes back to the default view that follows the crowd.
    pub(crate) fn reset_view(&mut self) {
        self.view_zoom = None;
        self.view_center = None;
        self.follow_center = self.follow_target();
    }

    /// Where the follow camera looks: the middle of the walkers on the move, or the portal before any arrive.
    pub(crate) fn follow_target(&self) -> (f32, f32) {
        let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
        for w in self.world.walkers.iter().filter(|w| w.is_active() && w.state != State::Stopping) {
            sx += w.x as f32;
            sy += w.y as f32 - sim::walker::HEIGHT as f32 * 0.5;
            n += 1.0;
        }
        let (tx, ty) = if n > 0.0 { (sx / n, sy / n) } else { (self.level.spawn.0 as f32, self.level.spawn.1 as f32) };
        // while the coach marks a spot, the view keeps it in sight
        match self.coach.as_ref().filter(|c| c.step == crate::coach::CoachStep::Spot) {
            Some(c) if self.coach_step().is_some() => ((tx + c.x as f32) * 0.5, (ty + c.y as f32 - sim::walker::HEIGHT as f32 * 0.5) * 0.5),
            _ => (tx, ty),
        }
    }

    /// Moves the follow camera toward its target and applies held arrow keys.
    pub(crate) fn update_camera(&mut self, dt: f32) {
        let (tx, ty) = self.follow_target();
        let k = 1.0 - (-FOLLOW_RATE * dt).exp();
        self.follow_center.0 += (tx - self.follow_center.0) * k;
        self.follow_center.1 += (ty - self.follow_center.1) * k;
        let [l, r, u, d] = self.arrows;
        let (ax, ay) = ((r as i32 - l as i32) as f32, (d as i32 - u as i32) as f32);
        if (ax != 0.0 || ay != 0.0) && self.overlay.is_none() {
            let step = KEY_PAN_SPEED * self.play_scale() * dt;
            match self.screen {
                crate::ui::Screen::Playing => self.pan(-ax * step, -ay * step),
                crate::ui::Screen::Levels => {}
                crate::ui::Screen::Title => {}
            }
        }
    }

    pub(crate) fn to_world(cam: &Camera, x: f32, y: f32) -> (f32, f32) {
        (cam.origin[0] + x / cam.zoom, cam.origin[1] + y / cam.zoom)
    }

    pub(crate) fn to_screen(cam: &Camera, x: f32, y: f32) -> (f32, f32) {
        ((x - cam.origin[0]) * cam.zoom, (y - cam.origin[1]) * cam.zoom)
    }
}
