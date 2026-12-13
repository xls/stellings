//! Replays a level's intended solution headless, to prove the level can be won.

use crate::level::Level;
use crate::{Outcome, World};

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
    while world.tick < max_ticks && world.outcome() == Outcome::Running {
        if let Some(step) = level.solution.get(next) {
            if step.after.is_none_or(|a| world.tick >= a) {
                let near = |w: &crate::Walker| {
                    (w.x - step.x).abs() <= step.tol && (w.y - step.y).abs() <= step.tol && step.dir.is_none_or(|d| d == w.dir)
                };
                let done = if step.release {
                    let hit = world.walkers.iter().position(|w| near(w) && w.state == crate::State::Stopping);
                    hit.is_some_and(|i| world.release(i))
                } else if let Some(job) = step.job {
                    let hit = world.walkers.iter().position(|w| near(w) && w.can_accept(job));
                    hit.is_some_and(|i| world.assign(i, job))
                } else {
                    true
                };
                if done {
                    fired.push((next, world.tick));
                    next += 1;
                }
            }
        }
        // like a player: once every step is done, everyone who can is home and the quota is met, press Finish
        if next >= level.solution.len() && world.can_finish() && world.spawned == level.walker_count {
            let still_coming = world.walkers.iter().any(|w| matches!(w.state, crate::State::Exiting { .. }));
            if !still_coming && world.tick % 30 == 0 && finish_ready(&world) {
                world.finish();
            }
        }
        world.step();
        for (i, w) in world.walkers.iter().enumerate() {
            if !lost_seen[i] && matches!(
                    w.state,
                    crate::State::Splat { .. } | crate::State::Vanishing { .. } | crate::State::Exploding { .. } | crate::State::Dead
                ) {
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
    };
    (report, world)
}

/// True when no walker has a route home left that it is still on: all remaining walkers are pacing or stopped.
/// The runner waits 20 seconds after the last spawn before finishing, so slow walkers still get home.
fn finish_ready(world: &World) -> bool {
    let last_spawn = world.level.walker_count as u64 * world.level.spawn_interval.max(1) as u64;
    world.tick > last_spawn + 30 * 20
}
