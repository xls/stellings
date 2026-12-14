//! Walker behaviour. Feet position (x, y) is the lowest body pixel. Ground is at y + 1.

use crate::terrain::{Material, Rect, Terrain};

pub const HEIGHT: i32 = 10;
/// Highest ledge a walker climbs without help.
pub const STEP_UP: i32 = 4;
/// Deepest drop a walker follows without falling.
pub const STEP_DOWN: i32 = 3;
/// Pixels fallen per tick.
pub const FALL_SPEED: i32 = 3;
/// A longer fall than this kills the walker on landing.
pub const SAFE_FALL: i32 = 72;
/// A glider opens its cape after this many pixels of falling.
pub const GLIDE_OPEN: i32 = 20;
pub const SPLAT_TICKS: u8 = 24;
pub const EXIT_TICKS: u8 = 20;
pub const SHRUG_TICKS: u8 = 16;
pub const VANISH_TICKS: u8 = 20;
pub const EXPLODE_TICKS: u8 = 24;
/// Nuke countdown in ticks (10 seconds).
pub const NUKE_TICKS: u16 = 300;
/// Ticks per climbed pixel.
pub const CLIMB_PERIOD: u8 = 2;
pub const CLIMB_OVER_TICKS: u8 = 16;
/// Ticks between dug rows.
pub const DIG_PERIOD: u8 = 4;
/// Dig hole half width.
pub const DIG_REACH: i32 = 4;
/// Ticks per tunnelled pixel.
pub const TUNNEL_PERIOD: u8 = 3;
/// How far ahead a tunneler clears.
pub const TUNNEL_REACH: i32 = 5;
/// A tunneler walks up to this far to reach soil before giving up.
pub const TUNNEL_LOOKAHEAD: i32 = 16;
/// Ticks per plank.
pub const RAMP_PERIOD: u8 = 16;
pub const RAMP_PLANKS: u8 = 12;
pub const PLANK_LEN: i32 = 6;
pub const SPRING_PLACE_TICKS: u8 = 20;
/// Tick of the spring placing animation on which the pad appears.
pub const SPRING_PLACE_AT: u8 = 14;
pub const FREEZE_TICKS: u8 = 28;
/// Crystal block size.
pub const CRYSTAL_W: i32 = 12;
pub const CRYSTAL_H: i32 = 12;
/// Horizontal reach of a stopper on each side.
pub const STOP_REACH: i32 = 4;
/// Spring launch: horizontal speed and initial upward speed, in quarter pixels per tick.
pub const LAUNCH_VX: i32 = 2;
pub const LAUNCH_VY4: i32 = -30;
/// Gravity in quarter pixels per tick squared.
pub const GRAVITY4: i32 = 2;

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Job {
    Climb = 0,
    Glide,
    Dig,
    Tunnel,
    Ramp,
    Spring,
    Stop,
    Freeze,
}

impl Job {
    pub const COUNT: usize = 8;
    pub const ALL: [Job; Job::COUNT] =
        [Job::Climb, Job::Glide, Job::Dig, Job::Tunnel, Job::Ramp, Job::Spring, Job::Stop, Job::Freeze];

    /// Name used in level files.
    pub fn key(self) -> &'static str {
        match self {
            Job::Climb => "climb",
            Job::Glide => "glide",
            Job::Dig => "dig",
            Job::Tunnel => "tunnel",
            Job::Ramp => "ramp",
            Job::Spring => "spring",
            Job::Stop => "stop",
            Job::Freeze => "freeze",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Job::Climb => "Climber",
            Job::Glide => "Glider",
            Job::Dig => "Digger",
            Job::Tunnel => "Tunneler",
            Job::Ramp => "Ramp builder",
            Job::Spring => "Spring pad",
            Job::Stop => "Stopper",
            Job::Freeze => "Freezer",
        }
    }

    /// Traits stay with the walker and do not interrupt what it is doing.
    pub fn is_trait(self) -> bool {
        matches!(self, Job::Climb | Job::Glide)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    Walking,
    Falling { dist: i32 },
    Gliding,
    Launched { vx: i32, vy4: i32, peak: i32 },
    Climbing { timer: u8 },
    ClimbOver { timer: u8 },
    Digging { timer: u8 },
    Tunneling { timer: u8 },
    Building { timer: u8, planks: u8 },
    OutOfPlanks { timer: u8 },
    PlacingSpring { timer: u8 },
    Stopping,
    Freezing { timer: u8 },
    /// Turned into a crystal block. Not saved, not dead.
    Frozen,
    Shrug { timer: u8 },
    Splat { timer: u8 },
    /// Lost in water.
    Vanishing { timer: u8 },
    /// Burst at the end of a nuke countdown.
    Exploding { timer: u8 },
    Exiting { timer: u8 },
    Exited,
    Dead,
}

