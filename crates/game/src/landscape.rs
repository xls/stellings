//! Assemble the painted ledges from the live material map. Artwork is anchored
//! to world coordinates so a new hole never shifts the rest of the platform.
use crate::Game;
use render::{Band, Camera, Filter, Page, Quad, Renderer, Space, Uv};
use sim::{Job, Level, Material, Terrain, level::Form};

const MIN_LEDGE: i32 = 3;

#[derive(Default)]
pub(crate) struct Landscape {
    pub(crate) ground: Page,
    tools: Page,
    border: Page,
    cave: Page,
    isles: Page,
    surfaces: Vec<Surface>,
    visible: Vec<Surface>,
    buried: Vec<(Surface, bool)>,
    pub(crate) ledges: Vec<Quad>,
    pub(crate) shafts: Vec<Shaft>,
    pub(crate) sky: f32,
}

// This part of the painting contains only turf. The flowers are separate
// upright sprites so an excavation can never leave a fraction of a petal.
fn turf() -> Uv {
    atlas(267, 0, 146, 80)
}

fn atlas(x: u32, y: u32, w: u32, h: u32) -> Uv {
    Uv::from_pixels(x, y, w, h, 1086, 362)
}

impl Landscape {
    pub(crate) fn load(renderer: &mut Renderer) -> Result<Self, String> {
        let mut page = |data: &[u8]| {
            let (pixels, w, h) = crate::sprites::decode_png(data)?;
            renderer.add_atlas_page(&pixels, w, h, Filter::Linear)
        };
        Ok(Self {
            ground: page(include_bytes!("../../../assets/worlds/landscape.png"))?,
            border: page(include_bytes!("../../../assets/worlds/borders.png"))?,
            cave: page(include_bytes!("../../../assets/worlds/cave-frame.png"))?,
            isles: page(include_bytes!("../../../assets/worlds/isles.png"))?,
            tools: page(include_bytes!("../../../assets/worlds/tools.png"))?,
            ..Self::default()
        })
    }

    pub(crate) fn tool(&self, job: Job, x: f32, y: f32, size: f32, alpha: f32) -> Quad {
        let i = job as u32;
        let uv = Uv::from_pixels((i % 4) * 192 + 2, (i / 4) * 192 + 2, 188, 188, 768, 384);
        Quad::sprite(Space::Screen, x, y, size, size, self.tools, uv, [1.0, 1.0, 1.0, alpha])
    }

    pub(crate) fn reset(&mut self, t: &Terrain, lv: &Level) {
        self.shafts.clear();
        self.surfaces = soil_surfaces(t);
        // Keep the shelf under a raised stone step or a tunnelable hill.
        // Its earth is still there when the material above changes.
        self.buried.clear();
        for shape in &lv.shapes {
            let Form::Rect { x, y, w, h } = shape.form else { continue };
            if shape.material != Material::Soil || h < 3 || w < 12 {
                continue;
            }
            let mut u = x.max(0);
            let right = (x + w).min(t.width);
            let covered = |p: i32| t.get(p, y) == Material::Soil && t.solid(p, y - 1);
            while u < right {
                let left = u;
                while u < right && covered(u) {
                    u += 1;
                }
                if u > left && (left > x || u < right) {
                    let near = |p| t.get(p, y) == Material::Soil && !t.solid(p, y - 1);
                    // A single exposed tip of an ellipse cannot support a
                    // painted floor. Match the minimum run in soil_surfaces.
                    if (1..=MIN_LEDGE).all(|d| near(left - d)) || (0..MIN_LEDGE).all(|d| near(u + d)) {
                        // A vertical wall ends at a full-width course of earth.
                        // Rounded hills only reveal the floor once cut open.
                        let wall = [left, u - 1].iter().all(|&x| (1..=5).all(|d| t.solid(x, y - d)));
                        self.buried.push((Surface::flat(left, u, y), wall));
                    }
                }
                u += 1;
            }
        }
        // Ignore unused sky above the highest landmark when framing the route.
        let first = t.cells().chunks_exact(t.width as usize).position(|row| row.iter().any(|&m| m != 0)).unwrap_or(0) as i32;
        let top = first.min(lv.spawn.1 - 20).min(lv.exit.y - 15);
        self.sky = (top - 14).max(0) as f32;
    }

