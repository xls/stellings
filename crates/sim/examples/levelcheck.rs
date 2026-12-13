//! Replays the solution of each level file given on the command line and prints the result.
//! Usage: cargo run -p sim --example levelcheck -- assets/levels/*.json

fn main() {
    let mut failed = 0;
    for path in std::env::args().skip(1) {
        let json = match std::fs::read_to_string(&path) {
            Ok(j) => j,
            Err(e) => {
                println!("{path}: {e}");
                failed += 1;
                continue;
            }
        };
        let level = match sim::Level::from_json(&json) {
            Ok(l) => l,
            Err(e) => {
                println!("{path}: {e}");
                failed += 1;
                continue;
            }
        };
        let r = sim::solution::run(&level, 30 * 60 * 8);
        let ok = r.outcome == sim::Outcome::Won;
        failed += !ok as u32;
        println!(
            "{} {:<28} {:?} saved {}/{} (need {}) ticks {} fired {}/{} {:?}",
            if ok { "OK  " } else { "FAIL" },
            level.name,
            r.outcome,
            r.saved,
            r.total,
            r.quota,
            r.ticks,
            r.fired.len(),
            level.solution.len(),
            r.fired,
        );
        if !ok {
            println!("      losses at {:?}", r.losses);
        }
    }
    std::process::exit(if failed > 0 { 1 } else { 0 });
}
