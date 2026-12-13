//! CPU mip chain for atlas pages. Converts to premultiplied alpha first so edges do not darken.

/// Returns every level from full size down to 1x1, each as (rgba, width, height), premultiplied.
pub fn chain(rgba: &[u8], width: u32, height: u32) -> Vec<(Vec<u8>, u32, u32)> {
    let mut base = rgba.to_vec();
    for px in base.chunks_exact_mut(4) {
        let a = px[3] as u32;
        for c in &mut px[..3] {
            *c = ((*c as u32 * a + 127) / 255) as u8;
        }
    }
    let mut out = vec![(base, width, height)];
    loop {
        let (prev, w, h) = out.last().unwrap();
        if *w == 1 && *h == 1 {
            break;
        }
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut next = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let mut sum = 0u32;
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let sx = (x * 2 + dx).min(w - 1);
                        let sy = (y * 2 + dy).min(h - 1);
                        sum += prev[((sy * w + sx) * 4 + c) as usize] as u32;
                    }
                    next[((y * nw + x) * 4 + c) as usize] = ((sum + 2) / 4) as u8;
                }
            }
        }
        out.push((next, nw, nh));
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn chain_reaches_one_pixel() {
        let img = vec![255u8; 128 * 64 * 4];
        let c = super::chain(&img, 128, 64);
        assert_eq!(c.len(), 8);
        assert_eq!((c[7].1, c[7].2), (1, 1));
        assert_eq!(&c[7].0[..], &[255, 255, 255, 255]);
    }
}
