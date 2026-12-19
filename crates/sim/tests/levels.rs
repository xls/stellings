//! Checks on every shipped level: the stored solution wins without the bomb, every step fires and
//! is needed, the level is not won with no input or with any one job, each job step has an 8 pixel
//! window, no walker leaves the level, and the level set as a whole teaches and paces the jobs properly.
//!
//! The single job search is slow in debug builds. `cargo test` there runs it on a coarse grid;
//! release builds, or STELLINGS_FULL_SEARCH=1, run the full grid. The ignored test
//! `no_single_job_wins_on_the_full_grid` always runs the full grid:
//! `cargo test --release -p sim --test levels -- --ignored`.

use sim::solution::{self, Audit, Grid};
use sim::{Job, Level, Outcome};

fn levels() -> Vec<(String, String, Level)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/levels");
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    files.retain(|p| p.extension().is_some_and(|x| x == "json"));
    files.sort();
    assert!(!files.is_empty(), "no levels in {}", dir.display());
    files
        .iter()
        .map(|p| {
            let json = std::fs::read_to_string(p).unwrap();
            let level = Level::from_json(&json).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            (p.file_name().unwrap().to_string_lossy().into_owned(), json, level)
        })
        .collect()
}

fn job_steps(level: &Level) -> Vec<Job> {
    level.solution.iter().filter(|s| !s.release).filter_map(|s| s.job).collect()
}

