//! Game feel outside the simulation: draw interpolation, particles, cue throttling and HUD hints.
//! Everything here is visual or audio only and uses the game's own RNG, so the simulation stays
//! deterministic.

use render::{Quad, Space};
use sim::{Material, State, Terrain, World, walker};

use crate::Game;

/// Most particles alive at once. New ones are dropped above it.
pub(crate) const MAX_PARTICLES: usize = 480;
/// A walker that moved further than this in one tick (either axis) is drawn at its new place at once.
pub(crate) const SNAP_PX: i32 = 8;
/// Shortest real time between two work cues (dig, tunnel, plank), all together.
pub(crate) const WORK_CUE_SECS: f64 = 0.25;
/// A ramp builder warns during its last planks.
pub(crate) const RAMP_WARN_PLANKS: u8 = 3;
/// Length of the Saved chip pop.
pub(crate) const POP_SECS: f64 = 0.45;
/// Flight of the star from the gate to the Saved pill.
pub(crate) const STAR_FLY_SECS: f64 = 0.45;
/// Widest gap, in world pixels, that gets a pit outline. Dug holes are wider.
pub(crate) const PIT_MAX_W: i32 = 6;
/// Shallowest gap that counts as a pit.
pub(crate) const PIT_MIN_DEPTH: i32 = 3;

