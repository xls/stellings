//! Checks on every shipped level: the stored solution wins without the bomb, every step fires,
//! the level is not won with no input, each job step has an 8 pixel window, no walker leaves the
//! level, and the level set as a whole teaches and paces the jobs properly.

use sim::solution::{self, Audit};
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
        let min = if &l.group == last { 30 * 8 } else { 30 * 15 };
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
    assert_eq!(groups.len(), 3, "{groups:?}");
    assert!(all.len() >= 28, "only {} levels", all.len());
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
    // no job step can be left out
    for k in 0..l.solution.len() {
        if l.solution[k].release {
            continue;
        }
        let r = solution::run(&solution::without_step(l, k), solution::MAX_TICKS);
        assert_ne!(r.outcome, Outcome::Won, "{file} is won without step {k} {:?}", l.solution[k].job);
    }
}
