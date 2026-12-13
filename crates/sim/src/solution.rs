//! Replays a level's intended solution headless, to prove the level can be won.

use crate::level::{Level, Step};
use crate::{Outcome, State, Walker, World};

/// Ticks the level tests and tools give a replay: eight minutes.
pub const MAX_TICKS: u64 = 30 * 60 * 8;
/// Highest a walker may go above the top of the level.
pub const CEILING: i32 = -20;
/// Distance each job step is moved left and right by the tolerance check.
pub const SHIFT: i32 = 4;

#[derive(Debug)]
pub struct Report {
    pub outcome: Outcome,
    pub saved: u32,
    pub quota: u32,
    pub total: u32,
    pub ticks: u64,
    /// Steps that fired, with the tick they fired on.
    pub fired: Vec<(usize, u64)>,
    /// Positions where walkers were lost.
    pub losses: Vec<(i32, i32)>,
    /// True when the bomb was used. The runner never uses it.
    pub nuked: bool,
    /// True when the runner ended the level with Finish.
    pub finished: bool,
    /// First walker seen outside the level sides or above `CEILING`: index, x, y, tick.
    pub escape: Option<(usize, i32, i32, u64)>,
}

/// Tries to carry out one solution step this tick. Returns true when it fired.
pub fn fire(world: &mut World, step: &Step) -> bool {
    if step.after.is_some_and(|a| world.tick < a) {
        return false;
    }
    let near = |w: &Walker| {
        (w.x - step.x).abs() <= step.tol && (w.y - step.y).abs() <= step.tol && step.dir.is_none_or(|d| d == w.dir)
    };
    if step.release {
        let hit = world.walkers.iter().position(|w| near(w) && w.state == State::Stopping);
        hit.is_some_and(|i| world.release(i))
    } else if let Some(job) = step.job {
        let hit = world.walkers.iter().position(|w| near(w) && w.can_accept(job));
        hit.is_some_and(|i| world.assign(i, job))
    } else {
        true
    }
}

/// Runs the level with its solution for at most `max_ticks`.
pub fn run(level: &Level, max_ticks: u64) -> Report {
    run_world(level, max_ticks).0
}

/// Like `run`, and also returns the final world for inspection.
pub fn run_world(level: &Level, max_ticks: u64) -> (Report, World) {
    let mut world = World::new(level.clone());
    let mut next = 0;
    let mut fired = Vec::new();
    let mut lost_seen = vec![false; level.walker_count as usize];
    let mut losses = Vec::new();
    let mut escape = None;
    let mut last_save = (0, 0);
    while world.tick < max_ticks && world.outcome() == Outcome::Running {
        if level.solution.get(next).is_some_and(|step| fire(&mut world, step)) {
            fired.push((next, world.tick));
            next += 1;
        }
        // like a player: once every step is done, everyone who can is home and the quota is met, press Finish
        if next >= level.solution.len() && world.can_finish() && world.spawned == level.walker_count {
            let still_coming = world.walkers.iter().any(|w| matches!(w.state, State::Exiting { .. }));
            if !still_coming && world.tick % 30 == 0 && finish_ready(&world, last_save.1) {
                world.finish();
            }
        }
        world.step();
        if world.saved != last_save.0 {
            last_save = (world.saved, world.tick);
        }
        for (i, w) in world.walkers.iter().enumerate() {
            if escape.is_none() && (w.x < 0 || w.x >= level.width || w.y < CEILING) {
                escape = Some((i, w.x, w.y, world.tick));
            }
            if !lost_seen[i]
                && matches!(w.state, State::Splat { .. } | State::Vanishing { .. } | State::Exploding { .. } | State::Dead)
            {
                lost_seen[i] = true;
                losses.push((w.x, w.y));
            }
        }
    }
    let report = Report {
        outcome: world.outcome(),
        saved: world.saved,
        quota: level.quota,
        total: level.walker_count,
        ticks: world.tick,
        fired,
        losses,
        nuked: world.nuked,
        finished: world.finished,
        escape,
    };
    (report, world)
}

/// True when the runner thinks nobody else is coming home: 20 seconds have passed since the last spawn
/// and since the last walker reached the gate.
fn finish_ready(world: &World, last_save_tick: u64) -> bool {
    let last_spawn = world.level.walker_count as u64 * world.level.spawn_interval.max(1) as u64;
    world.tick > last_spawn + 30 * 20 && world.tick > last_save_tick + 30 * 20
}

/// The solution without job step `k`. When `k` is a stopper, the next release goes too.
pub fn without_step(level: &Level, k: usize) -> Level {
    let mut less = level.clone();
    let removed = less.solution.remove(k);
    if removed.job == Some(crate::Job::Stop) {
        if let Some(r) = less.solution[k..].iter().position(|s| s.release) {
            less.solution.remove(k + r);
        }
    }
    less
}

/// Result of every automatic check on one level.
#[derive(Debug)]
pub struct Audit {
    /// The replay of the stored solution.
    pub report: Report,
    /// Outcome, saved count and ticks played with no input at all.
    pub idle: (Outcome, u32, u64),
    /// Each failed check, in words. Empty when the level passes.
    pub problems: Vec<String>,
}

/// Runs a level through every check the level tests make:
/// the solution wins without the bomb, every step fires, no walker leaves the level,
/// the level is not won with no input, and every job step still wins when moved `SHIFT` pixels
/// either way (unless marked exact).
pub fn audit(level: &Level) -> Audit {
    let report = run(level, MAX_TICKS);
    let mut problems = Vec::new();
    if report.outcome != Outcome::Won {
        problems.push(format!("solution {:?}, saved {}/{}", report.outcome, report.saved, report.quota));
    }
    if report.fired.len() != level.solution.len() {
        problems.push(format!("only {}/{} steps fired", report.fired.len(), level.solution.len()));
    }
    if report.nuked {
        problems.push("solution used the bomb".into());
    }
    if report.finished && report.saved < report.quota {
        problems.push("level finished below quota".into());
    }
    if let Some((i, x, y, t)) = report.escape {
        problems.push(format!("walker {i} left the level at ({x}, {y}) tick {t}"));
    }
    let idle_level = Level { solution: Vec::new(), ..level.clone() };
    let idle = run(&idle_level, MAX_TICKS);
    if idle.outcome == Outcome::Won {
        problems.push(format!("won with no input, saved {}/{}", idle.saved, idle.quota));
    }
    if let Some((i, x, y, t)) = idle.escape {
        problems.push(format!("with no input, walker {i} left the level at ({x}, {y}) tick {t}"));
    }
    for (k, step) in level.solution.iter().enumerate() {
        if step.release || step.job.is_none() || step.exact {
            continue;
        }
        for dx in [-SHIFT, SHIFT] {
            let mut moved = level.clone();
            moved.solution[k].x += dx;
            let r = run(&moved, MAX_TICKS);
            if let Some((i, x, y, t)) = r.escape {
                problems.push(format!("step {k} moved {dx:+}: walker {i} left the level at ({x}, {y}) tick {t}"));
            }
            if r.outcome != Outcome::Won || r.fired.len() != level.solution.len() {
                problems.push(format!(
                    "step {k} moved {dx:+}: {:?} saved {}/{} fired {}/{}",
                    r.outcome,
                    r.saved,
                    r.quota,
                    r.fired.len(),
                    level.solution.len()
                ));
            }
        }
    }
    Audit { report, idle: (idle.outcome, idle.saved, idle.ticks), problems }
}
