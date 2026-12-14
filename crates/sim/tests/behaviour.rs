use sim::level::Shape;
use sim::walker::{Context, SAFE_FALL, STEP_UP};
use sim::*;

fn flat(width: i32, floor_y: i32) -> Terrain {
    let mut t = Terrain::new(width, 200);
    t.fill(Rect::new(0, floor_y, width, 200 - floor_y), Material::Soil);
    t
}

fn run(w: &mut Walker, t: &mut Terrain, ticks: u32) {
    let ctx = Context { stoppers: &[], me: 0 };
    for _ in 0..ticks {
        w.step(t, &ctx);
    }
}

fn walking(x: i32, y: i32, dir: i32) -> Walker {
    let mut w = Walker::new(x, y, dir);
    w.state = State::Walking;
    w
}

/// World with a flat floor at y = 100 and no spawning.
fn flat_world(width: i32) -> World {
    let mut lv = Level::first_slice();
    lv.width = width;
    lv.height = 200;
    lv.walker_count = 0;
    lv.exit = Rect::new(-100, -100, 1, 1);
    lv.shapes = vec![Shape::rect(Rect::new(0, 100, width, 100), Material::Soil)];
    lv.job_stock = [9; Job::COUNT];
    World::new(lv)
}

#[test]
fn falls_and_lands() {
    let mut t = flat(100, 100);
    let mut w = Walker::new(50, 60, 1);
    run(&mut w, &mut t, 30);
    assert_eq!(w.y, 99);
    assert_ne!(matches!(w.state, State::Falling { .. }), true);
}

#[test]
fn long_fall_kills() {
    let mut t = flat(100, 190);
    let mut w = Walker::new(50, 190 - SAFE_FALL - 20, 1);
    run(&mut w, &mut t, 200);
    assert_eq!(w.state, State::Dead);
}

#[test]
fn turns_at_wall() {
    let mut t = flat(100, 100);
    t.fill(Rect::new(60, 80, 5, 20), Material::Rock);
    let mut w = Walker::new(50, 99, 1);
    w.state = State::Walking;
    run(&mut w, &mut t, 20);
    assert_eq!(w.dir, -1);
    assert!(w.x < 60);
}

#[test]
fn climbs_small_step() {
    let mut t = flat(100, 100);
    t.fill(Rect::new(60, 100 - STEP_UP, 40, STEP_UP), Material::Soil);
    let mut w = Walker::new(50, 99, 1);
    w.state = State::Walking;
    run(&mut w, &mut t, 20);
    assert_eq!(w.dir, 1);
    assert_eq!(w.y, 99 - STEP_UP);
}

#[test]
fn digger_stops_at_rock() {
    let mut t = flat(100, 100);
    t.fill(Rect::new(0, 120, 100, 5), Material::Rock);
    let mut w = Walker::new(50, 99, 1);
    w.state = State::Walking;
    assert!(w.accept(Job::Dig));
    run(&mut w, &mut t, 200);
    assert_eq!(w.state, State::Walking);
    assert_eq!(w.y, 119);
}

#[test]
fn digger_breaks_through_shelf() {
    let mut t = Terrain::new(100, 200);
    t.fill(Rect::new(0, 100, 100, 10), Material::Soil);
    t.fill(Rect::new(0, 150, 100, 50), Material::Soil);
    let mut w = Walker::new(50, 99, 1);
    w.state = State::Walking;
    w.accept(Job::Dig);
    run(&mut w, &mut t, 200);
    assert_eq!(w.y, 149);
}

#[test]
fn first_slice_is_winnable_and_deterministic() {
    let play = || {
        let mut world = World::new(Level::first_slice());
        let mut dug = false;
        for _ in 0..TICK_RATE * 120 {
            if !dug {
                if let Some(i) = world.walkers.iter().position(|w| w.state == State::Walking && w.x == 200) {
                    dug = world.assign(i, Job::Dig);
                }
            }
            world.step();
            if world.outcome() != Outcome::Running {
                break;
            }
        }
        (world.outcome(), world.saved, world.tick)
    };
    let a = play();
    assert_eq!(a.0, Outcome::Won, "{a:?}");
    assert_eq!(a, play());
}

