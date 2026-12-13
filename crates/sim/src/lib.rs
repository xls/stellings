//! Deterministic simulation. Integer math only, fixed tick, no platform or GPU code.

pub mod level;
pub mod solution;
pub mod terrain;
pub mod walker;

pub use level::Level;
pub use terrain::{Material, Rect, Terrain};
pub use walker::{Job, State, Walker};

use walker::{Context, Event};

/// Simulation ticks per second.
pub const TICK_RATE: u32 = 30;
/// Half width of a spring pad's trigger zone.
pub const SPRING_REACH: i32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Running,
    Won,
    Lost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spring {
    pub x: i32,
    pub y: i32,
    /// Tick of the last launch, for the bounce animation.
    pub last_launch: Option<u64>,
}

#[derive(Clone)]
pub struct World {
    pub tick: u64,
    pub terrain: Terrain,
    pub walkers: Vec<Walker>,
    pub springs: Vec<Spring>,
    pub level: Level,
    pub spawned: u32,
    pub saved: u32,
    pub lost: u32,
    /// Remaining uses per job, indexed by `Job as usize`.
    pub job_stock: [u32; Job::COUNT],
    stoppers: Vec<(usize, i32, i32, i32)>,
    /// Set by `nuke`: no more walkers come out.
    pub nuked: bool,
    /// Set by `finish`: the player ended the level after meeting the quota.
    pub finished: bool,
}

impl World {
    pub fn new(level: Level) -> Self {
        let terrain = level.build_terrain();
        let job_stock = level.job_stock;
        Self {
            tick: 0,
            terrain,
            walkers: Vec::new(),
            springs: Vec::new(),
            finished: false,
            level,
            spawned: 0,
            saved: 0,
            lost: 0,
            job_stock,
            stoppers: Vec::new(),
            nuked: false,
        }
    }

    /// Lights a 10 second fuse on every walker still out and stops new arrivals.
    pub fn nuke(&mut self) {
        if self.nuked {
            return;
        }
        self.nuked = true;
        for w in &mut self.walkers {
            if !w.is_out_of_play() {
                w.fuse = Some(walker::NUKE_TICKS);
            }
        }
    }

    /// Releases a stopper at `index`. Free of charge.
    pub fn release(&mut self, index: usize) -> bool {
        self.walkers.get_mut(index).is_some_and(|w| w.release())
    }

    pub fn step(&mut self) {
        let lv = &self.level;
        if !self.nuked && self.spawned < lv.walker_count && self.tick % lv.spawn_interval.max(1) as u64 == 0 {
            self.walkers.push(Walker::new(lv.spawn.0, lv.spawn.1, lv.spawn_dir));
            self.spawned += 1;
        }

        self.stoppers.clear();
        self.stoppers.extend(
            self.walkers.iter().enumerate().filter(|(_, w)| w.state == State::Stopping).map(|(i, w)| (i, w.x, w.y, w.dir)),
        );

        let exit = self.level.exit;
        for i in 0..self.walkers.len() {
            let ctx = Context { stoppers: &self.stoppers, me: i };
            let w = &mut self.walkers[i];
            let before = w.state;
            let event = w.step(&mut self.terrain, &ctx);
            if let Some(f) = w.fuse {
                if w.is_out_of_play() {
                    w.fuse = None;
                } else if f == 0 {
                    w.fuse = None;
                    w.explode();
                } else {
                    w.fuse = Some(f - 1);
                }
            }
            // only walkers on their feet go home: a walker falling or flying through the gate is not saved,
            // and a fall too long to survive is not forgiven by the gate
            if exit.contains(w.x, w.y) && w.state == State::Walking {
                w.enter_exit();
            } else if self.level.water.iter().any(|r| r.contains(w.x, w.y)) {
                w.drown();
            }
            if w.state == State::Walking && w.spring_cooldown == 0 {
                if let Some(s) = self.springs.iter_mut().find(|s| s.y == w.y && (s.x - w.x).abs() <= SPRING_REACH) {
                    s.last_launch = Some(self.tick);
                    w.launch();
                }
            }
            if before != w.state {
                match w.state {
                    State::Exited => self.saved += 1,
                    State::Dead => self.lost += 1,
                    _ => {}
                }
            }
            match event {
                Some(Event::PlaceSpring { x, y }) => self.springs.push(Spring { x, y, last_launch: None }),
                Some(Event::Crystal { rect }) => self.lift_out_of_crystal(i, rect),
                None => {}
            }
        }
        // springs fall away when the ground under them is removed
        let t = &self.terrain;
        self.springs.retain(|s| walker::grounded(t, s.x, s.y));
        self.tick += 1;
    }