/// Narrow pits: air gaps up to `PIT_MAX_W` wide between solid walls, open at the top and at least
/// `PIT_MIN_DEPTH` deep. Returns (x, top y, width, depth) per pit, depth capped at 16.
pub(crate) fn find_pits(t: &Terrain) -> Vec<[i32; 4]> {
    let walled = |x0: i32, x1: i32, y: i32| t.solid(x0 - 1, y) && t.solid(x1 + 1, y) && (x0..=x1).all(|x| !t.solid(x, y));
    let mut out = Vec::new();
    for y in 1..t.height {
        let mut x = 1;
        while x < t.width - 1 {
            if t.solid(x, y) || !t.solid(x - 1, y) {
                x += 1;
                continue;
            }
            // air run starting at x with a wall on its left
            let mut x1 = x;
            while x1 < t.width - 1 && !t.solid(x1 + 1, y) && x1 - x < PIT_MAX_W {
                x1 += 1;
            }
            // A notch in the underside of an arch also has two walls.
            // Only mark entrances that a walker can step into from above.
            if t.solid(x1 + 1, y) && x1 - x < PIT_MAX_W && (x - 1..=x1 + 1).all(|u| !t.solid(u, y - 1)) {
                let mut depth = 1;
                while depth < 16 && walled(x, x1, y + depth) {
                    depth += 1;
                }
                if depth >= PIT_MIN_DEPTH {
                    out.push([x, y, x1 - x + 1, depth]);
                }
            }
            x = x1 + 1;
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shape {
    Dot,
    Star,
    Shard,
    Leaf,
}

pub(crate) struct Particle {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub life: f32,
    pub max: f32,
    pub size: f32,
    pub color: [f32; 3],
    /// Downward acceleration in world pixels per second squared.
    pub grav: f32,
    /// Fraction of horizontal speed lost per second.
    pub drag: f32,
    pub shape: Shape,
}

/// Where a walker stood before the last tick, and the material it was working on.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Prev {
    pub x: i32,
    pub y: i32,
    pub mat: Material,
}

/// A visual effect found by the observer, spawned after the walker scan.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Fx {
    Dig { x: i32, y: i32, mat: Material },
    Tunnel { x: i32, y: i32, dir: i32, mat: Material },
    Plank { x: i32, y: i32, dir: i32 },
    Spring { x: i32, y: i32 },
    Splat { x: i32, y: i32 },
    Splash { x: i32, y: i32 },
    Sparkle { x: i32, y: i32 },
    Shards { x: i32, y: i32 },
    Leaves { x: i32, y: i32, dir: i32 },
    Burst { x: i32, y: i32 },
    /// Celebration at the gate when a level is won.
    /// `n` pieces of each shape.
    Confetti { x: i32, y: i32, n: u32 },
}

/// Drawn position between the previous and the current tick. Large jumps snap.
pub(crate) fn lerp_pos(prev: Option<(i32, i32)>, cur: (i32, i32), alpha: f32) -> (f32, f32) {
    let (cx, cy) = (cur.0 as f32, cur.1 as f32);
    match prev {
        Some((px, py)) if (cur.0 - px).abs() <= SNAP_PX && (cur.1 - py).abs() <= SNAP_PX => {
            let a = alpha.clamp(0.0, 1.0);
            let (px, py) = (px as f32, py as f32);
            (px + (cx - px) * a, py + (cy - py) * a)
        }
        _ => (cx, cy),
    }
}

/// True when a work cue may sound now: never above 1x speed, at most one per `WORK_CUE_SECS`.
pub(crate) fn work_cue_allowed(fast: bool, now: f64, last: f64) -> bool {
    !fast && now - last >= WORK_CUE_SECS
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tint {
    Normal,
    /// Few more walkers may be lost before the quota is out of reach.
    Warn,
    Good,
}

/// Saved chip state. `max_possible` is `World::max_possible`.
pub(crate) fn saved_tint(saved: u32, quota: u32, max_possible: u32, walker_count: u32, running: bool) -> Tint {
    if saved >= quota {
        return Tint::Good;
    }
    let margin = (walker_count / 20).max(1);
    // a level that needs every walker has no margin from the start: warn only after a loss
    if running && max_possible < walker_count && max_possible <= quota + margin {
        Tint::Warn
    } else {
        Tint::Normal
    }
}

/// True for a walker that is dying: splatting, drowning or bursting.
fn dying(st: State) -> bool {
    matches!(st, State::Splat { .. } | State::Vanishing { .. } | State::Exploding { .. })
}

/// Walkers that will not come home: dead, dying, or frozen into crystal. Counted the moment it
/// happens, so the HUD does not wait for the end of a death animation.
pub(crate) fn lost_count(w: &World) -> u32 {
    w.walkers.iter().filter(|k| k.state == State::Dead || k.state == State::Frozen || dying(k.state)).count() as u32
}

/// Walkers still out in the level, without the dying ones (they show under Lost).
pub(crate) fn out_count(w: &World) -> u32 {
    w.walkers.iter().filter(|k| (k.is_pending() && !dying(k.state)) || k.state == State::Stopping).count() as u32
}

/// The most walkers that could still be saved, without waiting for death animations to end.
pub(crate) fn still_possible(w: &World) -> u32 {
    let coming = if w.nuked { 0 } else { w.level.walker_count - w.spawned };
    w.max_possible().min((w.spawned + coming).saturating_sub(lost_count(w)))
}

fn mat_colors(m: Material) -> [[f32; 3]; 2] {
    match m {
        Material::Crystal => [[0.46, 0.73, 0.96], [0.82, 0.95, 1.0]],
        Material::Plank => [[0.88, 0.62, 0.27], [1.0, 0.86, 0.52]],
        _ => [[0.43, 0.27, 0.17], [0.58, 0.42, 0.30]],
    }
}

/// Recipe for a group of particles.
struct Spray<'a> {
    n: usize,
    colors: &'a [[f32; 3]],
    /// Direction range in radians, 0 = right, -PI/2 = up.
    angle: (f32, f32),
    speed: (f32, f32),
    life: (f32, f32),
    size: (f32, f32),
    /// Random offset of the start point, half width and half height.
    spread: (f32, f32),
    grav: f32,
    drag: f32,
    shape: Shape,
}

/// A short effect at a tap, on the real-time clock so it plays while paused too.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mark {
    pub kind: MarkKind,
    /// World point: the walker's middle, or the tap.
    pub x: f32,
    pub y: f32,
    pub t0: f64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum MarkKind {
    /// A job given: ring, stars and the job icon over the walker's head.
    Assign { walker: usize, job: sim::Job },
    /// A tap that found no walker.
    Miss,
}

/// How long a mark lives.
pub(crate) const MARK_SECS: f64 = 0.9;
/// Length of the squash on a walker that took a job.
pub(crate) const SQUASH_SECS: f64 = 0.12;

const UP: f32 = -std::f32::consts::FRAC_PI_2;
const PI: f32 = std::f32::consts::PI;

impl Game {
    /// Records walker positions and work materials before a tick.
    pub(crate) fn capture_prev(&mut self) {
        let t = &self.world.terrain;
        self.prev.clear();
        self.prev.extend(self.world.walkers.iter().map(|w| {
            let mat = match w.state {
                State::Digging { .. } => match t.get(w.x, w.y + 1) {
                    Material::Air => t.get(w.x - 1, w.y + 1),
                    m => m,
                },
                State::Tunneling { .. } => (1..=walker::TUNNEL_REACH + 1)
                    .map(|d| t.get(w.x + w.dir * d, w.y - walker::HEIGHT / 2))
                    .find(|m| m.diggable())
                    .unwrap_or(Material::Air),
                _ => Material::Air,
            };
            Prev { x: w.x, y: w.y, mat }
        }));
    }

    /// Fraction of the next tick already elapsed.
    fn alpha(&self) -> f32 {
        (self.acc / crate::STEP_SECS).clamp(0.0, 1.0) as f32
    }

    /// Offset from a walker's tick position to its drawn position.
    pub(crate) fn draw_offset(&self, i: usize) -> (f32, f32) {
        let Some(w) = self.world.walkers.get(i) else { return (0.0, 0.0) };
        let prev = self.prev.get(i).map(|p| (p.x, p.y));
        let (x, y) = lerp_pos(prev, (w.x, w.y), self.alpha());
        (x - w.x as f32, y - w.y as f32)
    }

    /// Drawn sprite anchor of walker `i`: feet center, interpolated.
    pub(crate) fn draw_pos(&self, i: usize) -> (f32, f32) {
        let w = &self.world.walkers[i];
        let (dx, dy) = self.draw_offset(i);
        (w.x as f32 + 0.5 + dx, w.y as f32 + 1.0 + dy)
    }

    /// Visible bounds of walker `i` at its drawn position.
    pub(crate) fn draw_bounds(&self, i: usize) -> [f32; 4] {
        let [l, t, r, b] = self.walker_bounds(&self.world.walkers[i]);
        let (dx, dy) = self.draw_offset(i);
        [l + dx, t + dy, r + dx, b + dy]
    }

    fn rand_in(&mut self, r: (f32, f32)) -> f32 {
        r.0 + self.rand() * (r.1 - r.0)
    }

    fn spray(&mut self, x: f32, y: f32, s: &Spray) {
        for _ in 0..s.n {
            if self.particles.len() >= MAX_PARTICLES {
                return;
            }
            let a = self.rand_in(s.angle);
            let v = self.rand_in(s.speed);
            let max = self.rand_in(s.life);
            let size = self.rand_in(s.size);
            let c = s.colors[((self.rand() * s.colors.len() as f32) as usize).min(s.colors.len() - 1)];
            let ox = (self.rand() * 2.0 - 1.0) * s.spread.0;
            let oy = (self.rand() * 2.0 - 1.0) * s.spread.1;
            self.particles.push(Particle {
                x: x + ox,
                y: y + oy,
                vx: a.cos() * v,
                vy: a.sin() * v,
                life: max,
                max,
                size,
                color: c,
                grav: s.grav,
                drag: s.drag,
                shape: s.shape,
            });
        }
    }

    pub(crate) fn spawn_fx(&mut self, fx: Fx) {
        let h = walker::HEIGHT as f32;
        match fx {
            Fx::Dig { x, y, mat } => {
                let c = mat_colors(mat);
                self.spray(x as f32 + 0.5, y as f32, &Spray {
                    n: 3,
                    colors: &c,
                    angle: (UP - 1.1, UP + 1.1),
                    speed: (18.0, 38.0),
                    life: (0.35, 0.6),
                    size: (1.2, 2.5),
                    spread: (walker::DIG_REACH as f32, 0.5),
                    grav: 140.0,
                    drag: 1.0,
                    shape: Shape::Shard,
                });
            }
            Fx::Tunnel { x, y, dir, mat } => {
                let c = mat_colors(mat);
                // thrown back over the shoulder
                let back = if dir > 0 { PI } else { 0.0 };
                let tilt = if dir > 0 { 0.5 } else { -0.5 };
                self.spray(x as f32 + 0.5 + dir as f32 * 2.0, y as f32 - h * 0.5, &Spray {
                    n: 3,
                    colors: &c,
                    angle: (back + tilt - 0.4, back + tilt + 0.4),
                    speed: (15.0, 32.0),
                    life: (0.35, 0.55),
                    size: (1.1, 1.8),
                    spread: (0.5, h * 0.35),
                    grav: 130.0,
                    drag: 1.2,
                    shape: Shape::Shard,
                });
            }
            Fx::Plank { x, y, dir } => {
                let len = (walker::PLANK_LEN - 1) as f32;
                let cx = x as f32 + 0.5 + dir as f32 * len * 0.5;
                self.spray(cx, y as f32 + 0.5, &Spray {
                    n: 4,
                    colors: &[[0.92, 0.84, 0.66], [0.80, 0.70, 0.52]],
                    angle: (UP - 1.3, UP + 1.3),
                    speed: (5.0, 12.0),
                    life: (0.35, 0.6),
                    size: (1.6, 2.6),
                    spread: (len * 0.5, 0.3),
                    grav: -6.0,
                    drag: 2.5,
                    shape: Shape::Dot,
                });
            }
            Fx::Spring { x, y } => {
                self.spray(x as f32 + 0.5, y as f32 + 0.5, &Spray {
                    n: 6,
                    colors: &[[1.0, 1.0, 1.0], [1.0, 0.75, 0.80], [0.95, 0.90, 0.95]],
                    angle: (PI + 0.35, 2.0 * PI - 0.35),
                    speed: (14.0, 28.0),
                    life: (0.25, 0.45),
                    size: (1.8, 3.0),
                    spread: (1.5, 0.3),
                    grav: 10.0,
                    drag: 3.0,
                    shape: Shape::Dot,
                });
            }
            Fx::Splat { x, y } => {
                self.spray(x as f32 + 0.5, y as f32 - 1.0, &Spray {
                    n: 6,
                    colors: &[[1.0, 0.92, 0.45], [1.0, 1.0, 1.0], [1.0, 0.70, 0.35]],
                    angle: (PI + 0.2, 2.0 * PI - 0.2),
                    speed: (16.0, 30.0),
                    life: (0.45, 0.7),
                    size: (2.0, 3.0),
                    spread: (1.0, 0.5),
                    grav: 40.0,
                    drag: 2.0,
                    shape: Shape::Star,
                });
            }
            Fx::Splash { x, y } => {
                self.spray(x as f32 + 0.5, y as f32, &Spray {
                    n: 8,
                    colors: &[[0.60, 0.85, 1.0], [0.85, 0.95, 1.0], [0.35, 0.62, 0.95]],
                    angle: (UP - 0.7, UP + 0.7),
                    speed: (25.0, 48.0),
                    life: (0.45, 0.75),
                    size: (1.2, 2.0),
                    spread: (2.0, 0.0),
                    grav: 170.0,
                    drag: 0.5,
                    shape: Shape::Dot,
                });
            }
            Fx::Sparkle { x, y } => {
                self.spray(x as f32 + 0.5, y as f32 - h * 0.5, &Spray {
                    n: 10,
                    colors: &[[1.0, 0.90, 0.40], [1.0, 1.0, 1.0], [0.55, 1.0, 0.70]],
                    angle: (0.0, 2.0 * PI),
                    speed: (8.0, 26.0),
                    life: (0.5, 0.9),
                    size: (2.2, 3.4),
                    spread: (2.0, h * 0.3),
                    grav: -12.0,
                    drag: 2.5,
                    shape: Shape::Star,
                });
            }
            Fx::Shards { x, y } => {
                self.spray(x as f32 + 0.5, y as f32 - walker::CRYSTAL_H as f32 * 0.5, &Spray {
                    n: 10,
                    colors: &[[0.46, 0.73, 0.96], [0.82, 0.95, 1.0], [1.0, 1.0, 1.0]],
                    angle: (0.0, 2.0 * PI),
                    speed: (20.0, 45.0),
                    life: (0.35, 0.6),
                    size: (1.4, 2.3),
                    spread: (walker::CRYSTAL_W as f32 * 0.4, walker::CRYSTAL_H as f32 * 0.4),
                    grav: 120.0,
                    drag: 1.5,
                    shape: Shape::Shard,
                });
            }
            Fx::Leaves { x, y, dir } => {
                let back = if dir > 0 { PI } else { 0.0 };
                self.spray(x as f32 + 0.5, y as f32 - h, &Spray {
                    n: 4,
                    colors: &[[0.35, 0.80, 0.45], [0.55, 0.88, 0.40], [0.25, 0.65, 0.45]],
                    angle: (back - 0.6, back + 0.6),
                    speed: (6.0, 14.0),
                    life: (0.8, 1.3),
                    size: (2.4, 3.4),
                    spread: (2.0, 1.0),
                    grav: 14.0,
                    drag: 0.8,
                    shape: Shape::Leaf,
                });
            }
            Fx::Burst { x, y } => {
                self.spray(x as f32 + 0.5, y as f32 - h * 0.5, &Spray {
                    n: 24,
                    colors: &[[0.45, 0.95, 0.95], [1.0, 0.85, 0.35], [1.0, 1.0, 1.0], [0.6, 0.75, 1.0]],
                    angle: (0.0, 2.0 * PI),
                    speed: (20.0, 75.0),
                    life: (0.5, 1.3),
                    size: (0.8, 2.2),
                    spread: (0.0, 0.0),
                    grav: 90.0,
                    drag: 1.5,
                    shape: Shape::Dot,
                });
            }
            Fx::Confetti { x, y, n } => {
                // reduced motion keeps only a few pieces
                let n = if self.settings.reduce_motion { n.min(3) } else { n } as usize;
                let colors = [[1.0, 0.80, 0.30], [0.40, 0.90, 0.55], [1.0, 1.0, 1.0], [0.6, 0.75, 1.0]];
                for shape in [Shape::Star, Shape::Dot] {
                    self.spray(x as f32 + 0.5, y as f32, &Spray {
                        n,
                        colors: &colors,
                        angle: (UP - 1.0, UP + 1.0),
                        speed: (40.0, 110.0),
                        life: (1.2, 2.0),
                        size: (2.0, 3.6),
                        spread: (4.0, 2.0),
                        grav: 60.0,
                        drag: 0.9,
                        shape,
                    });
                }
            }
        }
    }

    pub(crate) fn update_particles(&mut self, dt: f32) {
        for p in &mut self.particles {
            p.vy += p.grav * dt;
            p.vx *= (1.0 - p.drag * dt).max(0.0);
            if p.shape == Shape::Leaf {
                // flutter side to side while drifting down
                p.vx += (p.life * 9.0).sin() * 50.0 * dt;
                p.vy = p.vy.min(14.0);
            }
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.life -= dt;
        }
        self.particles.retain(|p| p.life > 0.0);
    }

    pub(crate) fn draw_particles(&self, q: &mut Vec<Quad>) {
        for p in &self.particles {
            let a = (p.life / p.max).clamp(0.0, 1.0);
            let sz = p.size * (0.5 + 0.5 * a);
            let c = [p.color[0], p.color[1], p.color[2], a];
            let (x, y) = (p.x - sz * 0.5, p.y - sz * 0.5);
            match p.shape {
                Shape::Dot => q.push(Quad::rounded(Space::World, x, y, sz, sz, sz * 0.5, c)),
                Shape::Shard => {
                    q.push(Quad::rounded(Space::World, x-0.2,y,sz*1.23,sz*1.18,sz*0.4,[0.12,0.055,0.10,a]));
                    q.push(Quad::rounded(Space::World,x,y,sz,sz*0.93,sz*0.35,c));
                    q.push(Quad::rounded(Space::World,x+0.12*sz,y+0.1*sz,sz*0.56,sz*0.24,sz*0.12,[1.0,0.87,0.58,a*0.64]));
                }
                Shape::Leaf => q.push(Quad::rounded(Space::World, x, p.y - sz * 0.3, sz, sz * 0.6, sz * 0.3, c)),
                Shape::Star => {
                    let t = (sz * 0.34).max(0.35);
                    q.push(Quad::rounded(Space::World, x, p.y - t * 0.5, sz, t, t * 0.5, c));
                    q.push(Quad::rounded(Space::World, p.x - t * 0.5, y, t, sz, t * 0.5, c));
                }
            }
        }
    }

    /// Drops old marks and notes job stock changes for the badge bump.
    pub(crate) fn update_marks(&mut self) {
        let now = self.time;
        self.marks.retain(|m| now - m.t0 < MARK_SECS);
        for i in 0..sim::Job::COUNT {
            if self.world.job_stock[i] != self.stock_seen[i] {
                self.stock_seen[i] = self.world.job_stock[i];
                self.stock_bump[i] = now;
            }
        }
    }

    /// Records a job given to walker `i`: squash, ring, stars and the icon pop.
    pub(crate) fn mark_assign(&mut self, i: usize, job: sim::Job) {
        if self.assigned_at.len() <= i {
            self.assigned_at.resize(i + 1, -10.0);
        }
        self.assigned_at[i] = self.time;
        self.last_assign = Some((i, self.time));
        let [l, t, r, b] = self.draw_bounds(i);
        self.marks.push(Mark { kind: MarkKind::Assign { walker: i, job }, x: (l + r) * 0.5, y: (t + b) * 0.5, t0: self.time });
    }

    /// Horizontal and vertical scale of walker `i` while it squashes after taking a job.
    pub(crate) fn squash(&self, i: usize) -> Option<(f32, f32)> {
        let t0 = *self.assigned_at.get(i)?;
        let p = crate::anim::progress(self.time, t0, SQUASH_SECS);
        if p >= 1.0 {
            return None;
        }
        let k = (p * PI).sin();
        Some((1.0 + 0.15 * k, 1.0 - 0.15 * k))
    }

    /// Draws the tap marks: assign rings with stars and the job icon, grey rings for missed taps.
    pub(crate) fn draw_marks(&self, q: &mut Vec<Quad>, cam: &render::Camera) {
        use crate::anim;
        let s = self.play_scale();
        for m in &self.marks {
            let t = (self.time - m.t0) as f32;
            match m.kind {
                MarkKind::Assign { walker, job } => {
                    let (cx, cy) = Self::to_screen(cam, m.x, m.y);
                    // ring: 8 to 26 world px across in 0.3 s, fading
                    let p = (t / 0.3).clamp(0.0, 1.0);
                    if p < 1.0 {
                        let r = (4.0 + 9.0 * anim::ease_out_cubic(p)) * cam.zoom;
                        ring(q, cx, cy, r, (1.5 * cam.zoom).max(2.0 * s), [1.0, 0.80, 0.30, 1.0 - p]);
                    }
                    // six stars rising and spreading
                    let sp = (t / 0.6).clamp(0.0, 1.0);
                    if sp < 1.0 {
                        for k in 0..6 {
                            let a = UP + (k as f32 - 2.5) * 0.45;
                            let d = (6.0 + 16.0 * anim::ease_out_cubic(sp)) * cam.zoom.min(4.0 * s);
                            let (x, y) = (cx + a.cos() * d, cy + a.sin() * d - 6.0 * s * sp);
                            let z = 6.0 * s * (1.0 - sp * 0.6);
                            let c = [1.0, 0.92, 0.5, 1.0 - sp];
                            q.push(Quad::rounded(Space::Screen, x - z * 0.5, y - z * 0.15, z, z * 0.3, z * 0.15, c));
                            q.push(Quad::rounded(Space::Screen, x - z * 0.15, y - z * 0.5, z * 0.3, z, z * 0.15, c));
                        }
                    }
                    // the job icon pops over the head, holds, then fades
                    if self.world.walkers.get(walker).is_some() {
                        let [l, top, r, _] = self.draw_bounds(walker);
                        let (hx, hy) = Self::to_screen(cam, (l + r) * 0.5, top);
                        let sc = anim::pop(t / 0.2, 1.2, 0.6);
                        let a = 1.0 - ((t - 0.7) / 0.2).clamp(0.0, 1.0);
                        let box_s = 26.0 * s * sc;
                        let (w,h)=(box_s,box_s);
                        let (x,y)=(hx-w*0.5,hy-8.0*s-h);
                        q.push(Quad::rounded(Space::Screen, hx - box_s * 0.62, y + h * 0.5 - box_s * 0.62, box_s * 1.24, box_s * 1.24, box_s * 0.62, [0.08, 0.09, 0.15, 0.8 * a]));
                        q.push(self.landscape.tool(job,x,y,box_s,a));
                    }
                }
                MarkKind::Miss => {
                    let p = (t / 0.2).clamp(0.0, 1.0);
                    if p < 1.0 {
                        let (cx, cy) = Self::to_screen(cam, m.x, m.y);
                        let r = (6.0 + 4.0 * anim::ease_out_cubic(p)) * s;
                        ring(q, cx, cy, r, 2.0 * s, [0.75, 0.78, 0.86, 0.8 * (1.0 - p)]);
                    }
                }
            }
        }
    }

    /// Small plank counter above ramp builders on their last planks, flashing.
    pub(crate) fn draw_plank_warnings(&self, q: &mut Vec<Quad>, cam: &render::Camera) {
        let s = self.play_scale();
        let flash = 0.55 + 0.45 * (self.time as f32 * 9.0).sin().abs();
        for (i, w) in self.world.walkers.iter().enumerate() {
            let left = match w.state {
                State::Building { planks, .. } if planks <= RAMP_WARN_PLANKS => planks,
                _ => continue,
            };
            let [l, t, r, _] = self.draw_bounds(i);
            let (cx, top) = Self::to_screen(cam, (l + r) * 0.5, t);
            let (bw, bh, gap, pad) = (12.0 * s, 4.0 * s, 3.0 * s, 4.0 * s);
            let slots = RAMP_WARN_PLANKS as f32;
            let pw = slots * bw + (slots - 1.0) * gap + 2.0 * pad;
            let ph = bh + 2.0 * pad;
            let (px, py) = (cx - pw * 0.5, top - ph - 6.0 * s);
            let rim = if left == 0 { crate::ui::BAD } else { crate::ui::ACCENT };
            q.push(Quad::rounded(Space::Screen, px - 1.5 * s, py - 1.5 * s, pw + 3.0 * s, ph + 3.0 * s, ph * 0.5 + 1.5 * s, [rim[0], rim[1], rim[2], flash]));
            q.push(Quad::rounded(Space::Screen, px, py, pw, ph, ph * 0.5, crate::ui::PANEL));
            for k in 0..RAMP_WARN_PLANKS {
                let x = px + pad + k as f32 * (bw + gap);
                let col = if k < left { [0.88, 0.62, 0.27, flash] } else { [0.30, 0.32, 0.42, 0.8] };
                q.push(Quad::rounded(Space::Screen, x, py + pad, bw, bh, 1.0 * s, col));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn underside_of_an_arch_has_no_pit_markers() {
        let mut t = Terrain::new(72, 52);
        t.fill(sim::Rect::new(0, 10, 72, 8), Material::Rock);
        for x in [18, 54] {
            t.fill_ellipse(x, 18, 18, 15, Material::Rock);
        }
        assert!(find_pits(&t).is_empty());
    }

    #[test]
    fn finds_narrow_pits_but_not_dug_holes() {
        let mut t = Terrain::new(60, 30);
        t.fill(sim::terrain::Rect { x: 0, y: 20, w: 60, h: 10 }, Material::Soil);
        // a 3 wide, 6 deep notch and a 9 wide hole
        t.fill(sim::terrain::Rect { x: 10, y: 20, w: 3, h: 6 }, Material::Air);
        t.fill(sim::terrain::Rect { x: 30, y: 20, w: 9, h: 6 }, Material::Air);
        // a 2 deep dent is too shallow
        t.fill(sim::terrain::Rect { x: 50, y: 20, w: 2, h: 2 }, Material::Air);
        let pits = find_pits(&t);
        assert_eq!(pits, vec![[10, 20, 3, 6]]);
    }

    #[test]
    fn lerp_moves_between_ticks_and_snaps_jumps() {
        assert_eq!(lerp_pos(Some((10, 20)), (11, 20), 0.0), (10.0, 20.0));
        assert_eq!(lerp_pos(Some((10, 20)), (11, 20), 0.5), (10.5, 20.0));
        assert_eq!(lerp_pos(Some((10, 20)), (11, 23), 1.0), (11.0, 23.0));
        // fastest continuous motion (launch: 7 px up a tick) is still smoothed
        assert_eq!(lerp_pos(Some((10, 20)), (12, 13), 0.5), (11.0, 16.5));
        // teleports and new walkers snap
        assert_eq!(lerp_pos(Some((10, 20)), (10, 8), 0.5), (10.0, 8.0));
        assert_eq!(lerp_pos(None, (5, 6), 0.3), (5.0, 6.0));
        // alpha is clamped
        assert_eq!(lerp_pos(Some((0, 0)), (2, 0), 3.0), (2.0, 0.0));
    }

    #[test]
    fn work_cues_are_throttled_and_muted_when_fast() {
        assert!(work_cue_allowed(false, 1.0, -10.0));
        assert!(!work_cue_allowed(false, 1.1, 1.0));
        assert!(work_cue_allowed(false, 1.25, 1.0));
        assert!(!work_cue_allowed(true, 5.0, 0.0));
        // a dig every 4 ticks plus a tunnel every 3 ticks for 10 seconds stays near 4 cues a second
        let (mut last, mut n) = (-10.0, 0);
        for tick in 0..300u32 {
            let now = tick as f64 / 30.0;
            if (tick % 4 == 0 || tick % 3 == 0) && work_cue_allowed(false, now, last) {
                last = now;
                n += 1;
            }
        }
        assert!(n <= 41, "{n} cues in 10 s");
    }

    #[test]
    fn lost_counts_dying_and_frozen_at_once() {
        let mut w = World::new(sim::Level::first_slice());
        let total = w.level.walker_count;
        for st in [State::Walking, State::Stopping, State::Splat { timer: 5 }, State::Vanishing { timer: 5 }, State::Frozen, State::Dead, State::Exited] {
            let mut k = sim::Walker::new(0, 0, 1);
            k.state = st;
            w.walkers.push(k);
        }
        w.spawned = 7;
        w.saved = 1;
        assert_eq!(lost_count(&w), 4);
        assert_eq!(out_count(&w), 2);
        // saved + lost + out + to come = total
        assert_eq!(w.saved + lost_count(&w) + out_count(&w) + (total - w.spawned), total);
        assert_eq!(still_possible(&w), total - 4);
    }

    #[test]
    fn saved_chip_tint() {
        // met
        assert_eq!(saved_tint(8, 8, 10, 10, true), Tint::Good);
        // nothing lost yet: no warning even when the quota is everyone
        assert_eq!(saved_tint(0, 10, 10, 10, true), Tint::Normal);
        assert_eq!(saved_tint(0, 8, 10, 10, true), Tint::Normal);
        // one lost of 10 with quota 8: one more loss is the last
        assert_eq!(saved_tint(2, 8, 9, 10, true), Tint::Warn);
        // two lost: every remaining walker must be saved
        assert_eq!(saved_tint(2, 8, 8, 10, true), Tint::Warn);
        // plenty of slack
        assert_eq!(saved_tint(0, 5, 9, 10, true), Tint::Normal);
        // over: no warning
        assert_eq!(saved_tint(2, 8, 7, 10, false), Tint::Normal);
    }
}

/// Ring of radius `r` and stroke `w` around (cx, cy) in screen space, built from round dots.
pub(crate) fn ring(q: &mut Vec<Quad>, cx: f32, cy: f32, r: f32, w: f32, color: [f32; 4]) {
    let n = ((r * std::f32::consts::TAU / (w * 0.8)).ceil() as usize).clamp(12, 96);
    for k in 0..n {
        let a = k as f32 * std::f32::consts::TAU / n as f32;
        let (x, y) = (cx + a.cos() * r, cy + a.sin() * r);
        q.push(Quad::rounded(Space::Screen, x - w * 0.5, y - w * 0.5, w, w, w * 0.5, color));
    }
}
