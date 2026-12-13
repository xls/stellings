//! Draws a level to a PPM image: terrain, water, exit, spawn, and the paths walkers take when the
//! solution is replayed (or with no input when `idle` is given). Step positions are marked white.
//! Usage: cargo run -p sim --example levelmap -- level.json out.ppm [idle]

use sim::{Material, Outcome, State};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut level = sim::Level::from_json(&std::fs::read_to_string(&args[0]).unwrap()).unwrap();
    let steps = level.solution.clone();
    if args.get(2).is_some_and(|a| a == "idle") {
        level.solution.clear();
    }
    let (w, h) = (level.width, level.height);
    let mut img = vec![[16u8, 16, 32]; (w * h) as usize];
    let t0 = level.build_terrain();
    let put = |img: &mut Vec<[u8; 3]>, x: i32, y: i32, c: [u8; 3]| {
        if x >= 0 && y >= 0 && x < w && y < h {
            img[(y * w + x) as usize] = c;
        }
    };
    for y in 0..h {
        for x in 0..w {
            let c = match t0.get(x, y) {
                Material::Soil => [120, 80, 40],
                Material::Rock => [110, 110, 120],
                Material::Plank => [200, 160, 60],
                Material::Crystal => [120, 200, 255],
                Material::Air => continue,
            };
            put(&mut img, x, y, c);
        }
    }
    for r in &level.water {
        for y in r.y..r.y + r.h {
            for x in r.x..r.x + r.w {
                put(&mut img, x, y, [30, 60, 200]);
            }
        }
    }
    let e = level.exit;
    for y in e.y..e.y + e.h {
        for x in e.x..e.x + e.w {
            put(&mut img, x, y, [255, 210, 0]);
        }
    }
    // replay, drawing trails and terrain changes
    let mut world = sim::World::new(level.clone());
    let mut next = 0;
    while world.tick < sim::solution::MAX_TICKS && world.outcome() == Outcome::Running {
        if level.solution.get(next).is_some_and(|step| sim::solution::fire(&mut world, step)) {
            next += 1;
        }
        if world.tick > 30 * 60 * 3 && world.can_finish() {
            world.finish();
        }
        world.step();
        for wk in &world.walkers {
            let c = match wk.state {
                State::Walking => [0, 255, 0],
                State::Falling { .. } | State::Launched { .. } => [255, 255, 0],
                State::Gliding => [0, 255, 255],
                State::Splat { .. } | State::Vanishing { .. } | State::Exploding { .. } | State::Dead => [255, 0, 0],
                State::Exited | State::Exiting { .. } => continue,
                _ => [255, 0, 255],
            };
            put(&mut img, wk.x, wk.y, c);
        }
    }
    for y in 0..h {
        for x in 0..w {
            let (a, b) = (t0.get(x, y), world.terrain.get(x, y));
            if a != b && b == Material::Air {
                put(&mut img, x, y, [50, 30, 20]);
            } else if a != b {
                let c = if b == Material::Crystal { [120, 200, 255] } else { [220, 180, 70] };
                put(&mut img, x, y, c);
            }
        }
    }
    for s in &steps {
        for d in -3..=3 {
            put(&mut img, s.x + d, s.y + 1, [255, 255, 255]);
            put(&mut img, s.x, s.y + 1 + d, [255, 255, 255]);
        }
    }
    let (sx, sy) = level.spawn;
    for d in -4..=4 {
        put(&mut img, sx + d, sy, [255, 100, 255]);
    }
    let mut out = format!("P6 {w} {h} 255\n").into_bytes();
    for p in img {
        out.extend_from_slice(&p);
    }
    std::fs::write(&args[1], out).unwrap();
    println!("{:?} saved {}/{} ticks {}", world.outcome(), world.saved, level.walker_count, world.tick);
}
