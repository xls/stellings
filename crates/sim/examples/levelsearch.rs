//! Runs the single job search on each level file given and prints the assignments that win on
//! their own, with the CPU time each level took.
//! Usage: cargo run --release -p sim --example levelsearch -- assets/levels/*.json

use sim::solution::{FULL_GRID, single_job_wins_all};

fn main() {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    let levels: Vec<sim::Level> =
        paths.iter().map(|p| sim::Level::from_json(&std::fs::read_to_string(p).unwrap()).unwrap()).collect();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let start = std::time::Instant::now();
    let found = single_job_wins_all(&levels, FULL_GRID, threads, 3);
    for (lv, (wins, cpu)) in levels.iter().zip(&found) {
        let tag = if wins.is_empty() { "OK  " } else if lv.tutorial { "TUT " } else { "WIN " };
        println!("{tag} {:<24} cpu {cpu:6.2}s", lv.name);
        for w in wins.iter().take(4) {
            println!(
                "      {:?} walker {} tick {} at ({}, {}) release {:?} saved {}/{}",
                w.job, w.walker, w.tick, w.at.0, w.at.1, w.release, w.saved, lv.quota
            );
        }
    }
    println!("wall {:.2}s", start.elapsed().as_secs_f64());
}
