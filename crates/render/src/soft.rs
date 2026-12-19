//! Blurred solid coverage of the material map, uploaded as an RGBA8 texture beside it.
//! The terrain shader reads it with linear filtering to draw smooth, straight edges over
//! pixel staircases, and to get surface normals.
//!
//! R: narrow blur (edge position and normal near the edge).
//! G: wide blur (normal and depth further in, for the grass cap and slope fade).
//! B: signed distance to thin plank features (built ramps, at most 3 texels across), as
//! 0.5 + d / 4. Each texel fits a straight band to the thin plank texels around it, so a
//! stepped ramp draws as one straight board. The band covers every texel square it fits.
//! A: 1 on thin plank texels.
//! A separate RG8 map holds soil and rock coverage at internal boundaries.

/// Narrow blur: box radius 2 then 1. Wide blur: box radius 4 twice.
const NARROW: [usize; 2] = [2, 1];
const WIDE: [usize; 2] = [4, 4];
/// Reach of the widest blur, in texels.
const REACH: u32 = 8;
/// Radius of the window for the thin band fit, in texels: two to three ramp steps.
/// FIT + 3 must not exceed REACH.
const FIT: isize = 5;
/// Range of the thin distance in B, in texels either side.
const THIN_RANGE: f32 = 2.0;
/// Material id of planks.
const PLANK: u8 = 3;

/// The solid silhouette and internal material contacts share one dirty region.
pub struct Coverage {
    pub rect: (u32, u32, u32, u32),
    pub solid: Vec<u8>,
    pub contact: Vec<u8>,
}

/// Coverage for `rect` (x, y, w, h) grown by the blur reach.
pub fn coverage(cells: &[u8], width: u32, height: u32, rect: (u32, u32, u32, u32)) -> Coverage {
    let grow = |r: (u32, u32, u32, u32), by: u32| {
        let x0 = r.0.saturating_sub(by);
        let y0 = r.1.saturating_sub(by);
        let x1 = (r.0 + r.2 + by).min(width);
        let y1 = (r.1 + r.3 + by).min(height);
        (x0, y0, x1 - x0, y1 - y0)
    };
    let out = grow(rect, REACH);
    let src = grow(out, REACH);
    let (sw, sh) = (src.2 as usize, src.3 as usize);
    let mut mask = vec![0f32; sw * sh];
    for y in 0..sh {
        let row = (src.1 as usize + y) * width as usize + src.0 as usize;
        for x in 0..sw {
            mask[y * sw + x] = if cells[row + x] != 0 { 1.0 } else { 0.0 };
        }
    }
    let blur = |mut v: Vec<f32>, radii: &[usize]| {
        for &r in radii {
            v = box_pass(&v, sw, sh, r, true);
            v = box_pass(&v, sw, sh, r, false);
        }
        v
    };
    let narrow = blur(mask.clone(), &NARROW);
    let wide = blur(mask, &WIDE);
    // Separate weights keep holes, ice and bridges neutral at a soil/rock join.
    let mut soil = vec![0f32; sw * sh];
    let mut rock = vec![0f32; sw * sh];
    let mut plank = vec![0f32; sw * sh];
    for y in 0..sh {
        let row = (src.1 as usize + y) * width as usize + src.0 as usize;
        for x in 0..sw {
            let i = y * sw + x;
            match cells[row + x] {
                1 => soil[i] = 1.0,
                2 => rock[i] = 1.0,
                PLANK => plank[i] = 1.0,
                _ => {}
            }
        }
    }
    let soil = blur(soil, &[1, 1]);
    let rock = blur(rock, &[1, 1]);
    let mut thin = vec![false; sw * sh];
    for y in 0..sh {
        for x in 0..sw {
            thin[y * sw + x] = plank[y * sw + x] > 0.5 && thin_at(&plank, sw, sh, x, y);
        }
    }
    // texels with no thin texel nearby skip the band fit
    let near: Vec<f32> = thin.iter().map(|&t| if t { 1.0 } else { 0.0 }).collect();
    let near = box_pass(&box_pass(&near, sw, sh, FIT as usize, true), sw, sh, FIT as usize, false);
    let (ox, oy) = ((out.0 - src.0) as usize, (out.1 - src.1) as usize);
    let mut contact = Vec::with_capacity((out.2 * out.3 * 2) as usize);
    let mut rgba = Vec::with_capacity((out.2 * out.3 * 4) as usize);
    for y in 0..out.3 as usize {
        for x in 0..out.2 as usize {
            let i = (y + oy) * sw + x + ox;
            let d = if near[i] > 0.0 { band_dist(&thin, sw, sh, x + ox, y + oy) } else { -THIN_RANGE };
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            let b = q(0.5 + d / (2.0 * THIN_RANGE));
            // Keep the centre of a thin vein on the correct side of the
            // contour, even when the surrounding material dominates the blur.
            let total = soil[i] + rock[i];
            let cell = cells[((out.1 as usize + y) * width as usize) + out.0 as usize + x];
            let earth = match cell {
                1 => soil[i].max(total * 0.55),
                2 => soil[i].min(total * 0.45),
                _ => soil[i],
            };
            contact.extend_from_slice(&[q(earth), q(total - earth)]);
            rgba.extend_from_slice(&[q(narrow[i]), q(wide[i]), b, if thin[i] { 255 } else { 0 }]);
        }
    }
    Coverage { rect: out, solid: rgba, contact }
}