/// Side effects a walker asks the world to apply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    PlaceSpring { x: i32, y: i32 },
    /// A freezer turned into this crystal block. The world lifts other walkers out of it.
    Crystal { rect: Rect },
}

/// True when a walker with feet at (x, y) stands on something. A one pixel gap with solid
/// ground on both sides counts as ground, so walkers step over it.
pub fn grounded(t: &Terrain, x: i32, y: i32) -> bool {
    t.solid(x, y + 1) || (t.solid(x - 1, y + 1) && t.solid(x + 1, y + 1))
}

/// What a walker sees of other walkers during its step.
pub struct Context<'a> {
    /// Stoppers: walker index, feet x, feet y, facing.
    pub stoppers: &'a [(usize, i32, i32, i32)],
    pub me: usize,
}

#[derive(Clone, Debug)]
pub struct Walker {
    pub x: i32,
    pub y: i32,
    /// +1 right, -1 left.
    pub dir: i32,
    pub state: State,
    /// Ticks spent in the current state kind. Drives animation frames.
    pub age: u32,
    pub climber: bool,
    pub glider: bool,
    /// Ticks left during which spring pads ignore this walker.
    pub spring_cooldown: u8,
    /// Nuke countdown in ticks, when lit.
    pub fuse: Option<u16>,
}

impl Walker {
    pub fn new(x: i32, y: i32, dir: i32) -> Self {
        Self {
            x,
            y,
            dir,
            state: State::Falling { dist: 0 },
            age: 0,
            climber: false,
            glider: false,
            spring_cooldown: 0,
            fuse: None,
        }
    }

    /// Walkers that still move and can take jobs.
    pub fn is_active(&self) -> bool {
        !matches!(
            self.state,
            State::Splat { .. }
                | State::Vanishing { .. }
                | State::Exploding { .. }
                | State::Exiting { .. }
                | State::Exited
                | State::Dead
                | State::Frozen
                | State::Freezing { .. }
        )
    }

    /// True while the walker can still change the level outcome by moving.
    pub fn is_pending(&self) -> bool {
        !matches!(self.state, State::Exited | State::Dead | State::Frozen | State::Stopping)
    }

    pub fn can_accept(&self, job: Job) -> bool {
        if !self.is_active() || self.state == State::Stopping {
            return false;
        }
        let ground_task = matches!(
            self.state,
            State::Walking
                | State::Digging { .. }
                | State::Tunneling { .. }
                | State::Building { .. }
                | State::OutOfPlanks { .. }
                | State::Shrug { .. }
        );
        match job {
            Job::Climb => !self.climber,
            Job::Glide => !self.glider,
            Job::Dig => ground_task && !matches!(self.state, State::Digging { .. }),
            Job::Tunnel => ground_task && !matches!(self.state, State::Tunneling { .. }),
            Job::Ramp => ground_task && !matches!(self.state, State::Building { .. }),
            Job::Spring | Job::Stop | Job::Freeze => ground_task,
        }
    }

    pub fn accept(&mut self, job: Job) -> bool {
        if !self.can_accept(job) {
            return false;
        }
        match job {
            Job::Climb => self.climber = true,
            Job::Glide => self.glider = true,
            Job::Dig => self.set(State::Digging { timer: DIG_PERIOD }),
            Job::Tunnel => self.set(State::Tunneling { timer: TUNNEL_PERIOD }),
            Job::Ramp => self.set(State::Building { timer: RAMP_PERIOD, planks: RAMP_PLANKS }),
            Job::Spring => self.set(State::PlacingSpring { timer: SPRING_PLACE_TICKS }),
            Job::Stop => self.set(State::Stopping),
            Job::Freeze => self.set(State::Freezing { timer: FREEZE_TICKS }),
        }
        true
    }

