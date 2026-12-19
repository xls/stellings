//! Compact background plates are embedded once for every host, including WASM.
//! Only decode when entering a different world.
use crate::{Game, ui::Screen};
use render::{Page, Quad, Space, Uv};
use sim::Material;

const PLATES: [(&str, &[u8]); 8] = [
    ("Meadow", include_bytes!("../../../assets/worlds/meadow.jpg")),
    ("Caverns", include_bytes!("../../../assets/worlds/caverns.jpg")),
    ("Stardust", include_bytes!("../../../assets/worlds/stardust.jpg")),
    ("Glowcap Grove", include_bytes!("../../../assets/worlds/glowcap.jpg")),
    ("Clockwork City", include_bytes!("../../../assets/worlds/clockwork.jpg")),
    ("Frostfall", include_bytes!("../../../assets/worlds/frostfall.jpg")),
    ("Emberforge", include_bytes!("../../../assets/worlds/emberforge.jpg")),
    ("Celestial Citadel", include_bytes!("../../../assets/worlds/citadel.jpg")),
];

fn decode(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
    let mut decoder = jpeg_decoder::Decoder::new(bytes);
    let rgb = decoder.decode().map_err(|e| e.to_string())?;
    let info = decoder.info().ok_or("Missing landscape metadata")?;
    let mut rgba = Vec::with_capacity(rgb.len() / 3 * 4);
    for p in rgb.chunks_exact(3) {
        rgba.extend_from_slice(&[p[0], p[1], p[2], 255]);
    }
    Ok((rgba, info.width.into(), info.height.into()))
}

impl Game {
    pub(crate) fn update_scenery(&mut self) {
        let name = match self.screen {
            Screen::Title => "Meadow",
            Screen::Levels => &self.levels[self.map_first].group,
            Screen::Playing => &self.level.group,
        };
        let i = PLATES.iter().position(|(world, _)| *world == name.trim()).unwrap_or(0);
        if self.scenery != Some(i) {
            self.scenery = Some(i);
            self.renderer.set_theme(i as u32);
            if let Err(e) = decode(PLATES[i].1).and_then(|(data, w, h)| self.renderer.set_scenery(&data, w, h)) {
                eprintln!("Unable to load scenery for {name}: {e}");
            }
        }
        let gate = self.level.exit;
        self.renderer.set_view(self.screen != Screen::Playing, [(gate.x + gate.w / 2) as f32, (gate.y + gate.h) as f32]);
    }
}

#[test]
fn every_world_has_a_widescreen_plate() {
    for (name, bytes) in PLATES {
        let (data, w, h) = decode(bytes).unwrap();
        assert_eq!(data.len(), (4 * w * h) as usize, "{name}");
        assert!((w as f32 / h as f32 - 16.0 / 9.0).abs() < 0.03 && w <= 2048, "{name}");
    }
}

// The atlas has four columns, with a common baseline in each row.
pub(crate) fn flora(q: &mut Vec<Quad>, page: Page, index: usize, space: Space, x: f32, y: f32, w: f32) {
    let u = (index % 4) as u32 * 192;
    let v = (index / 4) as u32 * 192;
    let uv = Uv::from_pixels(u + 2, v + 35, 188, 125, 768, 384);
    q.push(Quad::sprite(space, x - w * 0.5, y - w * 0.605, w, w * 125.0 / 188.0, page, uv, [1.0; 4]));
}

impl Game {
    // Choose anchors only on wide, exposed stretches of the original ground.
    // Never decorate a job site, a newly dug hole or a player-built ramp.
    pub(crate) fn plant_scenery(&mut self) {
        self.plants.clear();
        let terrain = &self.world.terrain;
        let lv = &self.level;
        for y in 12..terrain.height {
            let mut x = 13 + (y * 31 + terrain.width) % 28;
            while x < terrain.width - 12 {
                if terrain.get(x, y) == Material::Soil
                    && terrain.get(x, y - 1) == Material::Air
                    && (x - lv.spawn.0).abs() > 18
                    && (x - lv.exit.x - 8).abs() > 21
                    && lv.solution.iter().all(|step| (step.x - x).abs() > 14 || (step.y - y).abs() > 16)
                    && (-6..=6).all(|dx| {
                        terrain.get(x + dx, y) == Material::Soil && (1..=10).all(|dy| terrain.get(x + dx, y - dy) == Material::Air)
                    })
                {
                    let seed = (x * 31 + y * 137 + terrain.width * 7) % 43;
                    self.plants.push((x, y, 8.0 + (seed % 9) as f32));
                    x += 13 + seed / 2;
                }
                x += 9;
            }
        }
    }

    pub(crate) fn draw_plants(&self, q: &mut Vec<Quad>) {
        let t = &self.world.terrain;
        for &(x, y, w) in &self.plants {
            if (-4..=4).all(|dx| t.get(x + dx, y) == Material::Soil && t.get(x + dx, y - 1) == Material::Air) {
                if self.scenery == Some(0) {
                    self.landscape.flowers(q, Space::World, x as f32, y as f32 + 0.7, w, x % 3 == 0);
                } else {
                    flora(q, self.flora_page, self.scenery.unwrap_or(0), Space::World, x as f32, y as f32 + 0.5, w);
                }
            }
        }
    }
}
