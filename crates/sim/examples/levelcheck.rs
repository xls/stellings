//! Runs every level check on each level file given on the command line and prints one line per level,
//! followed by any problems found.
//! Usage: cargo run -p sim --example levelcheck -- assets/levels/*.json

fn main() {
    let mut failed = 0;
    for path in std::env::args().skip(1) {
        let level = match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|j| sim::Level::from_json(&j)) {
            Ok(l) => l,
            Err(e) => {
                println!("FAIL {path}: {e}");
                failed += 1;
                continue;
            }
        };
        let a = sim::solution::audit(&level);
        let r = &a.report;
        let ok = a.problems.is_empty();
        failed += !ok as u32;
        let first = r.fired.first().map_or(0, |f| f.1);
        println!(
            "{} {:<10} {:<24} {:?} saved {:2}/{:2} need {:2} idle {:2} ticks {:5} first {:4} fired {}/{}",
            if ok { "OK  " } else { "FAIL" },
            level.group,
            level.name,
            r.outcome,
            r.saved,
            r.total,
            r.quota,
            a.idle.1,
            r.ticks,
            first,
            r.fired.len(),
            level.solution.len(),
        );
        for p in &a.problems {
            println!("      {p}");
        }
        if !ok && !r.losses.is_empty() {
            println!("      losses at {:?}", r.losses);
        }
    }
    std::process::exit(if failed > 0 { 1 } else { 0 });
}
