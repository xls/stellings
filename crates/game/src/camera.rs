//! View camera: fit-to-screen zoom, player zoom and pan.

use render::Camera;

use crate::Game;
use crate::ui::*;

impl Game {
    /// Zoom that shows the whole level in the view.
    pub(crate) fn fit_zoom(&self) -> f32 {
        let (sw, _) = self.renderer.size();
        let view_h = (self.bar_top() - self.insets[1]).max(1.0);
        let (ww, wh) = (self.world.terrain.width as f32, self.world.terrain.height as f32);
        (sw as f32 / ww).min(view_h / wh)
    }

    /// Zoom at view zoom 1. Mouse screens fit the whole level at a whole-number scale for crisp pixels.
    /// Touch screens fit the level height, so walkers are larger, and pan sideways.
    pub(crate) fn base_zoom(&self) -> f32 {
        if self.touch_ui {
            let view_h = (self.bar_top() - self.insets[1]).max(1.0);
            view_h / self.world.terrain.height as f32
        } else {
            let fit = self.fit_zoom();
            if fit >= 1.0 { fit.floor() } else { fit }
        }
    }

    /// Smallest view zoom: the whole level visible.
    pub(crate) fn min_view_zoom(&self) -> f32 {
        (self.fit_zoom() / self.base_zoom()).min(1.0)
    }

    pub(crate) fn camera(&self) -> Camera {
        let (sw, sh) = self.renderer.size();
        let (sw, sh) = (sw as f32, sh as f32);
        let top = self.insets[1];
        let view_h = (self.bar_top() - top).max(1.0);
        let (ww, wh) = (self.world.terrain.width as f32, self.world.terrain.height as f32);
        let zoom = self.base_zoom() * self.view_zoom;
        let (vw, vh) = (sw / zoom, view_h / zoom);
        // a level wider than the view starts at the portal
        let default_x = if vw < ww { self.level.spawn.0 as f32 } else { ww * 0.5 };
        let (cx, cy) = self.view_center.unwrap_or((default_x, wh * 0.5));
        let cx = if vw >= ww { ww * 0.5 } else { cx.clamp(vw * 0.5, ww - vw * 0.5) };
        let cy = if vh >= wh { wh * 0.5 } else { cy.clamp(vh * 0.5, wh - vh * 0.5) };
        let origin = [cx - vw * 0.5, cy - vh * 0.5 - top / zoom];
        Camera { origin, zoom, _pad: 0.0, screen: [sw, sh], world: [ww, wh] }
    }

    /// Current view center after clamping, in world units.
    pub(crate) fn center(&self) -> (f32, f32) {
        let cam = self.camera();
        let (sw, _) = self.renderer.size();
        let top = self.insets[1];
        let view_h = (self.bar_top() - top).max(1.0);
        (cam.origin[0] + sw as f32 * 0.5 / cam.zoom, cam.origin[1] + (top + view_h * 0.5) / cam.zoom)
    }

    /// Moves the view by a screen-space drag.
    pub(crate) fn pan(&mut self, dx: f32, dy: f32) {
        let zoom = self.camera().zoom;
        let (cx, cy) = self.center();
        self.view_center = Some((cx - dx / zoom, cy - dy / zoom));
    }

    /// Zooms by `factor`, keeping the world point under screen (x, y) in place.
    pub(crate) fn zoom_at(&mut self, factor: f32, x: f32, y: f32) {
        let before = self.camera();
        let (wx, wy) = Self::to_world(&before, x, y);
        self.view_zoom = (self.view_zoom * factor).clamp(self.min_view_zoom(), MAX_VIEW_ZOOM);
        let zoom = self.base_zoom() * self.view_zoom;
        let (sw, _) = self.renderer.size();
        let top = self.insets[1];
        let view_h = (self.bar_top() - top).max(1.0);
        let (ox, oy) = (wx - x / zoom, wy - y / zoom);
        self.view_center = Some((ox + sw as f32 * 0.5 / zoom, oy + (top + view_h * 0.5) / zoom));
    }

    pub(crate) fn to_world(cam: &Camera, x: f32, y: f32) -> (f32, f32) {
        (cam.origin[0] + x / cam.zoom, cam.origin[1] + y / cam.zoom)
    }

    pub(crate) fn to_screen(cam: &Camera, x: f32, y: f32) -> (f32, f32) {
        ((x - cam.origin[0]) * cam.zoom, (y - cam.origin[1]) * cam.zoom)
    }
}