    fn set(&mut self, s: State) {
        self.state = s;
        self.age = 0;
    }

    /// Enters the exit. Returns false when the walker cannot.
    pub fn enter_exit(&mut self) -> bool {
        if !self.is_active() || self.state == State::Stopping {
            return false;
        }
        self.set(State::Exiting { timer: EXIT_TICKS });
        true
    }

    /// True once the walker can no longer be lost or saved.
    pub fn is_out_of_play(&self) -> bool {
        matches!(
            self.state,
            State::Vanishing { .. } | State::Exploding { .. } | State::Exiting { .. } | State::Exited | State::Dead | State::Frozen
        )
    }

    /// Bursts at the end of a nuke countdown.
    pub fn explode(&mut self) -> bool {
        if self.is_out_of_play() || matches!(self.state, State::Splat { .. }) {
            return false;
        }
        self.set(State::Exploding { timer: EXPLODE_TICKS });
        true
    }

    /// Stopper goes back to walking.
    pub fn release(&mut self) -> bool {
        if self.state != State::Stopping {
            return false;
        }
        self.set(State::Walking);
        true
    }

    /// Starts drowning. Returns false when already out of play.
    pub fn drown(&mut self) -> bool {
        if self.is_out_of_play() {
            return false;
        }
        self.set(State::Vanishing { timer: VANISH_TICKS });
        true
    }

    /// Launches the walker off a spring pad.
    pub fn launch(&mut self) {
        self.set(State::Launched { vx: LAUNCH_VX * self.dir, vy4: LAUNCH_VY4, peak: self.y });
        self.spring_cooldown = 10;
    }

    pub fn step(&mut self, t: &mut Terrain, ctx: &Context) -> Option<Event> {
        let before = std::mem::discriminant(&self.state);
        let mut event = None;
        self.spring_cooldown = self.spring_cooldown.saturating_sub(1);
        self.state = match self.state {
            State::Walking => self.walk(t, ctx),
            State::Falling { dist } => self.fall(t, dist),
            State::Gliding => self.glide(t),
            State::Launched { vx, vy4, peak } => self.fly(t, vx, vy4, peak),
            State::Climbing { timer } => self.climb(t, timer),
            State::ClimbOver { timer: 0 } => {
                self.x += self.dir;
                State::Walking
            }
            State::ClimbOver { timer } => State::ClimbOver { timer: timer - 1 },
            State::Digging { timer } => self.dig(t, timer),
            State::Tunneling { timer } => self.tunnel(t, timer, ctx),
            State::Building { timer, planks } => self.build(t, timer, planks),
            State::OutOfPlanks { timer: 0 } => State::Shrug { timer: SHRUG_TICKS },
            State::OutOfPlanks { timer } => State::OutOfPlanks { timer: timer - 1 },
            State::PlacingSpring { timer } => {
                if !grounded(t, self.x, self.y) {
                    State::Falling { dist: 0 }
                } else if timer == 0 {
                    State::Walking
                } else {
                    if SPRING_PLACE_TICKS - timer == SPRING_PLACE_AT {
                        event = Some(Event::PlaceSpring { x: self.x, y: self.y });
                        self.spring_cooldown = 16;
                    }
                    State::PlacingSpring { timer: timer - 1 }
                }
            }
            State::Stopping => {
                if grounded(t, self.x, self.y) { State::Stopping } else { State::Falling { dist: 0 } }
            }
            State::Freezing { timer: 0 } => {
                self.center_in_pit(t);
                let rect = self.crystal_rect();
                t.fill(rect, Material::Crystal);
                event = Some(Event::Crystal { rect });
                State::Frozen
            }
            State::Freezing { timer } => State::Freezing { timer: timer - 1 },
            State::Shrug { timer: 0 } => State::Walking,
            State::Shrug { timer } => {
                if grounded(t, self.x, self.y) { State::Shrug { timer: timer - 1 } } else { State::Falling { dist: 0 } }
            }
            State::Splat { timer: 0 } => State::Dead,
            State::Splat { timer } => State::Splat { timer: timer - 1 },
            State::Vanishing { timer: 0 } | State::Exploding { timer: 0 } => State::Dead,
            State::Exploding { timer } => State::Exploding { timer: timer - 1 },
            State::Vanishing { timer } => State::Vanishing { timer: timer - 1 },
            State::Exiting { timer: 0 } => State::Exited,
            State::Exiting { timer } => State::Exiting { timer: timer - 1 },
            s @ (State::Exited | State::Dead | State::Frozen) => s,
        };
        if std::mem::discriminant(&self.state) == before {
            self.age += 1;
        } else {
            self.age = 0;
        }
        event
    }