    /// Lifts every other walker whose feet are inside a new crystal block out of it, in index order.
    fn lift_out_of_crystal(&mut self, freezer: usize, rect: Rect) {
        for (j, w) in self.walkers.iter_mut().enumerate() {
            if j != freezer && !w.is_out_of_play() && rect.contains(w.x, w.y) {
                w.lift_out_of(&self.terrain, rect);
            }
        }
    }

    /// Lost once the quota is out of reach. Won when the player finishes, or when the quota is met and
    /// nobody but stoppers is left moving. Below the quota the level keeps running while standing
    /// stoppers could still be released and make up the difference.
    pub fn outcome(&self) -> Outcome {
        let quota = self.level.quota;
        if self.max_possible() < quota {
            return Outcome::Lost;
        }
        if self.finished {
            return if self.saved >= quota { Outcome::Won } else { Outcome::Lost };
        }
        let all_out = self.nuked || self.spawned == self.level.walker_count;
        let moving = self.walkers.iter().any(|w| w.is_pending() || matches!(w.state, State::Exiting { .. }));
        if all_out && !moving && self.saved >= quota { Outcome::Won } else { Outcome::Running }
    }

    /// The most walkers that could still be saved: saved, coming, and every walker still in play.
    pub fn max_possible(&self) -> u32 {
        let coming = if self.nuked { 0 } else { self.level.walker_count - self.spawned };
        let in_play = self
            .walkers
            .iter()
            .filter(|w| (w.is_pending() || w.state == State::Stopping) && w.fuse.is_none() || matches!(w.state, State::Exiting { .. }))
            .count() as u32;
        self.saved + coming + in_play
    }

    /// True when the quota is met and the player may end the level early.
    pub fn can_finish(&self) -> bool {
        self.saved >= self.level.quota && !self.finished
    }

    /// Ends the level now. Only allowed once the quota is met.
    pub fn finish(&mut self) -> bool {
        if !self.can_finish() {
            return false;
        }
        self.finished = true;
        true
    }

    /// True when `job` can be given to walker `index` and would do something useful there.
    pub fn can_assign(&self, index: usize, job: Job) -> bool {
        self.job_stock[job as usize] > 0
            && self.walkers.get(index).is_some_and(|w| w.can_accept(job) && w.job_useful(&self.terrain, job))
    }

    /// Walkers still out in the level.
    pub fn out_count(&self) -> u32 {
        self.walkers.iter().filter(|w| w.is_pending() || w.state == State::Stopping).count() as u32
    }

    /// Give `job` to the walker at `index`. Returns true when the job was taken.
    pub fn assign(&mut self, index: usize, job: Job) -> bool {
        if !self.can_assign(index, job) {
            return false;
        }
        let Some(w) = self.walkers.get_mut(index) else { return false };
        if !w.accept(job) {
            return false;
        }
        self.job_stock[job as usize] -= 1;
        true
    }

    /// Index of the active walker closest to world point (x, y), within `radius` pixels.
    pub fn pick(&self, x: i32, y: i32, radius: i32) -> Option<usize> {
        self.walkers
            .iter()
            .enumerate()
            .filter(|(_, w)| w.is_active())
            .map(|(i, w)| {
                let dx = w.x - x;
                let dy = (w.y - walker::HEIGHT / 2) - y;
                (i, dx * dx + dy * dy)
            })
            .filter(|&(_, d)| d <= radius * radius)
            .min_by_key(|&(_, d)| d)
            .map(|(i, _)| i)
    }
}
