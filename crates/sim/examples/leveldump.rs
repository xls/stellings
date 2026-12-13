//! Replays a level solution up to each given tick and prints every walker's position and state.
//! Usage: cargo run -p sim --example leveldump -- level.json tick [tick...]

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let level = sim::Level::from_json(&std::fs::read_to_string(&args[0]).unwrap()).unwrap();
    for t in &args[1..] {
        let (r, world) = sim::solution::run_world(&level, t.parse().unwrap());
        println!("tick {}: saved {} fired {:?}", r.ticks, r.saved, r.fired);
        for (i, w) in world.walkers.iter().enumerate() {
            println!("  {i:2} x {:4} y {:4} dir {:2} {:?}", w.x, w.y, w.dir, w.state);
        }
    }
}