#[test]
fn every_level_passes_the_audit() {
    let all = levels();
    let audits: Vec<(String, Audit)> = std::thread::scope(|s| {
        let handles: Vec<_> = all.iter().map(|(f, _, l)| s.spawn(move || (f.clone(), solution::audit(l)))).collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    // with no input the level must not be over too soon: the player gets time to look around.
    // 15 seconds, and 8 seconds (while the hint shows) in the last group, where time pressure is the point.
    let last = &all.last().unwrap().2.group;
    let mut failed = Vec::new();
    for ((file, a), (_, _, l)) in audits.iter().zip(&all) {
        for p in &a.problems {
            failed.push(format!("{file}: {p}"));
        }
        let min = if &l.group == last || l.group == "Stardust" { 30 * 8 } else { 30 * 15 };
        if a.idle.2 < min {
            failed.push(format!("{file}: with no input the level is over after {} ticks", a.idle.2));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn level_files_are_ascii() {
    for (file, json, _) in levels() {
        assert!(json.is_ascii(), "{file} is not ASCII");
    }
}

#[test]
fn levels_come_in_named_groups_in_order() {
    let all = levels();
    let mut groups: Vec<&str> = Vec::new();
    for (file, _, l) in &all {
        assert!(!l.group.is_empty(), "{file} has no group");
        if groups.last() != Some(&l.group.as_str()) {
            assert!(!groups.contains(&l.group.as_str()), "{file}: group {} is split", l.group);
            groups.push(&l.group);
        }
    }
    assert_eq!(groups.len(), 8, "{groups:?}");
    for name in groups {
        assert_eq!(all.iter().filter(|(_, _, l)| l.group == name).count(), 15, "{name}");
    }
    let names: std::collections::HashSet<_> = all.iter().map(|(_, _, l)| &l.name).collect();
    assert_eq!(names.len(), 120, "save records need unique level names");
}

#[test]
fn first_group_gives_time_before_the_first_decision() {
    let all = levels();
    let first = &all[0].2.group;
    for (file, _, l) in all.iter().filter(|(_, _, l)| &l.group == first) {
        let r = solution::run(l, solution::MAX_TICKS);
        let t = r.fired.first().map_or(0, |f| f.1);
        assert!(t >= 30 * 8, "{file}: first step fires at tick {t}, before 8 seconds");
    }
}

#[test]
fn hints_only_name_jobs_and_materials_the_level_has() {
    let words = [
        ("dig", Job::Dig),
        ("stop", Job::Stop),
        ("ramp", Job::Ramp),
        ("plank", Job::Ramp),
        ("tunnel", Job::Tunnel),
        ("drill", Job::Tunnel),
        ("spring", Job::Spring),
        ("glid", Job::Glide),
        ("cape", Job::Glide),
        ("climb", Job::Climb),
        ("freez", Job::Freeze),
    ];
    for (file, _, l) in levels() {
        let hint = l.hint.to_lowercase();
        assert!(!hint.is_empty(), "{file} has no hint");
        for (w, job) in words {
            if hint.contains(w) {
                assert!(l.job_stock[job as usize] > 0, "{file}: hint names {w} but the level has none");
            }
        }
        if hint.contains("crystal") {
            let has = l.job_stock[Job::Freeze as usize] > 0
                || l.shapes.iter().any(|s| s.material == sim::Material::Crystal);
            assert!(has, "{file}: hint names crystal but the level has none");
        }
        if hint.contains("rock") {
            assert!(l.shapes.iter().any(|s| s.material == sim::Material::Rock), "{file}: hint names rock");
        }
        if hint.contains("water") {
            assert!(!l.water.is_empty(), "{file}: hint names water");
        }
    }
}

#[test]
fn every_stocked_job_is_used_somewhere_and_jobs_arrive_in_teaching_order() {
    let order = [Job::Dig, Job::Stop, Job::Ramp, Job::Tunnel, Job::Spring, Job::Glide, Job::Climb, Job::Freeze];
    let mut seen: Vec<Job> = Vec::new();
    for (file, _, l) in levels() {
        for job in job_steps(&l) {
            if !seen.contains(&job) {
                assert_eq!(Some(&job), order.get(seen.len()), "{file} introduces {job:?} out of order");
                seen.push(job);
            }
        }
        for job in Job::ALL {
            if l.job_stock[job as usize] > 0 {
                assert!(seen.contains(&job), "{file} stocks {job:?} before it is taught");
            }
        }
    }
    assert_eq!(seen.len(), Job::COUNT);
}

#[test]
fn traits_are_scarce_after_they_are_taught() {
    // the first two levels that stock a trait (its intro and its first combination) may hand out many
    let mut seen = [0u32; Job::COUNT];
    for (file, _, l) in levels() {
        let mut exempt = false;
        for t in [Job::Climb, Job::Glide] {
            if l.job_stock[t as usize] > 0 {
                seen[t as usize] += 1;
                exempt |= seen[t as usize] <= 2;
            }
        }
        let traits = l.job_stock[Job::Climb as usize] + l.job_stock[Job::Glide as usize];
        if !exempt {
            assert!(traits * 3 <= l.walker_count, "{file}: {traits} traits for {} walkers", l.walker_count);
        }
    }
}

#[test]
fn hints_are_one_short_sentence() {
    for (file, _, l) in levels() {
        let h = &l.hint;
        assert!(h.len() <= 90, "{file}: hint is {} characters", h.len());
        assert!(h.ends_with('.'), "{file}: hint must end with a full stop");
        assert!(!h[..h.len() - 1].contains(". ") && !h.contains('!') && !h.contains('?'), "{file}: one sentence only");
        assert!(!h.contains('\''), "{file}: no contractions or quotes");
    }
}

#[test]
fn the_finale_needs_most_of_its_jobs() {
    let all = levels();
    let (file, _, l) = all.last().unwrap();
    let stock: u32 = l.job_stock.iter().sum();
    let steps = job_steps(l);
    let kinds = Job::ALL.iter().filter(|j| steps.contains(j)).count();
    assert!(kinds >= 6, "{file} uses only {kinds} kinds of job");
    assert!(steps.len() as u32 * 4 >= stock * 3, "{file} uses {} of {stock} jobs", steps.len());
    assert!(l.solution.iter().all(|s| !s.spare), "{file}: the finale has no spare steps");
}

#[test]
fn only_the_first_levels_may_be_tutorials() {
    for (i, (file, _, l)) in levels().iter().enumerate() {
        assert!(!l.tutorial || i < 3, "{file} is marked tutorial, which only the first three levels may be");
    }
}

/// Fails with every level that one assignment wins, unless it is a tutorial.
fn check_single_jobs(grid: Grid) {
    let all = levels();
    let lv: Vec<Level> = all.iter().map(|(_, _, l)| l.clone()).collect();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let found = solution::single_job_wins_all(&lv, grid, threads, 1);
    let mut failed = Vec::new();
    for ((file, _, l), (wins, _)) in all.iter().zip(&found) {
        if let Some(w) = wins.first().filter(|_| !l.tutorial) {
            failed.push(format!(
                "{file}: {:?} on walker {} at tick {} ({}, {}), release {:?}, saves {}/{}",
                w.job, w.walker, w.tick, w.at.0, w.at.1, w.release, w.saved, l.quota
            ));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Coarse grid for debug builds: every 100 ticks, and a release every 5 seconds for 30 seconds.
const COARSE_GRID: Grid = Grid { every: 100, after_spawns: 30 * 30, release_every: 150, release_span: 30 * 30 };

#[test]
fn no_single_job_wins() {
    let full = !cfg!(debug_assertions) || std::env::var_os("STELLINGS_FULL_SEARCH").is_some();
    check_single_jobs(if full { solution::FULL_GRID } else { COARSE_GRID });
}

#[test]
#[ignore = "slow in debug builds: run with cargo test --release -p sim --test levels -- --ignored"]
fn no_single_job_wins_on_the_full_grid() {
    check_single_jobs(solution::FULL_GRID);
}

#[test]
fn ramps_have_a_16_pixel_window_where_timing_matters() {
    // the last group, where the crowd is fast, and the level that teaches holding a crowd for a bridge
    let all = levels();
    let last = &all.last().unwrap().2.group;
    let mut failed = Vec::new();
    for (file, _, l) in all.iter().filter(|(_, _, l)| &l.group == last || l.group == "Stardust" || l.name == "Steady Now") {
        for (k, step) in l.solution.iter().enumerate() {
            if step.job != Some(Job::Ramp) || step.exact {
                continue;
            }
            for dx in [-8, 8] {
                let mut moved = l.clone();
                moved.solution[k].x += dx;
                let r = solution::run(&moved, solution::MAX_TICKS);
                if r.outcome != Outcome::Won || r.fired.len() != l.solution.len() {
                    failed.push(format!("{file}: ramp step {k} moved {dx:+}: {:?} saved {}/{}", r.outcome, r.saved, r.quota));
                }
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn last_group_levels_stock_a_spare_job() {
    let all = levels();
    let last = &all.last().unwrap().2.group;
    let n = all.len();
    for (file, _, l) in all[..n - 1].iter().filter(|(_, _, l)| &l.group == last || (l.group == "Stardust" && l.name != "Homeward")) {
        let stock: u32 = l.job_stock.iter().sum();
        let used = job_steps(l).len() as u32;
        assert!(stock > used, "{file}: stocks {stock} jobs and uses all of them, so one slip loses the level");
    }
}
