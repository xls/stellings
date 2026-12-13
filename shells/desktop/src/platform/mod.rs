//! Per-OS details of the desktop shell. Each OS module owns its own file.

use std::path::PathBuf;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
use linux as os;
#[cfg(target_os = "macos")]
use macos as os;
#[cfg(target_os = "windows")]
use windows as os;

/// Folders to search for the `assets` folder, most specific first.
pub fn asset_roots() -> Vec<PathBuf> {
    let mut roots = os::asset_roots();
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)) {
        roots.push(dir);
    }
    roots
}

/// Folder for settings and saves. Created on first use by the caller.
#[allow(dead_code)]
pub fn data_dir() -> Option<PathBuf> {
    os::data_dir()
}