    pub(crate) fn rebuild(&mut self, t: &Terrain, lv: &Level) {
        self.ledges.clear();
        let meadow = lv.group == "Meadow";
        let starry = lv.group == "Stardust" || lv.group == "Celestial Citadel";
        if starry {
            // Island silhouettes come from the level polygons. The shader
            // masks the painting to the live soil, including fresh tunnels.
            for shape in &lv.shapes {
                let Form::Poly { points } = &shape.form else { continue };
                if shape.material != Material::Soil || points.len() < 6 {
                    continue;
                }
                let ([left, top], [right, y]) = (points[0], points[1]);
                let height = points.iter().map(|p| p[1] - top).max().unwrap_or(0);
                if top != y || right - left < 40 || height < 10 {
                    continue;
                }
                let uv = Uv::from_pixels(22, 38, 980, 166, 1024, 512);
                let paint = Quad::sprite(
                    Space::World,
                    left as f32,
                    top as f32,
                    (right - left) as f32,
                    height as f32 * 1.03,
                    self.isles,
                    uv,
                    [1.0; 4],
                );
                self.ledges.push(paint.on_soil());
            }
        }
        if !starry {
            for &(s, wall) in &self.buried {
                let paint = |x| (wall || t.get(x, s.y - 1) != Material::Soil) && (0..3).all(|d| t.get(x, s.y + d) == Material::Soil);
                let mut x = s.start;
                while x < s.end {
                    let left = x;
                    while x < s.end && paint(x) {
                        x += 1;
                    }
                    if x > left {
                        self.ledges.push(s.paint(left, x, Band::Earth, 19.0, self.ground, atlas(23, 114, 1040, 117)));
                    }
                    x += 1;
                }
            }
        }
        clip_surfaces(&self.surfaces, t, &mut self.visible);
        for &s in &self.visible {
            let mut s = s;
            let Surface { start: left, end: x, y, .. } = s;
            // Dirt is continuous under a wall or a ramp. The grass
            // ends at the mouth of a tunnel, independently of the soil.
            let mut earth = s;
            for (edge, dir, side) in [(left, -1, 0), (x, 1, 1)] {
                let u = if dir < 0 { edge - 1 } else { edge };
                if t.solid(u, y) && s.bounds[side] == edge as f32 && s.edge(edge).slope.abs() < 0.10 {
                    earth.bounds[side] += dir as f32 * 8.0;
                    if t.get(u, y - 1) == Material::Rock && t.get(u, y - 10) == Material::Rock {
                        s.bounds[side] = earth.bounds[side];
                    }
                }
            }
            let tint = earth_tint(&lv.group);
            // Carry the painted lip a few pixels onto adjoining rock.
            // Each end has a rounded silhouette where the two meet.
            if !starry {
                for (edge, dir) in [(left, -1), (x, 1)] {
                    if s.bounds[if dir < 0 { 0 } else { 1 }] != edge as f32 || s.edge(edge).slope.abs() >= 0.10 {
                        continue;
                    }
                    let u = if dir < 0 { edge - 1 } else { edge };
                    let extent = (0..7)
                        .take_while(|d| {
                            let col = u + d * dir;
                            col >= 0
                                && col < t.width
                                && ((t.get(col, y) == Material::Rock && !t.solid(col, y - 1))
                                    || (0..=10).all(|d| t.get(col, y - d) == Material::Soil))
                        })
                        .count() as f32;
                    if extent < 1.0 {
                        continue;
                    }
                    // The end cap continues the path over adjacent stone.
                    s.bounds[if dir < 0 { 0 } else { 1 }] += dir as f32 * extent;
                    let seam = edge as f32;
                    let top = s.edge(edge).height;
                    let range = if dir < 0 { (seam - extent, seam) } else { (seam, seam + extent) };
                    let shift = s.edge(edge).distance - seam;
                    if t.get(u, y) == Material::Rock {
                        strip(
                            &mut self.ledges,
                            self.ground,
                            Space::World,
                            range,
                            top,
                            169.0,
                            19.0,
                            atlas(23, 114, 1040, 117),
                            tint,
                            Some((seam, shift)),
                        );
                    }
                    if meadow || lv.group == "Caverns" || lv.group == "Glowcap Grove" {
                        strip(
                            &mut self.ledges,
                            self.ground,
                            Space::World,
                            range,
                            top - 6.55,
                            19.25,
                            10.5,
                            turf(),
                            [1.0; 4],
                            Some((seam, shift)),
                        );
                    }
                }
            }
            if !starry {
                self.ledges.push(earth.paint(left, x, Band::Earth, 19.0, self.ground, atlas(23, 114, 1040, 117)));
            }
            let mut paint = |band, height, page, uv| {
                self.ledges.push(s.paint(left, x, band, height, page, uv));
            };
            if starry {
                paint(Band::Gold, 18.5, self.isles, Uv::from_pixels(14, 210, 995, 109, 1024, 512));
            } else if meadow || lv.group == "Caverns" || lv.group == "Glowcap Grove" {
                paint(Band::Grass, 10.5, self.ground, turf());
            }
        }

        // Dress freestanding rock posts, never a wall that has been cut
        // into a different shape by a later level operation.
        for shape in &lv.shapes {
            let Form::Rect { x, y, w, h } = shape.form else { continue };
            if shape.material != Material::Rock || !(8..=26).contains(&w) || h < w || x < 0 || x + w > t.width {
                continue;
            }
            let bottom = (y..y + h)
                .take_while(|&v| (x..x + w).all(|u| t.get(u, v) == Material::Rock) && !t.solid(x - 1, v) && !t.solid(x + w, v))
                .last()
                .map_or(y, |v| v + 1);
            if bottom - y < w || (x..x + w).any(|u| t.solid(u, y - 1)) {
                continue;
            }
            // Keep the engraving at its native aspect ratio. Only the plain
            // masonry above and below it absorbs non-standard wall heights.
            let on_soil = t.get(x - 1, bottom) == Material::Soil || t.get(x + w, bottom) == Material::Soil;
            let foot = (bottom..y + h).take_while(|&v| (x..x + w).all(|u| t.get(u, v) == Material::Rock)).count() as i32;
            let (x, y, w, h) = (x as f32, y as f32, w as f32, (bottom - y) as f32);
            let unit = w / 76.0;
            let count = ((h / unit - 46.0) / 66.0).round().max(1.0) as usize;
            let course = (66.0 * unit).min((h - 0.31 * w) / count as f32);
            let trim = h - course * count as f32;
            let cap = (trim * 0.6).min(unit * 35.0);
            let shelf = on_soil
                && meadow
                && ((6..=19).contains(&foot) || (foot == 0 && (x as i32..(x + w) as i32).all(|u| t.get(u, bottom) == Material::Soil)));
            if shelf {
                // Lay the shelf first. The pedestal overlaps the turf so the
                // top of the strip cannot leave a square cut across the foot.
                let start = x as i32;
                let end = (x + w) as i32;
                let mut base = Surface::flat(start, end, bottom);
                if !t.solid(start - 1, bottom) {
                    base.bounds[0] = x;
                }
                if !t.solid(end, bottom) {
                    base.bounds[1] = x + w;
                }
                if foot > 0 {
                    self.ledges.push(base.paint(start, end, Band::Earth, 19.0, self.ground, atlas(23, 114, 1040, 117)));
                }
                self.ledges.push(base.paint(start, end, Band::Grass, 10.5, self.ground, turf()));
            }
            let mut piece = |top: f32, height: f32, uv: Uv| {
                self.ledges.push(Quad::sprite(
                    Space::World,
                    x - 66.0 * unit + w * 0.5,
                    top,
                    134.0 * unit,
                    height,
                    self.ground,
                    uv,
                    [1.0; 4],
                ));
            };
            for j in 0..count {
                let top = y + cap + course * j as f32;
                piece(top - 0.22, course + 0.4, atlas(54, 264, 134, 66));
            }
            piece(y - 0.65, cap + 0.94, atlas(54, 233, 134, 32));
            let sill = trim - cap;
            piece(y + h - sill - 0.3, sill + 0.65, atlas(54, 329, 134, 20));
            if !shelf && foot > 0 {
                // A broad, low plinth overlaps the supporting rock course.
                let base = bottom as f32;
                self.ledges.push(Quad::sprite(
                    Space::World,
                    x - 11.0 * unit,
                    base - 1.0 * unit,
                    w + 22.0 * unit,
                    23.0 * unit,
                    self.ground,
                    atlas(74, 235, 93, 29),
                    [0.72, 0.72, 0.83, 1.0],
                ));
                self.ledges.push(Quad::sprite(
                    Space::World,
                    x - 0.38 * w,
                    base - 0.42 * w,
                    0.73 * w,
                    0.43 * w,
                    self.ground,
                    atlas(270, 240, 180, 103),
                    [1.0; 4],
                ));
            }
        }
    }

