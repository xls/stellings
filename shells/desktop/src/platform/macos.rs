use std::path::PathBuf;

/// Extra asset search roots for this OS, before the working directory and the executable folder.
/// Inside an app bundle (`Stellings.app/Contents/MacOS/desktop`) this is `Contents/Resources`,
/// which holds the `assets` folder.
pub fn asset_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        // current_exe may be a symlink or relative; resolve it so the bundle layout is found.
        let exe = exe.canonicalize().unwrap_or(exe);
        if let Some(macos_dir) = exe.parent()
            && macos_dir.file_name().is_some_and(|n| n == "MacOS")
            && let Some(contents) = macos_dir.parent()
            && contents.file_name().is_some_and(|n| n == "Contents")
        {
            roots.push(contents.join("Resources"));
        }
    }
    roots
}

/// `~/Library/Application Support/Stellings`.
#[allow(dead_code)]
pub fn data_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|p| p.is_absolute())?;
    Some(home.join("Library").join("Application Support").join("Stellings"))
}