/// Signed distance from texel (x, y) to a straight band fitted to the thin texels within FIT,
/// positive inside, clamped to THIN_RANGE. The band is bounded by the supporting lines of the
/// texel squares, so it covers every square and is the same width along a regular staircase.
fn band_dist(thin: &[bool], w: usize, h: usize, x: usize, y: usize) -> f32 {
    let mut pts: Vec<(f32, f32)> = Vec::new();
    for dy in -FIT..=FIT {
        for dx in -FIT..=FIT {
            if dx * dx + dy * dy > FIT * FIT + 1 {
                continue;
            }
            let (xx, yy) = (x as isize + dx, y as isize + dy);
            if xx < 0 || yy < 0 || xx >= w as isize || yy >= h as isize || !thin[yy as usize * w + xx as usize] {
                continue;
            }
            pts.push((dx as f32, dy as f32));
        }
    }
    let square = |ax: f32, ay: f32| (ax.abs() - 0.5).max(0.0).hypot((ay.abs() - 0.5).max(0.0));
    if pts.len() < 4 {
        // too few to fit a line: the texel squares themselves
        let d = pts.iter().map(|p| square(p.0, p.1)).fold(f32::MAX, f32::min);
        return if pts.is_empty() { -THIN_RANGE } else { (-d).clamp(-THIN_RANGE, THIN_RANGE) };
    }
    let n = pts.len() as f32;
    let (cx, cy) = pts.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0 / n, a.1 + p.1 / n));
    let (mut sxx, mut syy, mut sxy) = (0.0f32, 0.0f32, 0.0f32);
    for (px, py) in &pts {
        let (ax, ay) = (px - cx, py - cy);
        sxx += ax * ax;
        syy += ay * ay;
        sxy += ax * ay;
    }
    let angle = 0.5 * (2.0 * sxy).atan2(sxx - syy);
    let (ux, uy) = (angle.cos(), angle.sin());
    let (nx, ny) = (-uy, ux);
    // half extent of a texel square across and along the band
    let hn = 0.5 * (nx.abs() + ny.abs());
    let hu = 0.5 * (ux.abs() + uy.abs());
    let (mut p0, mut p1, mut a0, mut a1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for (px, py) in &pts {
        let (ax, ay) = (px - cx, py - cy);
        let perp = ax * nx + ay * ny;
        let along = ax * ux + ay * uy;
        p0 = p0.min(perp);
        p1 = p1.max(perp);
        a0 = a0.min(along);
        a1 = a1.max(along);
    }
    // this texel, relative to the centroid
    let (ax, ay) = (-cx, -cy);
    let perp = ax * nx + ay * ny;
    let along = ax * ux + ay * uy;
    let mut d = (perp - (p0 - hn)).min(p1 + hn - perp);
    // cap only true ends of the band, not the edge of the window
    let edge = FIT as f32 - 1.5;
    let at = |a: f32| a + (cx * ux + cy * uy);
    if at(a0) > -edge {
        d = d.min(along - a0 + hu);
    }
    if at(a1) < edge {
        d = d.min(a1 + hu - along);
    }
    d.clamp(-THIN_RANGE, THIN_RANGE)
}

/// A solid texel is thin when the solid run through it is at most 3 texels long across x or y.
/// Built ramps (stacked bricks) and narrow ledges are thin; the corners of big blocks are not.
fn thin_at(mask: &[f32], w: usize, h: usize, x: usize, y: usize) -> bool {
    let solid = |xx: isize, yy: isize| {
        xx >= 0 && yy >= 0 && xx < w as isize && yy < h as isize && mask[yy as usize * w + xx as usize] > 0.5
    };
    let run = |dx: isize, dy: isize| {
        let mut n = 1;
        for sign in [-1isize, 1] {
            for k in 1..=3 {
                if !solid(x as isize + sign * k * dx, y as isize + sign * k * dy) {
                    break;
                }
                n += 1;
            }
        }
        n
    };
    run(1, 0) <= 3 || run(0, 1) <= 3
}

