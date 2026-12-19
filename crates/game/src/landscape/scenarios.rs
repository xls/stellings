//! Exercise the actual job state machines against controlled terrain.
//! STELLINGS_CASES optionally saves the exact inputs for desktop captures.
use super::*;
use Material::{Air, Crystal, Plank, Rock, Soil};
use sim::{
    Rect, World,
    level::{Shape, Step},
    solution,
};

fn rect(x: i32, y: i32, w: i32, h: i32, m: Material) -> Shape {
    Shape::rect(Rect::new(x, y, w, h), m)
}

fn job(kind: Job, x: i32, y: i32) -> Step {
    Step { job: Some(kind), x, y, tol: 0, dir: Some(1), release: false, after: None, exact: true, spare: false }
}

fn run(lv: Level, kind: Job) {
    lv.validate().unwrap();
    if let Some(dir) = std::env::var_os("STELLINGS_CASES") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{}.json", lv.name)), lv.to_json()).unwrap();
    }
    let mut w = World::new(lv.clone());
    let mut art = Landscape::default();
    art.reset(&w.terrain, &lv);
    art.rebuild(&w.terrain, &lv);
    let mut next = 0;
    let mut edits = 0;
    w.terrain.take_dirty();
    for _ in 0..320 {
        if lv.solution.get(next).is_some_and(|step| solution::fire(&mut w, step)) {
            next += 1;
        }
        w.step();
        if w.terrain.take_dirty().is_none() {
            continue;
        }
        edits += 1;
        art.rebuild(&w.terrain, &lv);
        for x in 112..212 {
            let covered = |height: f32| {
                art.ledges
                    .iter()
                    .any(|q| q.pos[1] == 90.0 && q.size[1] == height && q.pos[0] <= x as f32 && q.pos[0] + q.size[0] > x as f32)
            };
            // Check both the intact ground under new materials and any new holes.
            if lv.name != "slope" && lv.name != "climb" {
                if w.terrain.get(x, 90) == Air {
                    assert!(!covered(19.0) && !covered(10.5), "{} overpainted a hole at {x}", lv.name);
                } else if w.terrain.get(x, 90) == Soil && w.terrain.get(x, 89) != Soil {
                    assert!(covered(19.0), "{} lost soil at {x} tick {}", lv.name, w.tick);
                    if matches!(w.terrain.get(x, 89), Plank | Crystal) {
                        assert!(covered(10.5), "{} removed turf at {x}", lv.name);
                    }
                }
            }
        }
    }
    assert_eq!(next, lv.solution.len(), "{} did not execute the requested jobs", lv.name);
    match kind {
        Job::Dig | Job::Tunnel | Job::Ramp => assert!(edits >= 4, "{} only changed {edits} times", lv.name),
        Job::Freeze => assert!(w.terrain.cells().contains(&(Crystal as u8))),
        Job::Spring => assert!(!w.springs.is_empty()),
        _ => {}
    }
    if lv.name == "drill" || lv.name == "combo" {
        assert!((146..178).all(|x| w.terrain.get(x, 85) == Air));
    }
    if lv.name == "combo" {
        assert_eq!(w.terrain.get(188, 90), Air);
    }
}

#[test]
fn constructed_job_scenarios() {
    for (name, kind, x) in [
        ("dig", Job::Dig, 156),
        ("slope", Job::Dig, 156),
        ("rock_stop", Job::Dig, 156),
        ("drill", Job::Tunnel, 140),
        ("combo", Job::Tunnel, 140),
        ("stairs", Job::Ramp, 140),
        ("bridge", Job::Ramp, 140),
        ("freeze", Job::Freeze, 156),
        ("spring", Job::Spring, 156),
        ("climb", Job::Climb, 134),
        ("glide", Job::Glide, 134),
        ("stop", Job::Stop, 156),
    ] {
        let mut lv = Level::first_slice();
        lv.name = name.into();
        lv.group = "Meadow".into();
        lv.spawn = (96, 70);
        lv.spawn_interval = 135;
        lv.width = 320;
        lv.height = 180;
        lv.walker_count = 5;
        lv.quota = 3;
        lv.exit = Rect::new(284, 126, 14, 14);
        lv.job_stock = [0; Job::COUNT];
        lv.job_stock[kind as usize] = 1;
        lv.shapes = vec![rect(0, 140, 320, 40, Soil), rect(8, 90, 302, 14, Soil)];
        lv.solution = vec![job(kind, x, 89)];
        match name {
            "rock_stop" => lv.shapes.push(rect(8, 96, 302, 14, Rock)),
            "drill" | "combo" | "climb" => {
                lv.shapes.push(rect(146, 58, 32, 32, Soil));
                lv.shapes.push(Shape { material: Soil, form: Form::Ellipse { cx: 162, cy: 58, rx: 16, ry: 10 } });
                if name == "combo" {
                    lv.job_stock[Job::Dig as usize] = 1;
                    lv.solution.push(job(Job::Dig, 188, 89));
                }
            }
            "stairs" => {
                lv.shapes.push(rect(8, 96, 302, 16, Rock));
                lv.shapes.push(rect(157, 85, 153, 5, Rock));
            }
            "bridge" | "glide" => lv.shapes.push(rect(148, 90, 16, 14, Air)),
            "slope" => {
                lv.shapes.push(Shape { material: Soil, form: Form::Ellipse { cx: 174, cy: 90, rx: 33, ry: 15 } });
                lv.solution[0].y = 77;
            }
            _ => {}
        }
        run(lv, kind);
    }
}

#[test]
fn replay_campaign_terrain_changes() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/levels");
    let mut art = Landscape::default();
    let mut count = 0;
    let mut edits = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if !path.extension().is_some_and(|e| e == "json") {
            continue;
        }
        let lv = Level::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
        let mut w = World::new(lv.clone());
        art.reset(&w.terrain, &lv);
        let mut next = 0;
        while w.tick < solution::MAX_TICKS && w.outcome() == sim::Outcome::Running {
            if lv.solution.get(next).is_some_and(|s| solution::fire(&mut w, s)) {
                next += 1;
            }
            w.step();
            if w.terrain.take_dirty().is_some() {
                edits += 1;
                art.rebuild(&w.terrain, &lv);
                for q in &art.ledges {
                    assert!(q.size.iter().all(|v| v.is_finite() && *v > 0.0), "{} tick {}", lv.name, w.tick);
                    assert!(q.pos.iter().chain(&q.uv).chain(&q.color).all(|v| v.is_finite()), "{} tick {}", lv.name, w.tick);
                }
            }
        }
        assert_eq!(next, lv.solution.len(), "{}", lv.name);
        count += 1;
    }
    assert_eq!(count, 120);
    assert!(edits > count);
    println!("Inspected {edits} terrain frames across {count} replays");
}
