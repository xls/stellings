use std::path::PathBuf;

/// Extra asset search roots for this OS, before the working directory and the executable folder.
pub fn asset_roots() -> Vec<PathBuf> {
    Vec::new()
}

#[allow(dead_code)]
pub fn data_dir() -> Option<PathBuf> {
    None
}