    /// The title and gameplay sample exactly the same two strips.
    pub(crate) fn title_ground(&self, q: &mut Vec<Quad>, width: f32, height: f32, y: f32) {
        let unit = (height - y) / 18.0;
        q.push(Quad::new(Space::Screen, 0.0, y, width, height - y, [0.18, 0.09, 0.15, 1.0]));
        strip(q, self.ground, Space::Screen, (0.0, width), y, 178.0 * unit, 19.0 * unit, atlas(23, 114, 1040, 117), [1.0; 4], None);
        strip(q, self.ground, Space::Screen, (0.0, width), y - 4.8 * unit, 14.5 * unit, 8.0 * unit, turf(), [1.0; 4], None);
        for i in 0..10 {
            let size = unit * (7.0 + (i * 17 % 6) as f32);
            let x = width * (i as f32 + 0.2 + (i * 7 % 5) as f32 * 0.12) / 10.0;
            self.flowers(q, Space::Screen, x, y, size, i % 2 == 0);
        }
    }

    pub(crate) fn flowers(&self, q: &mut Vec<Quad>, space: Space, x: f32, y: f32, w: f32, white: bool) {
        let uv = if white { atlas(528, 244, 168, 98) } else { atlas(270, 240, 180, 103) };
        q.push(Quad::sprite(space, x - w * 0.5, y - w * 0.49, w, w * 0.58, self.ground, uv, [1.0; 4]));
    }

