//! Pixel terrain. One byte per pixel holds the material.

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Material {
    Air = 0,
    /// Diggable.
    Soil = 1,
    /// Indestructible.
    Rock = 2,
    /// Laid by ramp builders. Diggable.
    Plank = 3,
    /// Left by freezers. Diggable.
    Crystal = 4,
}

impl Material {
    pub fn diggable(self) -> bool {
        matches!(self, Material::Soil | Material::Plank | Material::Crystal)
    }

    pub fn from_u8(v: u8) -> Material {
        match v {
            1 => Material::Soil,
            2 => Material::Rock,
            3 => Material::Plank,
            4 => Material::Crystal,
            _ => Material::Air,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }

    pub fn union(&self, o: &Rect) -> Rect {
        let x0 = self.x.min(o.x);
        let y0 = self.y.min(o.y);
        let x1 = (self.x + self.w).max(o.x + o.w);
        let y1 = (self.y + self.h).max(o.y + o.h);
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    pub fn clip(&self, w: i32, h: i32) -> Option<Rect> {
        let x0 = self.x.max(0);
        let y0 = self.y.max(0);
        let x1 = (self.x + self.w).min(w);
        let y1 = (self.y + self.h).min(h);
        (x1 > x0 && y1 > y0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
    }
}

#[derive(Clone)]
pub struct Terrain {
    pub width: i32,
    pub height: i32,
    cells: Vec<u8>,
    dirty: Option<Rect>,
}

impl Terrain {
    pub fn new(width: i32, height: i32) -> Self {
        Self {
            width,
            height,
            cells: vec![Material::Air as u8; (width * height) as usize],
            dirty: Some(Rect::new(0, 0, width, height)),
        }
    }

    pub fn cells(&self) -> &[u8] {
        &self.cells
    }

    pub fn get(&self, x: i32, y: i32) -> Material {
        if y < 0 || y >= self.height {
            return Material::Air; // open top and bottom, also above the side walls
        }
        if x < 0 || x >= self.width {
            return Material::Rock; // side borders act as walls
        }
        Material::from_u8(self.cells[(y * self.width + x) as usize])
    }

    pub fn solid(&self, x: i32, y: i32) -> bool {
        self.get(x, y) != Material::Air
    }

    pub fn fill(&mut self, r: Rect, m: Material) {
        let Some(r) = r.clip(self.width, self.height) else { return };
        for y in r.y..r.y + r.h {
            let row = (y * self.width) as usize;
            self.cells[row + r.x as usize..row + (r.x + r.w) as usize].fill(m as u8);
        }
        self.mark(r);
    }

    pub fn fill_ellipse(&mut self, cx: i32, cy: i32, rx: i32, ry: i32, m: Material) {
        if rx <= 0 || ry <= 0 {
            return;
        }
        let (rx2, ry2) = (rx as i64 * rx as i64, ry as i64 * ry as i64);
        for y in (cy - ry).max(0)..=(cy + ry).min(self.height - 1) {
            let dy = (y - cy) as i64;
            for x in (cx - rx).max(0)..=(cx + rx).min(self.width - 1) {
                let dx = (x - cx) as i64;
                if dx * dx * ry2 + dy * dy * rx2 <= rx2 * ry2 {
                    self.cells[(y * self.width + x) as usize] = m as u8;
                }
            }
        }
        self.mark(Rect::new(cx - rx, cy - ry, 2 * rx + 1, 2 * ry + 1).clip(self.width, self.height).unwrap_or_default());
    }

    /// Fills a closed polygon, sampling pixel centers (even-odd rule). Integer math only: pixel
    /// (x, y) is filled when its center (x + 1/2, y + 1/2) lies between a pair of edge crossings,
    /// edges included.
    pub fn fill_poly(&mut self, pts: &[[i32; 2]], m: Material) {
        if pts.len() < 3 {
            return;
        }
        let x0 = pts.iter().map(|p| p[0]).min().unwrap().max(0);
        let x1 = pts.iter().map(|p| p[0]).max().unwrap().min(self.width - 1);
        let y0 = pts.iter().map(|p| p[1]).min().unwrap().max(0);
        let y1 = pts.iter().map(|p| p[1]).max().unwrap().min(self.height - 1);
        // crossings as fractions num / den (den > 0) of X - 1/2, where X is the crossing x at y + 1/2
        let mut xs: Vec<(i64, i64)> = Vec::new();
        for y in y0..=y1 {
            xs.clear();
            for i in 0..pts.len() {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                if (a[1] <= y) != (b[1] <= y) {
                    let (ax, ay, bx, by) = (a[0] as i64, a[1] as i64, b[0] as i64, b[1] as i64);
                    let d = by - ay;
                    let mut num = 2 * ax * d + (2 * y as i64 + 1 - 2 * ay) * (bx - ax) - d;
                    let mut den = 2 * d;
                    if den < 0 {
                        num = -num;
                        den = -den;
                    }
                    xs.push((num, den));
                }
            }
            xs.sort_by(|p, q| (p.0 * q.1).cmp(&(q.0 * p.1)));
            for (&(na, da), &(nb, db)) in xs.iter().step_by(2).zip(xs.iter().skip(1).step_by(2)) {
                let xa = (-((-na).div_euclid(da))).max(x0 as i64) as i32;
                let xb = nb.div_euclid(db).min(x1 as i64) as i32;
                for x in xa..=xb {
                    self.cells[(y * self.width + x) as usize] = m as u8;
                }
            }
        }
        if x1 >= x0 && y1 >= y0 {
            self.mark(Rect::new(x0, y0, x1 - x0 + 1, y1 - y0 + 1));
        }
    }

    /// Fills air pixels in row `y` from `x0` to `x1` inclusive with `m`.
    pub fn place_row(&mut self, x0: i32, x1: i32, y: i32, m: Material) {
        if y < 0 || y >= self.height {
            return;
        }
        let (a, b) = (x0.max(0), x1.min(self.width - 1));
        if a > b {
            return;
        }
        for x in a..=b {
            let c = &mut self.cells[(y * self.width + x) as usize];
            if *c == Material::Air as u8 {
                *c = m as u8;
            }
        }
        self.mark(Rect::new(a, y, b - a + 1, 1));
    }

    /// Clears diggable pixels in row `y` from `x0` to `x1` inclusive. Returns the number removed.
    pub fn dig_row(&mut self, x0: i32, x1: i32, y: i32) -> u32 {
        if y < 0 || y >= self.height {
            return 0;
        }
        let (a, b) = (x0.max(0), x1.min(self.width - 1));
        let mut n = 0;
        for x in a..=b {
            let c = &mut self.cells[(y * self.width + x) as usize];
            if Material::from_u8(*c).diggable() {
                *c = Material::Air as u8;
                n += 1;
            }
        }
        if n > 0 {
            self.mark(Rect::new(a, y, b - a + 1, 1));
        }
        n
    }

    fn mark(&mut self, r: Rect) {
        self.dirty = Some(match self.dirty {
            Some(d) => d.union(&r),
            None => r,
        });
    }

    /// Returns and clears the region changed since the last call.
    pub fn take_dirty(&mut self) -> Option<Rect> {
        self.dirty.take()
    }
}
