//! For each job step of each level given, moves the step left and right one pixel at a time and
//! prints the range of offsets that still win, so a step can be centred in its window.
//! Usage: cargo run --release -p sim --example levelwindow -- assets/levels/*.json

fn main() {
    for path in std::env::args().skip(1) {
        let level = sim::Level::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
        println!("{}", level.name);
        for (k, step) in level.solution.iter().enumerate() {
            let Some(job) = step.job else { continue };
            let wins = |dx: i32| {
                let mut moved = level.clone();
                moved.solution[k].x += dx;
                let r = sim::solution::run(&moved, sim::solution::MAX_TICKS);
                r.outcome == sim::Outcome::Won && r.fired.len() == level.solution.len()
            };
            let lo = (1..=24).take_while(|&d| wins(-d)).last().unwrap_or(0);
            let hi = (1..=24).take_while(|&d| wins(d)).last().unwrap_or(0);
            println!("  {k}: {:<7} x {:4}  window -{lo} .. +{hi}", job.key(), step.x);
        }
    }
}
