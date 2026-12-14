//! Game assets read from the APK with the AssetManager.
//!
//! Gradle copies them into the APK `assets` folder with this layout:
//! `fonts/Fredoka.ttf`, `fonts/Fredoka-Bold.ttf`, `full/*.json` and `full/*.png` (atlas pages),
//! `levels/*.json`, `terrain/*.png`, `ambient/ambient.json` and `ambient/ambient.png`. AAssetDir lists
//! the files of one folder (not subfolders), which is all this needs, so no manifest file is generated.

use std::ffi::{CStr, CString};

use game::Game;
use ndk::asset::AssetManager;

/// Asset bytes kept in memory, so a new window can recreate the game without reading the APK again.
pub struct Assets {
    font: Option<Vec<u8>>,
    bold_font: Option<Vec<u8>>,
    /// Atlas pages as (json, png) pairs, in file name order.
    pages: Vec<(String, Vec<u8>)>,
    /// Level files in file name order.
    levels: Vec<String>,
    /// Terrain textures as (name, png) pairs. Missing files keep the procedural look.
    terrain: Vec<(&'static str, Vec<u8>)>,
    /// Ambient critter atlas as (json, png). Optional: without it the levels have no critters.
    ambient: Option<(String, Vec<u8>)>,
}

impl Assets {
    pub fn load(am: &AssetManager) -> Result<Self, String> {
        let font = read(am, "fonts/Fredoka.ttf")
            .map_err(|e| log::warn!("font: {e}"))
            .ok();
        let bold_font = read(am, "fonts/Fredoka-Bold.ttf")
            .map_err(|e| log::warn!("bold font: {e}"))
            .ok();

        let mut pages = Vec::new();
        for name in list(am, "full", ".json")? {
            let json = read_text(am, &format!("full/{name}"))?;
            // Skip jsons that do not name their own image (for example stardust.json).
            let Ok(image) = game::Sprites::page_image(&json) else {
                continue;
            };
            let png = read(am, &format!("full/{image}"))?;
            pages.push((json, png));
        }

        let levels = list(am, "levels", ".json")?
            .iter()
            .map(|n| read_text(am, &format!("levels/{n}")))
            .collect::<Result<Vec<_>, _>>()?;

        let terrain: Vec<(&'static str, Vec<u8>)> = game::TERRAIN_TEXTURES
            .iter()
            .filter_map(|n| read(am, &format!("terrain/{n}.png")).ok().map(|b| (*n, b)))
            .collect();

        let ambient = read_text(am, "ambient/ambient.json")
            .and_then(|j| Ok((game::Sprites::page_image(&j)?, j)))
            .and_then(|(image, j)| Ok((j, read(am, &format!("ambient/{image}"))?)))
            .map_err(|e| log::warn!("ambient critters: {e}"))
            .ok();

        log::info!(
            "assets: {} atlas pages, {} levels, {} terrain textures",
            pages.len(),
            levels.len(),
            terrain.len()
        );
        Ok(Self {
            font,
            bold_font,
            pages,
            levels,
            terrain,
            ambient,
        })
    }

    /// Loads everything into a new game, in the order the game crate needs:
    /// font, bold font, sprites, levels.
    pub fn apply(&self, game: &mut Game) {
        if let Some(f) = &self.font
            && let Err(e) = game.load_font(f)
        {
            log::warn!("font not loaded: {e}");
        }
        if let Some(f) = &self.bold_font
            && let Err(e) = game.load_bold_font(f)
        {
            log::warn!("bold font not loaded: {e}");
        }
        let refs: Vec<(&str, &[u8])> = self
            .pages
            .iter()
            .map(|(j, p)| (j.as_str(), p.as_slice()))
            .collect();
        if let Err(e) = game.load_sprites(&refs) {
            log::warn!("sprites not loaded, using placeholders: {e}");
        }
        let refs: Vec<(&str, &[u8])> = self
            .terrain
            .iter()
            .map(|(n, b)| (*n, b.as_slice()))
            .collect();
        if let Err(e) = game.load_terrain_textures(&refs) {
            log::warn!("terrain textures not loaded, using the procedural look: {e}");
        }
        if let Some((json, png)) = &self.ambient
            && let Err(e) = game.load_ambient(json, png)
        {
            log::warn!("ambient critters not loaded, levels have none: {e}");
        }
        let refs: Vec<&str> = self.levels.iter().map(String::as_str).collect();
        match game.load_levels(&refs) {
            Ok(n) => log::info!("loaded {n} levels"),
            Err(e) => log::warn!("levels not loaded, using the built-in level: {e}"),
        }
    }
}

/// File names in an asset folder that end with `suffix`, sorted.
fn list(am: &AssetManager, dir: &str, suffix: &str) -> Result<Vec<String>, String> {
    let cdir = CString::new(dir).map_err(|e| e.to_string())?;
    let entries = am
        .open_dir(&cdir)
        .ok_or_else(|| format!("asset folder {dir} not found"))?;
    let mut names: Vec<String> = entries
        .filter_map(|n: CString| n.into_string().ok())
        .filter(|n| n.ends_with(suffix))
        .collect();
    names.sort();
    Ok(names)
}

fn read(am: &AssetManager, path: &str) -> Result<Vec<u8>, String> {
    let cpath = CString::new(path).map_err(|e| e.to_string())?;
    let mut asset = am
        .open(cpath.as_c_str() as &CStr)
        .ok_or_else(|| format!("asset {path} not found"))?;
    asset
        .buffer()
        .map(<[u8]>::to_vec)
        .map_err(|e| format!("{path}: {e}"))
}

fn read_text(am: &AssetManager, path: &str) -> Result<String, String> {
    String::from_utf8(read(am, path)?).map_err(|e| format!("{path}: {e}"))
}
