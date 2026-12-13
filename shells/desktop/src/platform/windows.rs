use std::path::PathBuf;

/// Extra asset search roots for this OS, before the working directory and the executable folder.
pub fn asset_roots() -> Vec<PathBuf> {
    Vec::new()
}

/// %APPDATA%\Stellings
pub fn data_dir() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA").filter(|v| !v.is_empty()).map(PathBuf::from)?;
    appdata.is_absolute().then(|| appdata.join("Stellings"))
}