#[test]
fn shapes_paint_in_order() {
    let lv = Level {
        shapes: vec![
            Shape::rect(Rect::new(0, 0, 10, 10), Material::Soil),
            Shape::rect(Rect::new(0, 0, 5, 5), Material::Air),
        ],
        ..Level::first_slice()
    };
    let t = lv.build_terrain();
    assert!(!t.solid(2, 2));
    assert!(t.solid(7, 7));
}

#[test]
fn stopper_turns_walkers() {
    let mut world = flat_world(200);
    world.walkers.push(walking(100, 99, 1));
    world.walkers.push(walking(80, 99, 1));
    assert!(world.assign(0, Job::Stop));
    for _ in 0..40 {
        world.step();
    }
    assert_eq!(world.walkers[0].x, 100);
    assert_eq!(world.walkers[1].dir, -1);
    assert!(world.walkers[1].x < 100);
}

#[test]
fn climber_scales_wall() {
    let mut t = flat(200, 100);
    t.fill(Rect::new(60, 50, 10, 50), Material::Rock);
    let mut w = walking(50, 99, 1);
    w.climber = true;
    run(&mut w, &mut t, 300);
    assert_eq!(w.dir, 1);
    assert!(w.x > 60, "{w:?}");
}

#[test]
fn glider_survives_long_fall() {
    let mut t = flat(100, 190);
    let mut w = Walker::new(50, 190 - SAFE_FALL - 40, 1);
    w.glider = true;
    run(&mut w, &mut t, 400);
    assert_eq!(w.state, State::Walking);
}

#[test]
fn tunneler_goes_through_wall() {
    let mut t = flat(200, 100);
    t.fill(Rect::new(60, 70, 30, 30), Material::Soil);
    let mut w = walking(50, 99, 1);
    run(&mut w, &mut t, 5);
    assert!(w.accept(Job::Tunnel));
    run(&mut w, &mut t, 170);
    assert!(w.x > 90 && w.dir == 1, "{w:?}");
    assert!(!t.solid(75, 95));
}

#[test]
fn ramp_rises() {
    let mut t = flat(300, 100);
    let mut w = walking(50, 99, 1);
    assert!(w.accept(Job::Ramp));
    run(&mut w, &mut t, 16 * 14);
    assert!(w.y <= 99 - 10, "{w:?}");
    assert_eq!(t.get(52, 99), Material::Plank);
}

#[test]
fn spring_launches_others() {
    let mut world = flat_world(300);
    world.walkers.push(walking(100, 99, 1));
    assert!(world.assign(0, Job::Spring));
    for _ in 0..30 {
        world.step();
    }
    assert_eq!(world.springs.len(), 1);
    world.walkers.push(walking(90, 99, 1));
    let mut launched = false;
    for _ in 0..40 {
        world.step();
        launched |= matches!(world.walkers[1].state, State::Launched { .. });
    }
    assert!(launched);
}

#[test]
fn freezer_becomes_terrain() {
    let mut world = flat_world(200);
    world.walkers.push(walking(100, 99, 1));
    assert!(world.assign(0, Job::Freeze));
    for _ in 0..40 {
        world.step();
    }
    assert_eq!(world.walkers[0].state, State::Frozen);
    assert_eq!(world.terrain.get(100, 95), Material::Crystal);
}


#[test]
fn climber_does_not_climb_level_border() {
    let mut world = flat_world(100);
    world.walkers.push(sim::Walker::new(2, 99, -1));
    world.walkers[0].climber = true;
    for _ in 0..600 {
        world.step();
    }
    let w = &world.walkers[0];
    assert!(w.y > 90, "climber went up the border to y {}", w.y);
}