    pub(crate) fn dig(&mut self, x: i32, y: i32, time: f64) {
        if let Some(s) = self.shafts.iter_mut().find(|s| s.x == x && s.bottom == y) {
            s.bottom += 1;
            s.last = time;
        } else {
            self.shafts.push(Shaft { x, top: y, bottom: y + 1, last: time });
        }
    }
}

fn earth_tint(group: &str) -> [f32; 4] {
    match group {
        "Frostfall" => [0.66, 0.84, 1.0, 1.0],
        "Caverns" | "Glowcap Grove" => [0.82, 0.72, 1.0, 1.0],
        "Emberforge" => [1.0, 0.63, 0.52, 1.0],
        _ => [1.0; 4],
    }
}

// Trace the uncut terrain once. The length along the crest and the tangent
// at each boundary must be identical on both sides, even after excavation.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Edge {
    height: f32,
    slope: f32,
    distance: f32,
}

#[derive(Clone, Copy, Debug)]
struct Surface {
    start: i32,
    end: i32,
    y: i32,
    left: Edge,
    right: Edge,
    bounds: [f32; 2],
}

impl Surface {
    fn flat(start: i32, end: i32, y: i32) -> Self {
        let edge = |x: i32| Edge { height: y as f32, slope: 0.0, distance: x as f32 };
        Self { start, end, y, left: edge(start), right: edge(end), bounds: [start as f32 - 12.0, end as f32 + 12.0] }
    }
    // Only truly flat spans are batched, so new cut edges are horizontal.
    fn edge(&self, x: i32) -> Edge {
        if x == self.end { self.right } else { Edge { distance: self.left.distance + (x - self.start) as f32, ..self.left } }
    }

    fn paint(self, start: i32, end: i32, band: Band, height: f32, page: Page, uv: Uv) -> Quad {
        let (a, b) = (self.edge(start), self.edge(end));
        Quad::surface(
            band,
            page,
            uv,
            [start as f32, a.height],
            [(end - start) as f32, b.height - a.height],
            height,
            [a.distance, b.distance],
            [a.slope, b.slope],
            self.bounds,
        )
    }
}

