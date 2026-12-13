//! Every shipped level must be winnable by its stored solution.

#[test]
fn every_level_solution_wins() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/levels");
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    files.retain(|p| p.extension().is_some_and(|x| x == "json"));
    files.sort();
    assert!(!files.is_empty(), "no levels in {}", dir.display());
    let mut failed = Vec::new();
    for p in &files {
        let level = sim::Level::from_json(&std::fs::read_to_string(p).unwrap()).unwrap();
        let r = sim::solution::run(&level, 30 * 60 * 8);
        if r.outcome != sim::Outcome::Won {
            failed.push(format!("{}: {:?} saved {}/{}", level.name, r.outcome, r.saved, r.quota));
        }
    }
    assert!(failed.is_empty(), "levels not won: {failed:#?}");
}