#[test]
fn useless_jobs_are_refused_and_not_charged() {
    let mut world = flat_world(100);
    world.walkers.push(sim::Walker::new(50, 99, 1));
    world.job_stock[sim::Job::Tunnel as usize] = 1;
    assert!(!world.assign(0, sim::Job::Tunnel), "tunneler on open ground");
    assert_eq!(world.job_stock[sim::Job::Tunnel as usize], 1);
}

#[test]
fn new_crystal_lifts_walkers_inside_onto_its_top() {
    let mut world = flat_world(200);
    world.walkers.push(walking(103, 99, 1));
    world.walkers.push(walking(100, 99, 1));
    world.walkers[1].state = State::Freezing { timer: 0 };
    world.step();
    assert_eq!(world.walkers[1].state, State::Frozen);
    let w = &world.walkers[0];
    assert_eq!(w.y, 87, "{w:?}");
    assert_eq!(w.state, State::Walking);
    assert!(!world.terrain.solid(w.x, w.y), "walker still inside the block: {w:?}");
}

#[test]
fn new_crystal_pushes_walkers_out_sideways_under_a_low_ceiling() {
    let mut world = flat_world(200);
    world.terrain.fill(Rect::new(80, 78, 40, 6), Material::Rock);
    world.walkers.push(walking(100, 99, 1));
    world.walkers.push(walking(103, 99, -1));
    world.walkers.push(walking(96, 99, 1));
    world.walkers[0].state = State::Freezing { timer: 0 };
    world.step();
    let (a, b) = (&world.walkers[1], &world.walkers[2]);
    // nearest side: 103 goes right of the block, 96 goes left of it
    assert!(a.x >= 105 && a.y == 99, "{a:?}");
    assert!(b.x <= 94 && b.y == 99, "{b:?}");
    for _ in 0..30 {
        world.step();
    }
    for w in &world.walkers[1..] {
        assert!(!world.terrain.solid(w.x, w.y), "{w:?}");
    }
}

#[test]
fn walkers_step_over_one_pixel_gaps() {
    let mut t = flat(200, 100);
    t.fill(Rect::new(60, 100, 1, 50), Material::Air);
    let mut w = walking(50, 99, 1);
    run(&mut w, &mut t, 30);
    assert_eq!((w.y, w.state), (99, State::Walking), "{w:?}");
    assert!(w.x > 70);
}

#[test]
fn walkers_still_fall_into_two_pixel_gaps() {
    let mut t = flat(200, 100);
    t.fill(Rect::new(60, 100, 2, 50), Material::Air);
    let mut w = walking(50, 99, 1);
    run(&mut w, &mut t, 30);
    assert!(w.y > 110, "{w:?}");
}

#[test]
fn stopper_on_a_one_pixel_gap_stays() {
    let mut world = flat_world(200);
    world.terrain.fill(Rect::new(100, 100, 1, 50), Material::Air);
    world.walkers.push(walking(100, 99, 1));
    assert!(world.assign(0, Job::Stop));
    for _ in 0..20 {
        world.step();
    }
    assert_eq!((world.walkers[0].y, world.walkers[0].state), (99, State::Stopping));
}

#[test]
fn walkers_on_the_stoppers_pixel_turn_away_from_its_facing() {
    let mut world = flat_world(200);
    world.walkers.push(walking(100, 99, 1));
    world.walkers.push(walking(100, 99, 1));
    world.walkers.push(walking(100, 99, -1));
    assert!(world.assign(0, Job::Stop));
    for _ in 0..40 {
        world.step();
    }
    let (a, b) = (&world.walkers[1], &world.walkers[2]);
    assert!(a.dir == -1 && a.x < 100, "same facing as the stopper: turned back {a:?}");
    assert!(b.dir == -1 && b.x < 100, "facing away: walks out {b:?}");
    // and the crowd stays on the near side from then on
    for _ in 0..200 {
        world.step();
        assert!(world.walkers[1].x < 100 && world.walkers[2].x < 100);
    }
}