// Recompute path ends at cuts, keeping the original UVs and tangents. An
// end can occur in the middle of a flat span or across multiple sloped spans.
fn clip_surfaces(surfaces: &[Surface], t: &Terrain, out: &mut Vec<Surface>) {
    out.clear();
    let mut first = 0;
    for &s in surfaces {
        let mut x = s.start;
        let live = |u| (0..3).all(|d| t.get(u, s.y + d) == Material::Soil);
        while x < s.end {
            let start = x;
            while x < s.end && live(x) {
                x += 1;
            }
            if x > start {
                let left = s.edge(start);
                if out.last().is_none_or(|prev| prev.end != start || prev.right != left) {
                    finish_path(&mut out[first..]);
                    first = out.len();
                }
                out.push(Surface { start, end: x, left, right: s.edge(x), ..s });
            }
            x += 1;
        }
    }
    finish_path(&mut out[first..]);
}

fn finish_path(path: &mut [Surface]) {
    let (Some(a), Some(b)) = (path.first(), path.last()) else { return };
    let bounds = [a.start as f32, b.end as f32];
    for s in path {
        s.bounds = bounds;
    }
}

fn top_near(t: &Terrain, x: i32, y: i32) -> Option<i32> {
    let top = |u, v| t.get(u, v) == Material::Soil && !t.solid(u, v - 1);
    if let Some(v) = [0, -1, 1, -2, 2, -3, 3, -4, 4].into_iter().map(|d| y + d).find(|&v| top(x, v)) {
        return Some(v);
    }
    // Overlapping ellipses can climb more than four pixels in one column.
    // Only bridge a large step when both neighbours continue the incline.
    // Straight walls and separate ledges must keep distinct end caps.
    for sign in [-1, 1] {
        if !(1..=6).any(|d| top(x - 2, y - sign * d)) {
            continue;
        }
        for delta in 5..=20 {
            let next = y + sign * delta;
            if top(x, next)
                && (1..=6).any(|d| top(x + 1, next + sign * d))
                && (0..delta).all(|d| t.solid(if sign < 0 { x } else { x - 1 }, y.min(next) + d))
            {
                return Some(next);
            }
        }
    }
    None
}

fn trace(spans: &mut Vec<Surface>, start: i32, rows: &[i32]) {
    // A symmetric tent filter removes individual pixel steps. Use a wider
    // baseline for the tangent so the painted detail turns gradually.
    let n = rows.len();
    let row = |j: isize| rows[j.clamp(0, n as isize - 1) as usize] as f32;
    let profile = |j: isize| (0..4).map(|k| (row(j - 1 - k) + row(j + k)) * (4 - k) as f32).sum::<f32>() / 20.0;
    let edge = |j: isize| {
        let slope = (profile(j + 3) - profile(j - 3)) / 6.0;
        Edge { height: profile(j), slope: slope.clamp(-4.0, 4.0), distance: 0.0 }
    };
    let mut left = Edge { distance: start as f32, ..edge(0) };
    for (j, &y) in rows.iter().enumerate() {
        let x = start + j as i32;
        let mut right = edge(j as isize + 1);
        right.distance = left.distance + 1.0_f32.hypot(right.height - left.height);
        if let Some(last) = spans.last_mut()
            && last.y == y
            && last.end == x
            && last.right == left
            && last.left.height == left.height
            && left.height == right.height
            && last.left.slope == 0.0
            && left.slope == 0.0
            && right.slope == 0.0
        {
            last.end += 1;
            last.right = right;
        } else {
            spans.push(Surface { start: x, end: x + 1, y, left, right, bounds: [start as f32, (start + rows.len() as i32) as f32] });
        }
        left = right;
    }
}

fn soil_surfaces(t: &Terrain) -> Vec<Surface> {
    let mut spans = Vec::new();
    let mut rows = Vec::new();
    let index = |x: i32, y: i32| (y * t.width + x) as usize;
    let mut seen = vec![false; t.cells().len()];
    for x in 0..t.width {
        for y in 0..t.height {
            if t.get(x, y) != Material::Soil || seen[index(x, y)] || t.solid(x, y - 1) {
                continue;
            }
            rows.clear();
            let mut v = y;
            for u in x..t.width {
                let Some(next) = top_near(t, u, v) else { break };
                if seen[index(u, next)] {
                    break;
                }
                seen[index(u, next)] = true;
                rows.push(next);
                v = next;
            }
            // Do not dress isolated pixels on the vertical ends of ellipses.
            if rows.len() >= MIN_LEDGE as usize {
                trace(&mut spans, x, &rows);
            }
        }
    }
    spans
}

