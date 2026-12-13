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
