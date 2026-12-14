//! Sprite atlas loading (TexturePacker-style JSON hash plus animations and playback) and drawing.

use std::collections::HashMap;

use render::{Filter, Page, Quad, Renderer, Space, Uv};
use serde::Deserialize;

#[derive(Deserialize)]
struct Wh {
    w: f32,
    h: f32,
}

#[derive(Deserialize)]
struct Xywh {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

#[derive(Deserialize)]
struct Xy {
    x: f32,
    y: f32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FrameEntry {
    frame: Xywh,
    #[serde(default)]
    rotated: bool,
    sprite_source_size: Xywh,
    source_size: Wh,
    anchor: Option<Xy>,
    pivot: Option<Xy>,
}

#[derive(Deserialize)]
struct Playback {
    fps: f32,
    #[serde(default, rename = "loop")]
    looping: bool,
    loop_start: Option<usize>,
    loop_end_inclusive: Option<usize>,
    world_size: Option<Wh>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Meta {
    size: Wh,
    body_height: f32,
    units_per_body: f32,
    tick_rate: Option<f32>,
    /// File name of the page image, next to the json.
    image: Option<String>,
}

#[derive(Deserialize)]
struct AtlasFile {
    frames: HashMap<String, FrameEntry>,
    animations: HashMap<String, Vec<String>>,
    #[serde(default)]
    playback: HashMap<String, Playback>,
    #[serde(default)]
    icons: HashMap<String, String>,
    meta: Meta,
}

/// One frame, in source pixels relative to the frame anchor.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub page: Page,
    pub uv: Uv,
    /// Left and top of the drawn pixels relative to the anchor, in source pixels.
    pub off_x: f32,
    pub off_y: f32,
    pub w: f32,
    pub h: f32,
    /// Visible pixel bounds (left, top, right, bottom) relative to the anchor, in source pixels.
    pub hit: [f32; 4],
}

#[derive(Debug)]
pub struct Anim {
    pub frames: Vec<Frame>,
    pub fps: f32,
    pub looping: bool,
    /// Inclusive frame range repeated after the first pass, for intro-then-loop animations.
    pub loop_range: Option<(usize, usize)>,
    /// World units per source pixel.
    pub scale: f32,
}

impl Anim {
    /// Frame index after `ticks` simulation ticks.
    pub fn index_at(&self, ticks: u32, tick_rate: f32) -> usize {
        let n = self.frames.len();
        let t = (ticks as f32 * self.fps / tick_rate) as usize;
        if self.looping {
            t % n
        } else if let Some((a, b)) = self.loop_range.filter(|&(a, b)| a <= b && b < n) {
            if t <= b { t } else { a + (t - a) % (b - a + 1) }
        } else {
            t.min(n - 1)
        }
    }

    /// Plays once and stops on the last frame; true once that frame is reached.
    pub fn finished_at(&self, ticks: u32, tick_rate: f32) -> bool {
        !self.looping && (ticks as f32 * self.fps / tick_rate) as usize >= self.frames.len() - 1
    }
}

pub struct Sprites {
    pub anims: HashMap<String, Anim>,
    pub icons: HashMap<String, Frame>,
    pub tick_rate: f32,
    pub body_scale: f32,
}

impl Sprites {
    /// Image file name a page json refers to, so shells can find the png.
    pub fn page_image(json: &str) -> Result<String, String> {
        let file: AtlasFile = serde_json::from_str(json).map_err(|e| format!("atlas json: {e}"))?;
        file.meta.image.ok_or_else(|| "atlas json has no meta.image".to_string())
    }

    /// Loads one or more atlas pages, each a (json, png bytes) pair. Animations may not span pages.
    pub fn load(renderer: &mut Renderer, pages: &[(&str, &[u8])]) -> Result<Self, String> {
        let mut me = Self { anims: HashMap::new(), icons: HashMap::new(), tick_rate: sim::TICK_RATE as f32, body_scale: 1.0 };
        if pages.is_empty() {
            return Err("no atlas pages".into());
        }
        for (i, (json, png)) in pages.iter().enumerate() {
            me.add_page(renderer, json, png).map_err(|e| format!("atlas page {i}: {e}"))?;
        }
        Ok(me)
    }