// Mirror alternate tiles to keep the color continuous across joins.
#[allow(clippy::too_many_arguments)]
fn strip(
    q: &mut Vec<Quad>,
    page: Page,
    space: Space,
    (mut x, end): (f32, f32),
    y: f32,
    period: f32,
    height: f32,
    src: Uv,
    tint: [f32; 4],
    join: Option<(f32, f32)>,
) {
    let phase = join.map_or(0.0, |(_, shift)| shift);
    while x < end {
        let tile = ((x + phase) / period).floor();
        let right = ((tile + 1.0) * period - phase).min(end);
        if right <= x {
            break;
        }
        let uv = if tile as i32 % 2 == 0 { src } else { src.flipped_x() };
        let u = |p: f32| uv.u0 + ((p + phase) / period - tile) * (uv.u1 - uv.u0);
        let frame = Uv { u0: u(x), u1: u(right), ..uv };
        let sprite = Quad::sprite(space, x, y, right - x, height, page, frame, tint);
        q.push(if let Some((edge, _)) = join { sprite.end_cap(edge) } else { sprite });
        x = right;
    }
}

pub(crate) struct Shaft {
    x: i32,
    top: i32,
    bottom: i32,
    last: f64,
}

impl Game {
    pub(crate) fn draw_shaft_dust(&self, q: &mut Vec<Quad>) {
        use sim::walker::DIG_REACH;
        let t = &self.world.terrain;
        for s in &self.landscape.shafts {
            let age = (self.time - s.last) as f32;
            let x = (s.x - DIG_REACH) as f32;
            let w = (2 * DIG_REACH + 1) as f32;
            let cut = (s.bottom - s.top) as f32;
            if t.solid(s.x, s.top) {
                continue;
            }
            let fall = (s.bottom..t.height).take_while(|&y| !t.solid(s.x, y)).count() as f32;
            let passing = self.world.walkers.iter().any(|w| {
                matches!(w.state, sim::State::Falling { .. })
                    && (w.x - s.x).abs() <= DIG_REACH
                    && (s.top..s.bottom + fall as i32).contains(&w.y)
            });
            let fade = if passing { 1.0 } else { (1.0 - age / 1.65).max(0.0) };
            let depth = cut + fall;
            q.push(Quad::shaft(x, s.top as f32, w, depth, cut));
            if fade <= 0.0 || self.settings.reduce_motion {
                continue;
            }
            for i in 0..11 {
                let u = (self.portal_time as f32 * 1.35 + i as f32 * 0.381).fract();
                let xx = x + 0.9 + (i * 13 % 11) as f32 * (w - 1.8) / 11.0;
                let yy = s.top as f32 + u * u * depth;
                let a = fade * u * (1.0 - u) * 3.95;
                if i % 3 == 0 {
                    if !passing {
                        continue;
                    }
                    let len = (depth * 0.08).min(3.8).min(yy - s.top as f32).max(0.01);
                    q.push(Quad::rounded(Space::World, xx, yy - len, 0.17, len, 0.085, [1.0, 0.86, 0.73, a * 0.39]));
                } else {
                    let r = 0.25 + 0.11 * (i % 4) as f32;
                    q.push(Quad::rounded(Space::World, xx - r, yy - r, r * 2.0, r * 2.0, r, [0.22, 0.09, 0.13, a]));
                    q.push(Quad::rounded(Space::World, xx - r * 0.75, yy - r * 0.87, r * 1.4, r * 1.2, r * 0.6, [0.8, 0.42, 0.16, a]));
                }
            }
        }
    }

