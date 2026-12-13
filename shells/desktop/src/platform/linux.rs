use std::path::PathBuf;

/// Extra asset search roots for this OS, before the working directory and the executable folder.
/// Each root holds an `assets` folder (the caller also checks the ancestors of each root).
pub fn asset_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    // AppImage: the runtime sets APPDIR to the mounted AppDir.
    if let Some(appdir) = std::env::var_os("APPDIR").filter(|v| !v.is_empty()) {
        roots.push(PathBuf::from(appdir).join("usr/share/stellings"));
    }
    // Installed layout: <prefix>/bin/stellings with data in <prefix>/share/stellings.
    if let Some(bin) = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)) {
        roots.push(bin.join("../share/stellings"));
    }
    roots.push(PathBuf::from("/usr/local/share/stellings"));
    roots.push(PathBuf::from("/usr/share/stellings"));
    roots
}

#[allow(dead_code)]
pub fn data_dir() -> Option<PathBuf> {
    let non_empty = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    non_empty("XDG_DATA_HOME")
        .filter(|p| p.is_absolute())
        .or_else(|| non_empty("HOME").map(|h| h.join(".local/share")))
        .map(|p| p.join("stellings"))
}
