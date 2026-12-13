//! Level description and its JSON file format. Terrain is painted from shapes in order, so later shapes win.

use serde::{Deserialize, Serialize};

use crate::terrain::{Material, Rect, Terrain};
use crate::walker::Job;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Form {
    Rect { x: i32, y: i32, w: i32, h: i32 },
    Ellipse { cx: i32, cy: i32, rx: i32, ry: i32 },
    /// Closed polygon, points in order.
    Poly { points: Vec<[i32; 2]> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    #[serde(flatten)]
    pub form: Form,
    pub material: Material,
}

impl Shape {
    pub fn rect(r: Rect, material: Material) -> Self {
        Shape { form: Form::Rect { x: r.x, y: r.y, w: r.w, h: r.h }, material }
    }
}

/// One step of a level's intended solution: give `job` to the first walker whose feet come
/// within `tol` pixels of (x, y), walking in `dir` when set; or with `release`, release the
/// stopper there. Steps fire in order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<Job>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub release: bool,
    pub x: i32,
    pub y: i32,
    #[serde(default = "default_tol")]
    pub tol: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir: Option<i32>,
    /// Do not fire before this tick.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<u64>,
    /// The step only works at this exact spot. Level tests skip the tolerance check for it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exact: bool,
    /// The level is still won without this step. Level tests skip the needed-step check for it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spare: bool,
}

fn default_tol() -> i32 {
    2
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Level {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hint: String,
    /// Name of the chapter the level belongs to.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    pub width: i32,
    pub height: i32,
    pub spawn: (i32, i32),
    /// Direction new walkers face: 1 right, -1 left.
    #[serde(default = "default_dir")]
    pub spawn_dir: i32,
    pub exit: Rect,
    pub walker_count: u32,
    pub quota: u32,
    pub spawn_interval: u32,
    #[serde(rename = "jobs", with = "jobs_map")]
    pub job_stock: [u32; Job::COUNT],
    pub shapes: Vec<Shape>,
    /// Walkers whose feet enter these areas are lost.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub water: Vec<Rect>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub solution: Vec<Step>,
    /// A teaching level that one job may win. Level tests allow this only near the start.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tutorial: bool,
}

fn default_dir() -> i32 {
    1
}

impl Level {
    pub fn from_json(json: &str) -> Result<Level, String> {
        let lv: Level = serde_json::from_str(json).map_err(|e| format!("level json: {e}"))?;
        lv.validate()?;
        Ok(lv)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("level serializes")
    }

    pub fn validate(&self) -> Result<(), String> {
        let err = |m: &str| Err(format!("level {:?}: {m}", self.name));
        if !(16..=4096).contains(&self.width) || !(16..=4096).contains(&self.height) {
            return err("size must be 16..=4096 on each side");
        }
        if !Rect::new(0, 0, self.width, self.height).contains(self.spawn.0, self.spawn.1) {
            return err("spawn is outside the level");
        }
        if self.spawn_dir != 1 && self.spawn_dir != -1 {
            return err("spawn_dir must be 1 or -1");
        }
        if self.walker_count == 0 || self.quota > self.walker_count {
            return err("need at least one walker and quota <= walker_count");
        }
        if self.spawn_interval == 0 {
            return err("spawn_interval must be at least 1");
        }
        if self.exit.w <= 0 || self.exit.h <= 0 {
            return err("exit must have a size");
        }
        Ok(())
    }

    pub fn build_terrain(&self) -> Terrain {
        let mut t = Terrain::new(self.width, self.height);
        for s in &self.shapes {
            match &s.form {
                Form::Rect { x, y, w, h } => t.fill(Rect::new(*x, *y, *w, *h), s.material),
                Form::Ellipse { cx, cy, rx, ry } => t.fill_ellipse(*cx, *cy, *rx, *ry, s.material),
                Form::Poly { points } => t.fill_poly(points, s.material),
            }
        }
        t
    }

    /// Built-in level used when no level files are found.
    pub fn first_slice() -> Level {
        let s = |x, y, w, h, m| Shape::rect(Rect::new(x, y, w, h), m);
        use Material::*;
        Level {
            name: "First Steps".into(),
            hint: String::new(),
            group: String::new(),
            width: 480,
            height: 240,
            spawn: (60, 40),
            spawn_dir: 1,
            exit: Rect::new(420, 130, 20, 20),
            walker_count: 20,
            quota: 10,
            spawn_interval: 45,
            job_stock: [2, 2, 5, 3, 3, 2, 3, 2],
            shapes: vec![
                s(0, 150, 480, 90, Soil),
                s(240, 147, 30, 3, Soil),
                s(20, 80, 280, 20, Soil),
                s(130, 96, 50, 4, Rock),
                s(8, 40, 12, 60, Rock),
                s(300, 40, 12, 60, Rock),
            ],
            water: Vec::new(),
            solution: Vec::new(),
            tutorial: false,
        }
    }
}

mod jobs_map {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serializer};

    use crate::walker::Job;

    pub fn serialize<S: Serializer>(stock: &[u32; Job::COUNT], s: S) -> Result<S::Ok, S::Error> {
        let map: BTreeMap<&str, u32> =
            Job::ALL.iter().filter(|j| stock[**j as usize] > 0).map(|j| (j.key(), stock[*j as usize])).collect();
        s.collect_map(map)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u32; Job::COUNT], D::Error> {
        let map = BTreeMap::<String, u32>::deserialize(d)?;
        let mut out = [0; Job::COUNT];
        for (k, v) in map {
            let job = Job::ALL
                .iter()
                .find(|j| j.key() == k)
                .ok_or_else(|| serde::de::Error::custom(format!("unknown job {k:?}")))?;
            out[*job as usize] = v;
        }
        Ok(out)
    }
}