    /// The nearest leaves track the camera faster than the hills. Only the
    /// outer bands are drawn so the action stays unobscured on short screens.
    pub(crate) fn draw_foreground(&self, q: &mut Vec<Quad>, cam: Option<&Camera>) {
        let (w, h) = self.renderer.size();
        let (w, h) = (w as f32, h as f32);
        let shift = cam.filter(|_| !self.settings.reduce_motion).map_or(0.0, |c| {
            let center = c.origin[0] + w * 0.5 / c.zoom;
            (center / c.world[0] - 0.5).clamp(-0.5, 0.5) * w * 0.09
        });
        let theme = self.scenery.unwrap_or(0);
        let art = &self.landscape;
        let left = -w * 0.05 - shift;
        if matches!(theme, 2 | 7) {
            let tint = if theme == 2 { [1.0; 4] } else { [1.0, 0.93, 0.85, 0.86] };
            let uv = Uv { v0: 0.64, ..Uv::FULL };
            q.push(Quad::sprite(Space::Screen, left, h * 0.73, w * 1.10, h * 0.27, art.isles, uv, tint).defocused());
            return;
        }
        let (page, palette) = match theme {
            0 => (art.border, [1.0; 4]),
            1 => (art.cave, [1.0; 4]),
            3 => (art.cave, [0.94, 0.84, 1.0, 1.0]),
            5 => (art.border, [0.76, 0.89, 1.0, 0.87]),
            6 => (art.cave, [1.0, 0.54, 0.40, 0.95]),
            _ => (art.cave, [0.91, 0.77, 0.73, 0.67]),
        };
        let top = Uv { v1: 0.4, ..Uv::FULL };
        let bottom = Uv { v0: 0.66, ..Uv::FULL };
        let foot = if cam.is_none() {
            h * 0.195
        } else if page == art.cave {
            h * 0.31
        } else {
            h * 0.26
        };
        q.push(Quad::sprite(Space::Screen, left, 0.0, w * 1.10, h * 0.31, page, top, palette).defocused());
        q.push(Quad::sprite(Space::Screen, left, h - foot, w * 1.10, foot, page, bottom, palette).defocused());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::Rect;

    #[test]
    fn slope_edges_share_height_tangent_and_distance() {
        let mut t = Terrain::new(64, 100);
        for x in 0..64 {
            t.fill(Rect::new(x, 10 + x, 1, 100), Material::Soil);
        }
        let path = soil_surfaces(&t);
        for pair in path.windows(2) {
            assert_eq!(pair[0].right, pair[1].left);
        }
        let a = path[10].left;
        let b = path[50].left;
        assert!((a.slope - 1.0).abs() < 0.001);
        assert!((b.distance - a.distance - 40.0 * 2.0_f32.sqrt()).abs() < 0.001);
    }

    #[test]
    fn a_shaft_on_a_steep_slope_gets_two_whole_edges() {
        let mut t = Terrain::new(50, 100);
        for x in 0..50 {
            let y = 10 + x + if x >= 25 { 10 } else { 0 };
            t.fill(Rect::new(x, y, 1, 100), Material::Soil);
        }
        let path = soil_surfaces(&t);
        assert!(path.iter().all(|s| s.bounds == [0.0, 50.0]));
        for y in 30..55 {
            t.dig_row(21, 29, y);
        }
        let mut visible = Vec::new();
        clip_surfaces(&path, &t, &mut visible);
        assert!(visible.iter().any(|s| s.end == 21));
        assert!(visible.iter().any(|s| s.start == 30));
        for s in visible {
            assert_eq!(s.bounds, if s.start < 21 { [0.0, 21.0] } else { [30.0, 50.0] });
        }
    }

    #[test]
    fn cut_clips_the_original_paint_without_sliding_or_regrowing() {
        let mut t = Terrain::new(100, 60);
        t.fill(Rect::new(0, 20, 100, 25), Material::Soil);
        let mut lv = Level::first_slice();
        lv.group = "Meadow".into();
        lv.shapes.clear();
        let mut art = Landscape::default();
        art.reset(&t, &lv);
        for y in 20..28 {
            t.dig_row(41, 49, y);
        }
        art.rebuild(&t, &lv);
        assert_eq!(art.ledges.len(), 4);
        for q in &art.ledges {
            assert!(q.pos[0] + q.size[0] <= 41.0 || q.pos[0] >= 50.0);
            assert_eq!(q.pos[1], 20.0);
            assert_eq!(q.color[0], q.pos[0]);
        }
    }
}

#[cfg(test)]
mod scenarios;
