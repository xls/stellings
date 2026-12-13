//! Replays a level's intended solution headless, to prove the level can be won.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::level::{Level, Step};
use crate::{Job, Outcome, State, Walker, World};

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

/// Runs a level through every check the level tests make, except the single job search:
/// the solution wins without the bomb, every step fires, no walker leaves the level,
/// the level is not won with no input, no step can be left out (unless marked spare), and every
/// job step still wins when moved `SHIFT` pixels either way (unless marked exact).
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
    for k in 0..level.solution.len() {
        if level.solution[k].spare {
            continue;
        }
        // meeting the quota is enough: a player would press Finish even with a step left over
        let r = run(&without_step(level, k), MAX_TICKS);
        if r.saved >= r.quota {
            let what = level.solution[k].job.map_or("release", |j| j.key());
            problems.push(format!("won without step {k} ({what}), saved {}/{}", r.saved, r.quota));
        }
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

/// Where the single job search tries its assignments.
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    /// Ticks between assignment times.
    pub every: u64,
    /// Assignment times run from tick 0 to the last spawn plus this many ticks.
    pub after_spawns: u64,
    /// Ticks between release times tried after each Stopper, and the longest wait tried.
    pub release_every: u64,
    pub release_span: u64,
}

/// The grid the level tests use: every 10 ticks until 30 seconds after the last spawn, and for a
/// Stopper, no release or a release every second for 40 seconds.
pub const FULL_GRID: Grid = Grid { every: 10, after_spawns: 30 * 30, release_every: 30, release_span: 30 * 40 };

/// One assignment that wins a level on its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SingleWin {
    pub job: Job,
    pub walker: usize,
    pub tick: u64,
    /// Feet position when the job was given.
    pub at: (i32, i32),
    /// Tick the stopper was released, if it was.
    pub release: Option<u64>,
    pub saved: u32,
}

/// Plays a world on with no more input until the quota is met (true: the player can press Finish),
/// the level is over, the walkers repeat a state they were in before, or `max_ticks` is reached.
pub fn plays_to_quota(world: &mut World, max_ticks: u64) -> bool {
    let quota = world.level.quota;
    let mut seen: HashMap<u64, u64> = HashMap::new();
    world.terrain.take_dirty();
    while world.tick < max_ticks {
        if world.saved >= quota {
            return true;
        }
        if world.outcome() != Outcome::Running {
            return false;
        }
        world.step();
        // once everyone is out, the world only depends on its state: a repeat means nothing new will happen
        if world.nuked || world.spawned == world.level.walker_count {
            if world.terrain.take_dirty().is_some() {
                seen.clear();
            }
            if seen.insert(state_hash(world), world.tick).is_some() {
                return world.saved >= quota;
            }
        }
    }
    world.saved >= quota
}

/// Hash of everything that decides how a world with no input goes on, apart from the terrain.
fn state_hash(world: &World) -> u64 {
    let mut h = DefaultHasher::new();
    (world.saved, world.lost, world.spawned, world.nuked).hash(&mut h);
    for w in &world.walkers {
        (w.x, w.y, w.dir, w.state, w.climber, w.glider, w.spring_cooldown, w.fuse).hash(&mut h);
        if w.state == State::Gliding {
            (w.age & 1).hash(&mut h);
        }
    }
    for s in &world.springs {
        (s.x, s.y).hash(&mut h);
    }
    h.finish()
}

/// Tries every stocked job on every walker at every grid time, one assignment per play, and
/// returns the ones that meet the quota (at most `limit`). A Stopper is also tried with every
/// release time on the grid. Only grid times with `(tick / every) % parts == part` are tried, so
/// callers can split the work across threads.
pub fn single_job_wins(level: &Level, grid: Grid, part: u64, parts: u64, limit: usize) -> Vec<SingleWin> {
    let level = Level { solution: Vec::new(), ..level.clone() };
    let last_spawn = level.walker_count.saturating_sub(1) as u64 * level.spawn_interval.max(1) as u64;
    let end = last_spawn + grid.after_spawns;
    let jobs: Vec<Job> = Job::ALL.iter().copied().filter(|j| level.job_stock[*j as usize] > 0).collect();
    let mut wins = Vec::new();
    let mut base = World::new(level.clone());
    while base.tick <= end && base.outcome() == Outcome::Running && wins.len() < limit {
        let tick = base.tick;
        if tick % grid.every == 0 && (tick / grid.every) % parts.max(1) == part {
            for i in 0..base.walkers.len() {
                for &job in &jobs {
                    if wins.len() >= limit || !base.can_assign(i, job) {
                        continue;
                    }
                    let mut w = base.clone();
                    w.assign(i, job);
                    let at = (base.walkers[i].x, base.walkers[i].y);
                    let win = |release, saved| SingleWin { job, walker: i, tick, at, release, saved };
                    if job == Job::Stop {
                        // never released, then released at each grid time while it still stands
                        let mut held = w.clone();
                        if plays_to_quota(&mut held, MAX_TICKS) {
                            wins.push(win(None, held.saved));
                            continue;
                        }
                        let mut d = 0;
                        while d < grid.release_span && w.outcome() == Outcome::Running && w.saved < level.quota {
                            for _ in 0..grid.release_every {
                                w.step();
                            }
                            d += grid.release_every;
                            if w.walkers[i].state != State::Stopping {
                                break;
                            }
                            let mut r = w.clone();
                            r.release(i);
                            if plays_to_quota(&mut r, MAX_TICKS) {
                                wins.push(win(Some(tick + d), r.saved));
                                break;
                            }
                        }
                    } else if plays_to_quota(&mut w, MAX_TICKS) {
                        wins.push(win(None, w.saved));
                    }
                }
            }
        }
        base.step();
    }
    wins
}

/// Runs `single_job_wins` on every level at once, split across `threads` threads. Returns the wins
/// of each level (at most `limit` per part) and the CPU seconds each level took.
pub fn single_job_wins_all(levels: &[Level], grid: Grid, threads: usize, limit: usize) -> Vec<(Vec<SingleWin>, f64)> {
    use std::sync::Mutex;
    let parts = threads.max(1) as u64;
    let work: Vec<(usize, u64)> = (0..levels.len()).flat_map(|l| (0..parts).map(move |p| (l, p))).collect();
    let next = Mutex::new(0usize);
    let out = Mutex::new(vec![(Vec::new(), 0.0); levels.len()]);
    std::thread::scope(|s| {
        for _ in 0..parts {
            s.spawn(|| {
                loop {
                    let k = {
                        let mut n = next.lock().unwrap();
                        *n += 1;
                        *n - 1
                    };
                    let Some(&(l, p)) = work.get(k) else { break };
                    let t = std::time::Instant::now();
                    let w = single_job_wins(&levels[l], grid, p, parts, limit);
                    let mut o = out.lock().unwrap();
                    o[l].0.extend(w);
                    o[l].1 += t.elapsed().as_secs_f64();
                }
            });
        }
    });
    let mut out = out.into_inner().unwrap();
    for (w, _) in &mut out {
        w.sort_by_key(|w| (w.tick, w.walker));
    }
    out
}