    /// A stopper turns walkers that walk toward it. A walker on the stopper's own pixel turns
    /// when it faces the way the stopper faced when it stopped, and walks out otherwise.
    fn blocked_by_stopper(&self, nx: i32, ctx: &Context) -> bool {
        ctx.stoppers.iter().any(|&(i, sx, sy, sdir)| {
            if i == ctx.me || (sy - self.y).abs() >= HEIGHT {
                return false;
            }
            match (sx - self.x).signum() {
                0 => self.dir == sdir,
                side => side == self.dir && (nx - sx).abs() <= STOP_REACH,
            }
        })
    }

    /// In an opening no wider than a crystal block (a pit), moves the freezer to the middle of it,
    /// so its block fills the pit from wall to wall instead of leaving a slit on one side.
    fn center_in_pit(&mut self, t: &Terrain) {
        let y = self.y;
        let mut l = self.x;
        while l > self.x - CRYSTAL_W && !t.solid(l - 1, y) {
            l -= 1;
        }
        let mut r = self.x;
        while r < self.x + CRYSTAL_W && !t.solid(r + 1, y) {
            r += 1;
        }
        let open = r - l + 1;
        if t.solid(l - 1, y) && t.solid(r + 1, y) && open < CRYSTAL_W {
            // crystal_rect spans x - W/2 ..= x + W/2 - 1: center that span on the opening
            self.x = (l + r + 1) / 2;
        }
    }

    /// The block a freezer becomes.
    pub fn crystal_rect(&self) -> Rect {
        Rect::new(self.x - CRYSTAL_W / 2, self.y - CRYSTAL_H + 1, CRYSTAL_W, CRYSTAL_H)
    }

    /// Moves a walker whose feet are inside a new crystal block `r` onto its top, or out to the
    /// nearest side when the top has no head room. Walkers on the ground drop their task.
    pub fn lift_out_of(&mut self, t: &Terrain, r: Rect) {
        let clear = |x: i32, y: i32| (y - HEIGHT + 1..=y).all(|yy| !t.solid(x, yy));
        let top = r.y - 1;
        let (left, right) = (r.x - 1, r.x + r.w);
        let near_left = self.x - left <= right - self.x;
        let sides = if near_left { [left, right] } else { [right, left] };
        let (x, y) = if clear(self.x, top) {
            (self.x, top)
        } else if let Some(&sx) = sides.iter().find(|&&sx| clear(sx, self.y)) {
            (sx, self.y)
        } else {
            (self.x, top)
        };
        self.x = x;
        self.y = y;
        if !matches!(
            self.state,
            State::Falling { .. } | State::Gliding | State::Launched { .. } | State::Stopping | State::Splat { .. }
        ) {
            self.set(State::Walking);
        }
    }