/// One box blur pass of radius r along x or y. Samples past the buffer edge repeat the edge,
/// like the shader's clamped reads of the material map.
fn box_pass(v: &[f32], w: usize, h: usize, r: usize, along_x: bool) -> Vec<f32> {
    let mut out = vec![0f32; v.len()];
    let (len, lines) = if along_x { (w, h) } else { (h, w) };
    let at = |line: usize, k: isize| {
        let k = k.clamp(0, len as isize - 1) as usize;
        if along_x { v[line * w + k] } else { v[k * w + line] }
    };
    let n = (2 * r + 1) as f32;
    for line in 0..lines {
        let mut sum: f32 = (-(r as isize)..=r as isize).map(|k| at(line, k)).sum();
        for k in 0..len {
            let idx = if along_x { line * w + k } else { k * w + line };
            out[idx] = sum / n;
            sum += at(line, k as isize + r as isize + 1) - at(line, k as isize - r as isize);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_plane_edge_sits_at_the_boundary() {
        // left half solid
        let (w, h) = (32u32, 8u32);
        let cells: Vec<u8> = (0..w * h).map(|i| u8::from(i % w < 16)).collect();
        let Coverage { solid: rgba, rect: r, .. } = coverage(&cells, w, h, (0, 0, w, h));
        assert_eq!(r, (0, 0, w, h));
        let at = |x: usize| rgba[(4 * w as usize + x) * 4] as f32 / 255.0;
        // texel 15 is the last solid one: coverage crosses 0.5 between texels 15 and 16
        assert!(at(15) > 0.5 && at(16) < 0.5, "{} {}", at(15), at(16));
        assert!((at(15) + at(16) - 1.0).abs() < 0.02);
    }

    #[test]
    fn soil_rock_contact_survives_a_cut_and_a_thin_vein() {
        let (w, h) = (56, 42);
        let mut cells: Vec<u8> = (0..w * h).map(|i| if i % w < 28 { 1 } else { 2 }).collect();
        let full = |cells: &[u8]| coverage(cells, w, h, (0, 0, w, h)).contact;
        let original = full(&cells);
        let i = (20 * w as usize + 27) * 2;
        assert!(original[i] > original[i + 1] && original[i + 1] > 0);
        assert_eq!(original[i], original[i + 3]);
        assert_eq!(original[i + 1], original[i + 2]);

        // Dig up to the last soil column before rock.
        cells[20 * w as usize + 20..20 * w as usize + 27].fill(0);
        let after = full(&cells);
        assert!(after[i] > after[i + 1]);
        assert_ne!(original[i], after[i]);
        let patch = coverage(&cells, w, h, (20, 20, 7, 1));
        let (x, y, width, height) = patch.rect;
        for row in 0..height {
            let start = (((y + row) * w + x) * 2) as usize;
            let offset = (row * width * 2) as usize;
            let len = (width * 2) as usize;
            assert_eq!(after[start..start + len], patch.contact[offset..offset + len]);
        }
    }

    #[test]
    fn thin_lines_are_flagged() {
        let (w, h) = (16u32, 16u32);
        let cells: Vec<u8> = (0..w * h).map(|i| if i % w == 8 { PLANK } else { 0 }).collect();
        let rgba = coverage(&cells, w, h, (0, 0, w, h)).solid;
        assert_eq!(rgba[(8 * w as usize + 8) * 4 + 3], 255);
        assert_eq!(rgba[(8 * w as usize + 7) * 4 + 3], 0);
        // a corner of a big block is not thin
        let cells: Vec<u8> = (0..w * h).map(|i| if i % w < 8 && i / w < 8 { PLANK } else { 0 }).collect();
        let rgba = coverage(&cells, w, h, (0, 0, w, h)).solid;
        assert_eq!(rgba[(7 * w as usize + 7) * 4 + 3], 0);
    }

    #[test]
    fn built_ramp_fits_a_straight_band() {
        // planks as the sim builds them: 6 long, each 2 right and 1 up, starting on the ground
        let (w, h) = (60u32, 40u32);
        let mut cells = vec![0u8; (w * h) as usize];
        for y in 30..h {
            for x in 0..w {
                cells[(y * w + x) as usize] = 1;
            }
        }
        for k in 0..12u32 {
            let (x0, y) = (10 + 2 * k, 29 - k);
            for x in x0..x0 + 6 {
                cells[(y * w + x) as usize] = 3;
            }
        }
        let rgba = coverage(&cells, w, h, (0, 0, w, h)).solid;
        let d = |x: u32, y: u32| (rgba[((y * w + x) * 4 + 2) as usize] as f32 / 255.0 - 0.5) * 4.0;
        // never erode: every plank texel centre is well inside the band
        for (i, c) in cells.iter().enumerate() {
            let (x, y) = (i as u32 % w, i as u32 / w);
            if *c == 3 {
                assert!(d(x, y) > 0.45, "texel {x},{y}: {}", d(x, y));
            }
        }
        // straight: the top texels of each step sit at the same depth as those one step on
        let mut tops = Vec::new();
        for x in 18..32u32 {
            let top = (0..h).find(|&y| cells[(y * w + x) as usize] == 3).unwrap();
            tops.push(d(x, top));
        }
        for p in tops.windows(3) {
            assert!((p[0] - p[2]).abs() < 0.05, "{tops:?}");
        }
    }
}