#[test]
fn falling_through_the_exit_does_not_save() {
    // a tall gate from y 20 down to the floor: a lethal fall through it still kills
    let mut world = flat_world(200);
    world.level.exit = Rect::new(90, 20, 20, 80);
    world.walkers.push(Walker::new(100, 0, 1));
    world.walkers.push(Walker::new(150, 0, 1));
    for _ in 0..100 {
        world.step();
    }
    assert_eq!(world.saved, 0);
    assert!(matches!(world.walkers[0].state, State::Splat { .. } | State::Dead), "{:?}", world.walkers[0]);
}

#[test]
fn safe_landing_in_the_exit_saves() {
    let mut world = flat_world(200);
    world.level.exit = Rect::new(90, 20, 20, 80);
    world.walkers.push(Walker::new(100, 60, 1));
    for _ in 0..60 {
        world.step();
    }
    assert_eq!(world.saved, 1);
}

#[test]
fn launched_walker_flying_through_the_exit_is_not_saved_in_the_air() {
    let mut world = flat_world(300);
    world.level.exit = Rect::new(120, 40, 10, 30);
    world.walkers.push(walking(100, 99, 1));
    world.walkers[0].launch();
    let mut inside_in_air = false;
    for _ in 0..80 {
        world.step();
        let w = &world.walkers[0];
        inside_in_air |= world.level.exit.contains(w.x, w.y) && matches!(w.state, State::Launched { .. });
    }
    assert!(inside_in_air, "test arc must cross the gate");
    assert_eq!(world.saved, 0);
}

