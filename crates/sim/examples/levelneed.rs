//! For each job step of each level given, replays the solution without that step (and without a
//! release that belongs to a removed stopper) and prints whether the level is still won.
//! Usage: cargo run -p sim --example levelneed -- assets/levels/*.json

fn main() {
    for path in std::env::args().skip(1) {
        let level = sim::Level::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let mut line = format!("{:<24}", level.name);
        for k in 0..level.solution.len() {
            if level.solution[k].release {
                continue;
            }
            let r = sim::solution::run(&sim::solution::without_step(&level, k), sim::solution::MAX_TICKS);
            let job = level.solution[k].job.map_or("?", |j| j.key());
            let verdict = if r.saved >= r.quota { "SPARE".to_string() } else { format!("{:?}", r.outcome) };
            line += &format!(" {k}:{job}={verdict}({})", r.saved);
        }
        println!("{line}");
    }
}