    fn walk(&mut self, t: &Terrain, ctx: &Context) -> State {
        let nx = self.x + self.dir;
        if self.blocked_by_stopper(nx, ctx) {
            self.dir = -self.dir;
            return State::Walking;
        }
        if t.solid(nx, self.y) {
            match (1..=STEP_UP).find(|&up| !t.solid(nx, self.y - up)) {
                Some(up) => {
                    self.x = nx;
                    self.y -= up;
                }
                // the level sides are walls without a top: climbers turn there too
                None if self.climber && nx >= 0 && nx < t.width => return State::Climbing { timer: CLIMB_PERIOD },
                None => {
                    self.dir = -self.dir;
                    return State::Walking;
                }
            }
        } else {
            self.x = nx;
        }
        self.settle(t)
    }

    /// Follows small drops after a horizontal move.
    fn settle(&mut self, t: &Terrain) -> State {
        if grounded(t, self.x, self.y) {
            return State::Walking;
        }
        match (1..=STEP_DOWN).find(|&d| grounded(t, self.x, self.y + d)) {
            Some(d) => {
                self.y += d;
                State::Walking
            }
            None => State::Falling { dist: 0 },
        }
    }

    fn land(&self, dist: i32) -> State {
        if dist > SAFE_FALL { State::Splat { timer: SPLAT_TICKS } } else { State::Walking }
    }

    fn fall(&mut self, t: &Terrain, mut dist: i32) -> State {
        for _ in 0..FALL_SPEED {
            if grounded(t, self.x, self.y) {
                return self.land(dist);
            }
            self.y += 1;
            dist += 1;
        }
        if self.y > t.height + HEIGHT {
            return State::Dead;
        }
        if self.glider && dist > GLIDE_OPEN {
            return State::Gliding;
        }
        State::Falling { dist }
    }

    fn glide(&mut self, t: &Terrain) -> State {
        if grounded(t, self.x, self.y) {
            return State::Walking;
        }
        // drift forward half a pixel per tick
        if self.age % 2 == 1 {
            let nx = self.x + self.dir;
            if t.solid(nx, self.y) || t.solid(nx, self.y - HEIGHT + 1) {
                self.dir = -self.dir;
            } else {
                self.x = nx;
            }
        }
        self.y += 1;
        if self.y > t.height + HEIGHT {
            return State::Dead;
        }
        State::Gliding
    }

    fn fly(&mut self, t: &Terrain, mut vx: i32, vy4: i32, mut peak: i32) -> State {
        for _ in 0..vx.abs() {
            let nx = self.x + vx.signum();
            if t.solid(nx, self.y) || t.solid(nx, self.y - HEIGHT + 1) {
                vx = 0;
                break;
            }
            self.x = nx;
        }
        let dy = vy4 / 4;
        let mut vy4 = vy4 + GRAVITY4;
        for _ in 0..dy.abs() {
            if dy < 0 {
                if t.solid(self.x, self.y - HEIGHT) {
                    vy4 = 0;
                    break;
                }
                self.y -= 1;
            } else {
                if grounded(t, self.x, self.y) {
                    return self.land(self.y - peak);
                }
                self.y += 1;
            }
        }
        peak = peak.min(self.y);
        if vy4 > 0 && grounded(t, self.x, self.y) {
            return self.land(self.y - peak);
        }
        if self.y > t.height + HEIGHT {
            return State::Dead;
        }
        if self.glider && vy4 > 0 && self.y - peak > GLIDE_OPEN {
            return State::Gliding;
        }
        State::Launched { vx, vy4, peak }
    }

    fn climb(&mut self, t: &Terrain, timer: u8) -> State {
        if timer > 0 {
            return State::Climbing { timer: timer - 1 };
        }
        if t.solid(self.x, self.y - HEIGHT) {
            self.dir = -self.dir;
            return State::Falling { dist: 0 };
        }
        self.y -= 1;
        if !t.solid(self.x + self.dir, self.y) {
            return State::ClimbOver { timer: CLIMB_OVER_TICKS };
        }
        State::Climbing { timer: CLIMB_PERIOD }
    }

    fn dig(&mut self, t: &mut Terrain, timer: u8) -> State {
        if !grounded(t, self.x, self.y) {
            return State::Falling { dist: 0 };
        }
        if timer > 0 {
            return State::Digging { timer: timer - 1 };
        }
        if !self.ground_below(t).diggable() {
            return State::Shrug { timer: SHRUG_TICKS };
        }
        t.dig_row(self.x - DIG_REACH, self.x + DIG_REACH, self.y + 1);
        self.y += 1;
        State::Digging { timer: DIG_PERIOD }
    }