/// The old floating point polygon fill, kept as a reference for the integer version.
fn fill_poly_f64(w: i32, h: i32, pts: &[[i32; 2]]) -> Vec<bool> {
    let mut out = vec![false; (w * h) as usize];
    let x0 = pts.iter().map(|p| p[0]).min().unwrap().max(0);
    let x1 = pts.iter().map(|p| p[0]).max().unwrap().min(w - 1);
    let y0 = pts.iter().map(|p| p[1]).min().unwrap().max(0);
    let y1 = pts.iter().map(|p| p[1]).max().unwrap().min(h - 1);
    for y in y0..=y1 {
        let py = y as f64 + 0.5;
        let mut xs: Vec<f64> = Vec::new();
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            let (ay, by) = (a[1] as f64, b[1] as f64);
            if (ay <= py) != (by <= py) {
                xs.push(a[0] as f64 + (py - ay) / (by - ay) * (b[0] - a[0]) as f64);
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for (a, b) in xs.iter().step_by(2).zip(xs.iter().skip(1).step_by(2)) {
            let xa = (a - 0.5).ceil().max(x0 as f64) as i32;
            let xb = (b - 0.5).floor().min(x1 as f64) as i32;
            for x in xa..=xb {
                out[(y * w + x) as usize] = true;
            }
        }
    }
    out
}

#[test]
fn polygon_fill_is_integer_exact() {
    let mut t = Terrain::new(120, 100);
    t.fill_poly(&[[10, 10], [30, 10], [30, 40], [10, 40]], Material::Soil);
    let mut r = Terrain::new(120, 100);
    r.fill(Rect::new(10, 10, 20, 30), Material::Soil);
    assert_eq!(t.cells(), r.cells(), "an axis aligned polygon fills like the same rectangle");

    let polys: [&[[i32; 2]]; 4] = [
        &[[5, 90], [40, 12], [61, 70], [80, 5], [117, 95], [60, 50]],
        &[[0, 0], [119, 33], [7, 99]],
        &[[-20, 50], [50, -10], [140, 60], [60, 120], [55, 60], [30, 75]],
        &[[20, 20], [100, 20], [100, 80], [80, 80], [80, 40], [40, 40], [40, 80], [20, 80], [21, 51]],
    ];
    for pts in polys {
        let mut t = Terrain::new(120, 100);
        t.fill_poly(pts, Material::Rock);
        let reference = fill_poly_f64(120, 100, pts);
        let got: Vec<bool> = t.cells().iter().map(|&c| c != 0).collect();
        assert_eq!(got, reference, "{pts:?}");
        assert!(got.iter().any(|&b| b));
    }
}

/// Flat world with a gate on the floor at x 140 to 155 and the given quota.
fn gate_world(quota: u32) -> World {
    let mut world = flat_world(200);
    world.level.exit = Rect::new(140, 86, 16, 14);
    world.level.quota = quota;
    world
}

#[test]
fn a_standing_stopper_that_could_make_the_quota_keeps_the_level_running() {
    let mut world = gate_world(2);
    world.walkers.push(walking(40, 99, 1));
    world.walkers.push(walking(120, 99, 1));
    assert!(world.assign(0, Job::Stop));
    for _ in 0..200 {
        world.step();
    }
    assert_eq!(world.saved, 1);
    assert_eq!(world.outcome(), Outcome::Running, "the stopper can still be released and reach the gate");
    assert!(world.release(0));
    for _ in 0..200 {
        world.step();
    }
    assert_eq!((world.saved, world.outcome()), (2, Outcome::Won));
}

#[test]
fn quota_met_with_only_stoppers_left_ends_the_level() {
    let mut world = gate_world(1);
    world.walkers.push(walking(40, 99, 1));
    world.walkers.push(walking(120, 99, 1));
    assert!(world.assign(0, Job::Stop));
    for _ in 0..200 {
        world.step();
    }
    assert_eq!((world.saved, world.outcome()), (1, Outcome::Won));
}

#[test]
fn stoppers_that_cannot_make_the_quota_do_not_keep_the_level_running() {
    let mut world = gate_world(3);
    world.walkers.push(walking(40, 99, 1));
    world.walkers.push(walking(120, 99, 1));
    assert!(world.assign(0, Job::Stop));
    for _ in 0..200 {
        world.step();
    }
    assert_eq!((world.saved, world.outcome()), (1, Outcome::Lost));
}

#[test]
fn ramp_without_head_room_is_refused_and_not_charged() {
    let mut world = flat_world(200);
    world.terrain.fill(Rect::new(100, 90, 40, 4), Material::Rock);
    world.walkers.push(walking(99, 99, 1));
    world.walkers.push(walking(60, 99, 1));
    let stock = world.job_stock[Job::Ramp as usize];
    assert!(!world.assign(0, Job::Ramp), "ceiling right ahead");
    assert_eq!(world.job_stock[Job::Ramp as usize], stock);
    assert!(world.assign(1, Job::Ramp), "open ground");
}

#[test]
fn tunnel_with_rock_right_in_front_is_refused() {
    let mut world = flat_world(200);
    world.terrain.fill(Rect::new(101, 90, 2, 10), Material::Rock);
    world.terrain.fill(Rect::new(103, 80, 30, 20), Material::Soil);
    world.walkers.push(walking(100, 99, 1));
    world.walkers.push(walking(140, 99, -1));
    let stock = world.job_stock[Job::Tunnel as usize];
    assert!(!world.assign(0, Job::Tunnel), "rock face in front, soil behind it");
    assert_eq!(world.job_stock[Job::Tunnel as usize], stock);
    assert!(world.assign(1, Job::Tunnel), "soil face");
}

#[test]
fn crystal_in_a_pit_fills_it_from_wall_to_wall() {
    // an 8 px pit, 12 deep, with the freezer standing against its left wall
    for (wide, at) in [(8, 0), (8, 7), (10, 0), (11, 10)] {
        let mut world = flat_world(200);
        world.terrain.fill(Rect::new(100, 100, wide, 12), Material::Air);
        world.walkers.push(walking(100 + at, 111, 1));
        assert!(world.assign(0, Job::Freeze));
        for _ in 0..40 {
            world.step();
        }
        assert_eq!(world.walkers[0].state, State::Frozen);
        for x in 100..100 + wide {
            assert!(world.terrain.solid(x, 100), "pit {wide} wide, freezer at +{at}: column {x} left open");
        }
    }
}
