//! Text: glyphs rasterized once into an atlas page, drawn as quads at any size.

use std::collections::HashMap;

use render::{Filter, Page, Quad, Renderer, Space, Uv};

/// Rasterization size of the interface fonts. Smaller text samples the mip chain.
const RASTER_PX: f32 = 64.0;
/// Rasterization size of the title font, which is drawn up to about 250 px tall on high-DPI screens.
pub(crate) const TITLE_PX: f32 = 256.0;
const PAGE_W: u32 = 1024;
const TITLE_PAGE_W: u32 = 2048;
const GAP: u32 = 4;

#[derive(Clone, Copy)]
struct Glyph {
    uv: Uv,
    /// Offset of the bitmap's top-left from the pen position on the baseline, in raster pixels.
    left: f32,
    top: f32,
    w: f32,
    h: f32,
    advance: f32,
}

pub struct Font {
    font: fontdue::Font,
    page: Page,
    glyphs: HashMap<char, Glyph>,
    ascent: f32,
    descent: f32,
    /// Pixel size the glyphs were rasterized at.
    px: f32,
}

impl Font {
    pub fn load(renderer: &mut Renderer, ttf: &[u8]) -> Result<Self, String> {
        let chars: Vec<char> = (32u8..=126).map(char::from).collect();
        Self::load_sized(renderer, ttf, RASTER_PX, PAGE_W, &chars)
    }

    /// Loads only the glyphs of `text` at TITLE_PX, for one large heading that must stay sharp.
    pub fn load_title(renderer: &mut Renderer, ttf: &[u8], text: &str) -> Result<Self, String> {
        let mut chars: Vec<char> = text.chars().collect();
        chars.sort_unstable();
        chars.dedup();
        Self::load_sized(renderer, ttf, TITLE_PX, TITLE_PAGE_W, &chars)
    }

    fn load_sized(renderer: &mut Renderer, ttf: &[u8], px: f32, page_w: u32, chars: &[char]) -> Result<Self, String> {
        let font = fontdue::Font::from_bytes(ttf, fontdue::FontSettings::default()).map_err(|e| format!("font: {e}"))?;
        let lm = font.horizontal_line_metrics(px).ok_or("font has no horizontal metrics")?;

        // shelf packing
        let mut bitmaps = Vec::new();
        let (mut x, mut y, mut row_h) = (GAP, GAP, 0u32);
        for &ch in chars {
            let (m, bmp) = font.rasterize(ch, px);
            let (w, h) = (m.width as u32, m.height as u32);
            if x + w + GAP > page_w {
                x = GAP;
                y += row_h + GAP;
                row_h = 0;
            }
            bitmaps.push((ch, m, bmp, x, y));
            x += w + GAP;
            row_h = row_h.max(h);
        }
        let page_h = (y + row_h + GAP).next_power_of_two();
        let mut rgba = vec![0u8; (page_w * page_h * 4) as usize];
        let mut glyphs = HashMap::new();
        for (ch, m, bmp, gx, gy) in bitmaps {
            for row in 0..m.height {
                for col in 0..m.width {
                    let a = bmp[row * m.width + col];
                    let i = (((gy as usize + row) * page_w as usize) + gx as usize + col) * 4;
                    rgba[i..i + 4].copy_from_slice(&[255, 255, 255, a]);
                }
            }
            glyphs.insert(
                ch,
                Glyph {
                    uv: Uv::from_pixels(gx, gy, m.width as u32, m.height as u32, page_w, page_h),
                    left: m.xmin as f32,
                    top: -(m.ymin as f32 + m.height as f32),
                    w: m.width as f32,
                    h: m.height as f32,
                    advance: m.advance_width,
                },
            );
        }
        let page = renderer.add_atlas_page(&rgba, page_w, page_h, Filter::Linear)?;
        Ok(Self { font, page, glyphs, ascent: lm.ascent, descent: lm.descent, px })
    }

    /// Width of `text` at pixel size `size`.
    pub fn measure(&self, text: &str, size: f32) -> f32 {
        let k = size / self.px;
        let mut w = 0.0;
        let mut prev = None;
        for ch in text.chars() {
            if let Some(g) = self.glyphs.get(&ch) {
                if let Some(p) = prev {
                    w += self.font.horizontal_kern(p, ch, self.px).unwrap_or(0.0);
                }
                w += g.advance;
                prev = Some(ch);
            }
        }
        w * k
    }

    /// Height of one line at pixel size `size`.
    pub fn line_height(&self, size: f32) -> f32 {
        (self.ascent - self.descent) * size / self.px
    }

    /// Draws `text` in screen space with its top-left at (x, y). Returns the width drawn.
    pub fn draw(&self, out: &mut Vec<Quad>, text: &str, x: f32, y: f32, size: f32, color: [f32; 4]) -> f32 {
        let k = size / self.px;
        let baseline = y + self.ascent * k;
        let mut pen = x;
        let mut prev = None;
        for ch in text.chars() {
            let Some(g) = self.glyphs.get(&ch) else { continue };
            if let Some(p) = prev {
                pen += self.font.horizontal_kern(p, ch, self.px).unwrap_or(0.0) * k;
            }
            if g.w > 0.0 {
                out.push(Quad::sprite(
                    Space::Screen,
                    pen + g.left * k,
                    baseline + g.top * k,
                    g.w * k,
                    g.h * k,
                    self.page,
                    g.uv,
                    color,
                ));
            }
            pen += g.advance * k;
            prev = Some(ch);
        }
        pen - x
    }

    /// Draws text with a soft dark shadow, for text over the playfield.
    pub fn draw_shadowed(&self, out: &mut Vec<Quad>, text: &str, x: f32, y: f32, size: f32, color: [f32; 4]) -> f32 {
        let o = (size * 0.06).max(1.0);
        self.draw(out, text, x + o, y + o, size, [0.0, 0.0, 0.0, 0.55 * color[3]]);
        self.draw(out, text, x, y, size, color)
    }
}