    fn add_page(&mut self, renderer: &mut Renderer, json: &str, png_bytes: &[u8]) -> Result<(), String> {
        let file: AtlasFile = serde_json::from_str(json).map_err(|e| format!("atlas json: {e}"))?;
        let (rgba, pw, ph) = decode_png(png_bytes)?;
        if (pw as f32, ph as f32) != (file.meta.size.w, file.meta.size.h) {
            return Err(format!(
                "atlas image is {pw}x{ph} but json says {}x{}",
                file.meta.size.w, file.meta.size.h
            ));
        }
        let page = renderer.add_atlas_page(&rgba, pw, ph, Filter::Linear)?;
        let body_scale = file.meta.units_per_body / file.meta.body_height;
        self.body_scale = body_scale;
        self.tick_rate = file.meta.tick_rate.unwrap_or(sim::TICK_RATE as f32);

        let frame = |name: &str| -> Result<Frame, String> {
            let f = file.frames.get(name).ok_or_else(|| format!("atlas has no frame {name}"))?;
            if f.rotated {
                return Err(format!("frame {name} is rotated; export without rotation"));
            }
            let (ax, ay) = match (&f.anchor, &f.pivot) {
                (Some(a), _) => (a.x, a.y),
                (None, Some(p)) => (p.x * f.source_size.w, p.y * f.source_size.h),
                (None, None) => (f.source_size.w * 0.5, f.source_size.h),
            };
            let hit = opaque_bounds(&rgba, pw, &f.frame)
                .map(|[l, t, r, b]| {
                    let (ox, oy) = (f.sprite_source_size.x - ax, f.sprite_source_size.y - ay);
                    [l + ox, t + oy, r + ox, b + oy]
                })
                .unwrap_or([0.0; 4]);
            Ok(Frame {
                hit,
                page,
                uv: Uv::from_pixels(f.frame.x as u32, f.frame.y as u32, f.frame.w as u32, f.frame.h as u32, pw, ph),
                off_x: f.sprite_source_size.x - ax,
                off_y: f.sprite_source_size.y - ay,
                w: f.frame.w,
                h: f.frame.h,
            })
        };

        for (id, names) in &file.animations {
            if names.is_empty() {
                continue;
            }
            let frames = names.iter().map(|n| frame(n)).collect::<Result<Vec<_>, _>>()?;
            let pb = file.playback.get(id);
            let src_w = file.frames[&names[0]].source_size.w;
            let scale = match pb.and_then(|p| p.world_size.as_ref()) {
                Some(ws) => ws.w / src_w,
                None => body_scale,
            };
            self.anims.insert(
                id.clone(),
                Anim {
                    frames,
                    fps: pb.map_or(12.0, |p| p.fps.max(0.0)),
                    looping: pb.is_some_and(|p| p.looping),
                    loop_range: pb.and_then(|p| Some((p.loop_start?, p.loop_end_inclusive?))),
                    scale,
                },
            );
        }
        for (k, v) in &file.icons {
            self.icons.insert(k.clone(), frame(v)?);
        }
        Ok(())
    }

    pub fn anim(&self, id: &str) -> Option<&Anim> {
        self.anims.get(id)
    }

    /// Draws animation `id` with its anchor at world point (x, y). Returns false if the id is unknown.
    pub fn draw(&self, out: &mut Vec<Quad>, id: &str, ticks: u32, x: f32, y: f32, flip: bool) -> bool {
        let Some(a) = self.anims.get(id) else { return false };
        let f = &a.frames[a.index_at(ticks, self.tick_rate)];
        push_frame(out, Space::World, f, a.scale, x, y, flip);
        true
    }
}

impl Sprites {
    /// World-space visible bounds (left, top, right, bottom) of animation `id` at anchor (x, y).
    pub fn hit_rect(&self, id: &str, ticks: u32, x: f32, y: f32, flip: bool) -> Option<[f32; 4]> {
        let a = self.anims.get(id)?;
        let f = &a.frames[a.index_at(ticks, self.tick_rate)];
        let [l, t, r, b] = f.hit;
        let (l, r) = if flip { (-r, -l) } else { (l, r) };
        Some([x + l * a.scale, y + t * a.scale, x + r * a.scale, y + b * a.scale])
    }
}

/// Bounds of pixels with alpha above a threshold inside `r`, relative to `r`'s top-left.
fn opaque_bounds(rgba: &[u8], page_w: u32, r: &Xywh) -> Option<[f32; 4]> {
    let (x0, y0, w, h) = (r.x as usize, r.y as usize, r.w as usize, r.h as usize);
    let (mut l, mut t, mut rr, mut b) = (usize::MAX, usize::MAX, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if rgba[((y0 + y) * page_w as usize + x0 + x) * 4 + 3] > 40 {
                l = l.min(x);
                t = t.min(y);
                rr = rr.max(x + 1);
                b = b.max(y + 1);
            }
        }
    }
    (l != usize::MAX).then(|| [l as f32, t as f32, rr as f32, b as f32])
}

/// Pushes one frame with its anchor at (x, y), `scale` units per source pixel.
pub fn push_frame(out: &mut Vec<Quad>, space: Space, f: &Frame, scale: f32, x: f32, y: f32, flip: bool) {
    let (left, uv) = if flip { (-(f.off_x + f.w), f.uv.flipped_x()) } else { (f.off_x, f.uv) };
    out.push(Quad::sprite(space, x + left * scale, y + f.off_y * scale, f.w * scale, f.h * scale, f.page, uv, [1.0; 4]));
}

pub(crate) fn decode_png(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().map_err(|e| format!("png: {e}"))?;
    let mut buf = vec![0; reader.output_buffer_size().ok_or("png too large")?];
    let info = reader.next_frame(&mut buf).map_err(|e| format!("png: {e}"))?;
    buf.truncate(info.buffer_size());
    let (w, h) = (info.width, info.height);
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => buf.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return Err("png: indexed color not expanded".into()),
    };
    Ok((rgba, w, h))
}