    /// True when the job would do something here and not give up at once: soil under a digger,
    /// soil ahead of a tunneler with no rock right in front, head room ahead of a ramp builder.
    pub fn job_useful(&self, t: &Terrain, job: Job) -> bool {
        match job {
            Job::Dig => grounded(t, self.x, self.y) && self.ground_below(t).diggable(),
            Job::Tunnel => self.dirt_ahead(t, TUNNEL_LOOKAHEAD) && !self.rock_in_front(t),
            Job::Ramp => self.ramp_head_room(t),
            _ => true,
        }
    }

    /// True when the column right in front of the body holds something solid that cannot be dug.
    fn rock_in_front(&self, t: &Terrain) -> bool {
        let front = self.x + self.dir;
        (self.y - HEIGHT + 1..=self.y).any(|y| !t.get(front, y).diggable() && t.solid(front, y))
    }

    /// True when a ramp builder here has room to lay its next plank and step up onto it.
    fn ramp_head_room(&self, t: &Terrain) -> bool {
        let nx = self.x + 2 * self.dir;
        (self.y - HEIGHT..self.y).all(|y| !t.solid(nx, y) && !t.solid(self.x + self.dir, y))
    }

    /// Material the walker stands on. Over a one pixel gap, the left side.
    fn ground_below(&self, t: &Terrain) -> Material {
        match t.get(self.x, self.y + 1) {
            Material::Air => t.get(self.x - 1, self.y + 1),
            m => m,
        }
    }

    fn dirt_ahead(&self, t: &Terrain, reach: i32) -> bool {
        let body = self.y - HEIGHT + 1..=self.y;
        (1..=reach).any(|d| body.clone().any(|y| t.get(self.x + self.dir * d, y).diggable()))
    }

    fn tunnel(&mut self, t: &mut Terrain, timer: u8, ctx: &Context) -> State {
        if !grounded(t, self.x, self.y) {
            return State::Falling { dist: 0 };
        }
        if timer > 0 {
            return State::Tunneling { timer: timer - 1 };
        }
        if self.rock_in_front(t) {
            return State::Shrug { timer: SHRUG_TICKS };
        }
        let body = self.y - HEIGHT + 1..=self.y;
        let front = self.x + self.dir;
        if !self.dirt_ahead(t, TUNNEL_REACH + 1) {
            // walk on toward soil that is close, then start drilling
            if self.dirt_ahead(t, TUNNEL_LOOKAHEAD) {
                return match self.walk(t, ctx) {
                    State::Walking => State::Tunneling { timer: 0 },
                    other => other,
                };
            }
            return State::Walking;
        }
        let (a, b) = if self.dir > 0 { (self.x + 1, self.x + TUNNEL_REACH) } else { (self.x - TUNNEL_REACH, self.x - 1) };
        for y in body {
            t.dig_row(a, b, y);
        }
        self.x = front;
        State::Tunneling { timer: TUNNEL_PERIOD }
    }

    fn build(&mut self, t: &mut Terrain, timer: u8, planks: u8) -> State {
        if !grounded(t, self.x, self.y) {
            return State::Falling { dist: 0 };
        }
        if timer > 0 {
            return State::Building { timer: timer - 1, planks };
        }
        if planks == 0 {
            return State::OutOfPlanks { timer: SHRUG_TICKS };
        }
        // plank on the feet row, reaching forward; then step up onto it
        let (a, b) = if self.dir > 0 { (self.x, self.x + PLANK_LEN - 1) } else { (self.x - PLANK_LEN + 1, self.x) };
        let nx = self.x + 2 * self.dir;
        if !self.ramp_head_room(t) {
            self.dir = -self.dir;
            return State::Shrug { timer: SHRUG_TICKS };
        }
        t.place_row(a, b, self.y, Material::Plank);
        self.x = nx;
        self.y -= 1;
        State::Building { timer: RAMP_PERIOD, planks: planks - 1 }
    }
}
