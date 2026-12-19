struct Camera {
    // world pixel at screen top-left
    origin: vec2<f32>,
    // screen pixels per world pixel
    zoom: f32,
    // seconds, for slow ambient animation
    time: f32,
    screen: vec2<f32>,
    world: vec2<f32>,
    // Index in the landscape table, plus the exit light in world units.
    theme: u32,
    menu: u32,
    gate: vec2<f32>,
};

@group(0) @binding(0) var<uniform> cam: Camera;
@group(0) @binding(1) var terrain: texture_2d<u32>;
// Tileable material textures (soil, rock, plank, crystal) and the grass cap strip, premultiplied.
// A 1x1 transparent placeholder means: not loaded, draw the procedural look.
@group(0) @binding(2) var mat_tex: texture_2d_array<f32>;
@group(0) @binding(3) var grass_tex: texture_2d<f32>;
@group(0) @binding(4) var tex_repeat: sampler;
@group(0) @binding(5) var tex_strip: sampler;
// Blurred solid coverage of the material map, one texel per world pixel (see render/src/soft.rs).
// r: narrow blur, g: wide blur, b: distance to a straight band fitted to thin features
// (0.5 + d / 4), a: 1 on thin solid texels.
@group(0) @binding(6) var soft_tex: texture_2d<f32>;
@group(0) @binding(7) var tex_clamp: sampler;
@group(0) @binding(8) var contact_tex: texture_2d<f32>;
@group(1) @binding(0) var atlas: texture_2d<f32>;
@group(1) @binding(1) var atlas_sampler: sampler;

fn screen_to_clip(p: vec2<f32>) -> vec4<f32> {
    let n = p / cam.screen * 2.0 - 1.0;
    return vec4<f32>(n.x, -n.y, 0.0, 1.0);
}

fn world_to_screen(p: vec2<f32>) -> vec2<f32> {
    return (p - cam.origin) * cam.zoom;
}

fn corner(i: u32) -> vec2<f32> {
    let c = array<vec2<f32>, 6>(
        vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0),
        vec2(0.0, 1.0), vec2(1.0, 0.0), vec2(1.0, 1.0));
    return c[i];
}

// ---- terrain and background ----
// One full-screen pass: space background everywhere, level frame, then terrain on top.

struct TerrainOut {
    @builtin(position) pos: vec4<f32>,
};

// One triangle covering the screen. World and screen positions come from the fragment
// position, so they are exact and identical across the whole screen.
@vertex
fn vs_terrain(@builtin(vertex_index) vi: u32) -> TerrainOut {
    let x = f32((vi << 1u) & 2u);
    let y = f32(vi & 2u);
    var o: TerrainOut;
    o.pos = vec4(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    return o;
}

fn hash2(p: vec2<i32>) -> f32 {
    var h = bitcast<u32>(p.x) * 374761393u + bitcast<u32>(p.y) * 668265263u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    h = h ^ (h >> 16u);
    return f32(h & 65535u) / 65535.0;
}

// Smooth value noise, about 0..1.
fn vnoise(p: vec2<f32>) -> f32 {
    let fl = floor(p);
    let i = vec2<i32>(fl);
    let f = p - fl;
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash2(i);
    let b = hash2(i + vec2(1, 0));
    let c = hash2(i + vec2(0, 1));
    let d = hash2(i + vec2(1, 1));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// Material at a texel. Coordinates clamp to the map, so the world border is never an edge.
fn mat_at(p: vec2<i32>) -> u32 {
    let hi = vec2<i32>(cam.world) - 1;
    return textureLoad(terrain, clamp(p, vec2(0), max(hi, vec2(0))), 0).r;
}

// ---- terrain textures ----
// Tile size in world pixels per material layer (soil, rock, plank, crystal). Walkers are about
// 12 tall on screen (body 10).
const TILE = array<f32, 4>(88.0, 104.0, 44.0, 40.0);
// Colour grade per layer: brightness and saturation, so walkers stay readable on top.
const TEX_GAIN = array<f32, 4>(0.92, 0.95, 1.02, 0.9);
const TEX_SAT = array<f32, 4>(0.85, 0.9, 0.95, 0.8);
// Grass strip: tile width and cap depth in world pixels. The cap is about a fifth of a walker.
const GRASS_W = 29.0;
const GRASS_H = 3.8;
// Part of the strip height used: the top rows, without the hanging drips.
const GRASS_V = 0.92;
// Grass fades out between these surface slopes, as the cosine of the angle from flat (37 and 55 degrees).
const GRASS_FULL = 0.80;
const GRASS_NONE = 0.57;

fn textured() -> bool {
    return textureDimensions(mat_tex).x > 1u;
}

fn grass_loaded() -> bool {
    return textureDimensions(grass_tex).y > 1u;
}

// Mip level for a texture with `texels` per world pixel at the current zoom.
fn tex_lod(texels: f32) -> f32 {
    return max(log2(texels / max(cam.zoom, 0.0001)), 0.0);
}

// Material texture at world position w. Alpha 0 means the layer is not loaded.
fn mat_sample(layer: i32, w: vec2<f32>) -> vec4<f32> {
    let size = f32(textureDimensions(mat_tex).x);
    var tiles = TILE;
    var gains = TEX_GAIN;
    var sats = TEX_SAT;
    let tile = tiles[layer];
    // Warp only natural materials, so the pattern does not repeat along a straight shelf.
    var p = w;
    if (layer < 2) {
        p += vec2(9.0, 14.0) * (vnoise(w * vec2(0.018, 0.023)) - 0.5);
    }
    let s = textureSampleLevel(mat_tex, tex_repeat, p / tile, layer, tex_lod(size / tile));
    let grey = dot(s.rgb, vec3(0.299, 0.587, 0.114));
    let rgb = mix(vec3(grey), s.rgb, sats[layer]) * gains[layer];
    return vec4(rgb, s.a);
}

// Grass cap over colour c at world x and depth du below the surface. Premultiplied strip.
fn grass_over(c: vec3<f32>, x: f32, du: f32) -> vec3<f32> {
    let dims = vec2<f32>(textureDimensions(grass_tex));
    let v = du / GRASS_H * GRASS_V;
    if (v >= GRASS_V) {
        return c;
    }
    let g = textureSampleLevel(grass_tex, tex_strip, vec2(x / GRASS_W, max(v, 0.5 / dims.y)), tex_lod(dims.x / GRASS_W));
    // the scalloped lower edge of the strip ends the cap; the drips below GRASS_V are never drawn
    var colors = array<vec3<f32>, 8>(
        vec3(0.66, 0.85, 0.19), vec3(0.23, 0.75, 0.57),
        vec3(1.0, 0.65, 0.19), vec3(0.68, 0.82, 0.27),
        vec3(0.86, 0.55, 0.23), vec3(0.78, 0.92, 1.0),
        vec3(1.0, 0.36, 0.12), vec3(1.0, 0.81, 0.36));
    let tint = colors[min(cam.theme, 7u)];
    let blade = tint * (g.g * 1.15 + g.a * (0.80 - v * 0.85));
    return mix(g.rgb, blade, 0.87) + c * (1.0 - g.a);
}

// One star layer. p in screen pixels, cell size in pixels.
fn star_layer(p: vec2<f32>, cell: f32, t: f32, size: f32, density: f32) -> f32 {
    let g = floor(p / cell);
    let ci = vec2<i32>(g);
    let r = hash2(ci);
    if (r > density) {
        return 0.0;
    }
    let local = p - g * cell;
    let pos = vec2(hash2(ci + vec2(17, 3)), hash2(ci + vec2(5, 29))) * (cell - 8.0) + 4.0;
    let d = length(local - pos) / size;
    let b = hash2(ci + vec2(11, 7));
    let tw = 0.6 + 0.4 * sin(t * (0.6 + b * 1.4) + r * 60.0);
    let core = 1.0 / (1.0 + d * d * 2.5);
    return (0.25 + 0.75 * b * b) * tw * smoothstep(0.08, 0.3, core) * core;
}

// Screen-pixel scroll of the camera, for parallax layers.
fn scroll_px() -> vec2<f32> {
    return cam.origin * cam.zoom;
}

// Screen y of the world bottom edge moved by parallax factor p, so far layers drift less.
fn parallax_base(p: f32, rest: f32) -> f32 {
    let bottom = (cam.world.y - cam.origin.y) * cam.zoom;
    return rest + (bottom - cam.screen.y) * p;
}

// Smooth 1D hill profile height in pixels at x.
fn hill_height(x: f32, seed: f32, scale: f32) -> f32 {
    let a = sin(x / (190.0 * scale) + seed) * 0.5 + sin(x / (83.0 * scale) + seed * 2.7) * 0.25;
    let n = vnoise(vec2(x / (120.0 * scale), seed * 13.0));
    return (a + 0.75 + n * 0.6) * 0.5;
}

// One stalactite (or stalagmite with dir = -1) per column cell. Returns coverage.
fn spikes(s: vec2<f32>, cell: f32, base_y: f32, len: f32, dir: f32, seed: i32) -> f32 {
    let g = floor(s.x / cell);
    let ci = vec2<i32>(i32(g), seed);
    let r = hash2(ci);
    let cx = g * cell + cell * (0.3 + 0.4 * hash2(ci + vec2(0, 7)));
    let l = len * (0.35 + 0.65 * r);
    let wd = cell * (0.18 + 0.2 * hash2(ci + vec2(0, 13)));
    let d = (s.y - base_y) * dir;
    if (d < -2.0 || d > l) {
        return 0.0;
    }
    let half = wd * (1.0 - clamp(d / l, 0.0, 1.0));
    return 1.0 - smoothstep(half - 1.0, half + 1.0, abs(s.x - cx));
}

fn meadow(s: vec2<f32>, t: f32) -> vec3<f32> {
    let h = max(cam.screen.y, 1.0);
    let v = clamp(s.y / h, 0.0, 1.0);
    var c = mix(vec3(0.030, 0.042, 0.115), vec3(0.120, 0.098, 0.230), v);
    let scroll = scroll_px();
    // sparse stars, gentle twinkle, fading towards the horizon
    let st = star_layer(s + scroll * 0.08, 46.0, t * 0.6, 1.0, 0.35);
    c += vec3(1.0, 0.96, 0.85) * st * 0.45 * (1.0 - v * 0.8);
    // moon with a soft halo
    let md = min(h * 0.055, 34.0);
    // clear of the HUD rows at the top on phones
    let mc = vec2(cam.screen.x * 0.8, h * 0.3) - scroll * 0.04;
    let mr = length(s - mc);
    c += vec3(0.55, 0.52, 0.42) * 0.16 * exp(-mr / (md * 2.0));
    let disk = 1.0 - smoothstep(md - 1.0, md + 0.5, mr);
    var moon = vec3(0.86, 0.82, 0.66);
    moon -= vec3(0.10, 0.10, 0.08) * smoothstep(0.55, 0.0, length(s - mc - vec2(-0.25, -0.15) * md) / md);
    moon -= vec3(0.08, 0.08, 0.06) * smoothstep(0.4, 0.0, length(s - mc - vec2(0.3, 0.25) * md) / md);
    c = mix(c, moon, disk);
    // two silhouetted hill layers in parallax
    let far_base = parallax_base(0.15, h * 0.72);
    let far_top = far_base - h * 0.34 * hill_height(s.x + scroll.x * 0.15, 1.3, 1.0);
    let far_col = vec3(0.078, 0.070, 0.170) * (1.0 + 0.25 * smoothstep(far_top + 30.0, far_top, s.y));
    c = mix(c, far_col, smoothstep(far_top - 1.0, far_top + 1.0, s.y));
    let near_base = parallax_base(0.3, h * 0.86);
    let near_top = near_base - h * 0.26 * hill_height(s.x + scroll.x * 0.3, 4.1, 0.7);
    let near_col = vec3(0.105, 0.082, 0.200) * (1.0 + 0.3 * smoothstep(near_top + 24.0, near_top, s.y));
    c = mix(c, near_col, smoothstep(near_top - 1.0, near_top + 1.0, s.y));
    return c;
}

fn caverns(s: vec2<f32>, t: f32) -> vec3<f32> {
    let h = max(cam.screen.y, 1.0);
    let v = clamp(s.y / h, 0.0, 1.0);
    let scroll = scroll_px();
    // dark rock with soft mottling
    let rp = (s + scroll * 0.1) / 90.0;
    let n = vnoise(rp) * 0.6 + vnoise(rp * 2.7 + vec2(3.1, 8.2)) * 0.4;
    var c = mix(vec3(0.085, 0.070, 0.100), vec3(0.115, 0.088, 0.105), v);
    c *= 0.7 + 0.6 * n;
    // stalactites from the ceiling and stalagmites from the floor, two parallax depths
    let top_far = -cam.origin.y * cam.zoom * 0.15;
    let far = max(spikes(s + vec2(scroll.x * 0.15, 0.0), 54.0, top_far, h * 0.30, 1.0, 1),
        spikes(s + vec2(scroll.x * 0.15, 0.0), 70.0, parallax_base(0.15, h * 1.02), h * 0.18, -1.0, 2));
    c = mix(c, vec3(0.052, 0.044, 0.068), far * 0.9);
    let top_near = -cam.origin.y * cam.zoom * 0.3;
    let near = max(spikes(s + vec2(scroll.x * 0.3, 0.0), 96.0, top_near, h * 0.40, 1.0, 3),
        spikes(s + vec2(scroll.x * 0.3, 0.0), 120.0, parallax_base(0.3, h * 1.05), h * 0.22, -1.0, 4));
    c = mix(c, vec3(0.026, 0.022, 0.038), near * 0.95);
    // faint pulsing crystal specks
    let sp = s + scroll * 0.2;
    let cr = star_layer(sp, 52.0, t * 0.35, 1.6, 0.3);
    let hue = hash2(vec2<i32>(floor(sp / 52.0)) + vec2(41, 9));
    c += mix(vec3(0.55, 0.35, 0.95), vec3(0.95, 0.45, 0.70), hue) * cr * 1.3;
    // slow drifting dust motes
    let dp = s + scroll * 0.45 + vec2(t * 7.0, -t * 3.5);
    c += vec3(0.80, 0.68, 0.52) * star_layer(dp, 40.0, t * 0.5, 1.8, 0.25) * 0.22;
    return c;
}

fn stardust(s: vec2<f32>, t: f32) -> vec3<f32> {
    let h = max(cam.screen.y, 1.0);
    let v = clamp(s.y / h, 0.0, 1.0);
    var c = mix(vec3(0.020, 0.030, 0.085), vec3(0.075, 0.040, 0.120), v);
    let scroll = scroll_px();
    // nebula blobs, far layer
    let np = (s + scroll * 0.1) / 340.0;
    let n = vnoise(np) * 0.65 + vnoise(np * 2.3 + vec2(7.3, 1.7)) * 0.35;
    let neb = smoothstep(0.42, 0.85, n);
    let hue = vnoise(np * 0.6 + vec2(31.0, 13.0));
    c += neb * mix(vec3(0.11, 0.035, 0.15), vec3(0.025, 0.085, 0.13), hue) * 1.8;
    // two parallax star layers
    let far = star_layer(s + scroll * 0.2, 30.0, t, 0.9, 0.45);
    let near = star_layer(s + scroll * 0.45, 64.0, t * 1.3, 1.4, 0.4);
    c += vec3(0.70, 0.75, 1.0) * far * 0.55 + vec3(1.0, 0.92, 0.85) * near * 0.8;
    // ringed planet, lit from the upper right
    let pr = min(h * 0.07, 44.0);
    let pc = vec2(cam.screen.x * 0.13, h * 0.32) - scroll * 0.05;
    let d = s - pc;
    let rd = vec2(d.x * 0.94 + d.y * 0.34, (d.y * 0.94 - d.x * 0.34) * 3.6);
    let rl = length(rd) / pr;
    let ring = smoothstep(1.35, 1.45, rl) * (1.0 - smoothstep(1.95, 2.1, rl)) * (0.7 + 0.3 * sin(rl * 22.0));
    let ring_col = vec3(0.42, 0.34, 0.30);
    let behind = rd.y < 0.0;
    if (behind) {
        c = mix(c, ring_col, ring * 0.7);
    }
    let pl = length(d) / pr;
    if (pl < 1.05) {
        let lit = clamp(dot(normalize(d + vec2(0.0001)), vec2(0.6, -0.8)) * sqrt(max(1.0 - pl * pl, 0.0)) * 0.7 + 0.35, 0.1, 1.0);
        let band = 0.5 + 0.5 * sin(d.y / pr * 9.0 + d.x / pr * 1.5);
        let pcol = mix(vec3(0.30, 0.20, 0.34), vec3(0.42, 0.29, 0.33), band) * lit;
        c = mix(c, pcol, 1.0 - smoothstep(1.0 - 1.5 / pr, 1.0, pl));
    }
    if (!behind) {
        c = mix(c, ring_col, ring * 0.7);
    }
    // a shooting star every 8 to 15 s
    let period = 11.5;
    let k = floor(t / period);
    let ki = vec2<i32>(i32(k), 77);
    let age = t - k * period - hash2(ki) * 3.5;
    if (age > 0.0 && age < 0.9) {
        let start = vec2(cam.screen.x * (0.3 + 0.6 * hash2(ki + vec2(0, 1))), h * (0.05 + 0.25 * hash2(ki + vec2(0, 2))));
        let dir = normalize(vec2(-1.0, 0.45 + 0.3 * hash2(ki + vec2(0, 3))));
        let head = start + dir * age * 520.0;
        let tail = 90.0 * min(age * 4.0, 1.0);
        let rel = s - head;
        let along = -dot(rel, dir);
        let across = abs(rel.x * dir.y - rel.y * dir.x);
        if (along > -2.0 && along < tail) {
            let fade = (1.0 - along / tail) * (1.0 - smoothstep(0.6, 0.9, age));
            c += vec3(0.9, 0.9, 1.0) * fade * (1.0 - smoothstep(0.3, 1.4, across)) * 0.9;
        }
    }
    return c;
}

fn space(s: vec2<f32>, t: f32) -> vec3<f32> {
    let dims = vec2<f32>(textureDimensions(atlas));
    if (dims.x > 1.0) {
        // Cover the viewport without stretching, with room for a slow camera drift.
        let fit = cam.screen / dims;
        let scale = fit / max(fit.x, fit.y);
        let center = (cam.origin + cam.screen * 0.5 / max(cam.zoom, 0.01)) / cam.world;
        let pan = clamp(center - 0.5, vec2(-0.5), vec2(0.5));
        let uv = (s / cam.screen - 0.5) * scale;
        let pos = select(uv * 0.91 + pan * 0.09, uv, cam.menu != 0u) + 0.5;
        var col = textureSampleLevel(atlas, atlas_sampler, pos, 0.0).rgb;
        let vignette = dot(uv, uv);
        col *= 1.0 - 0.34 * vignette;
        let drift = select(-4.0, 12.0, cam.theme == 5u);
        let flecks = star_layer(s + vec2(t * 2.0, -drift * t) + pan * 180.0, 61.0, t, 1.5, 0.22);
        col += vec3(1.0, 0.84, 0.62) * flecks * 0.48;
        if (cam.menu == 0u) {
            col *= 1.04 - 0.13 * smoothstep(0.36, 1.0, s.y / cam.screen.y);
            let d = length((cam.origin + s / cam.zoom - cam.gate + vec2(0.0, 9.0)) * vec2(0.86, 1.0));
            col += vec3(1.0, 0.63, 0.18) * (1.0 - smoothstep(1.0, 36.0, d)) * (0.34 + 0.04 * sin(3.0*t));
        }
        return col;
    }
    if (cam.theme == 0u) {
        return meadow(s, t);
    }
    if (cam.theme == 1u) {
        return caverns(s, t);
    }
    return stardust(s, t);
}

// Terrain colour for material m at world position w. du: air distance upwards, dist: nearest air distance.
fn material_color(m: u32, w: vec2<f32>, ip: vec2<i32>, du: f32, dist: f32, t: f32) -> vec3<f32> {
    let layer = i32(clamp(m, 1u, 4u)) - 1;
    if (textured()) {
        let s = mat_sample(layer, w);
        if (s.a > 0.5) {
            var c = s.rgb;
            if (m == 4u) {
                // crystal keeps its slow diagonal sheen
                let sf = fract((w.x + w.y) * 0.006 - t * 0.1);
                c += vec3(0.30, 0.36, 0.40) * smoothstep(0.0, 0.02, sf) * (1.0 - smoothstep(0.02, 0.07, sf));
            }
            if (!(m == 1u && grass_loaded())) {
                // soft lit rim on top surfaces (the grass cap draws its own)
                c = mix(c, min(c * 1.35 + 0.08, vec3(1.0)), (1.0 - smoothstep(0.0, 1.2, du)) * 0.5);
            }
            return c;
        }
    }
    let n1 = vnoise(w * 0.09);
    let n2 = vnoise(w * 0.45 + vec2(19.0, 7.0));
    var c: vec3<f32>;
    if (m == 2u) {
        // rock: cool grey-blue strata courses with staggered joints and fine cracks
        let warp = (n1 - 0.5) * 5.0;
        let by = (w.y + warp) / 6.0;
        let band = floor(by);
        let bi = i32(band);
        let bt = hash2(vec2(bi, 77));
        c = mix(vec3(0.30, 0.34, 0.45), vec3(0.40, 0.44, 0.55), bt) * (0.9 + 0.16 * n1) + (n2 - 0.5) * 0.04;
        let fy = fract(by) * 6.0;
        let seam_y = 1.0 - smoothstep(0.0, 0.8, min(fy, 6.0 - fy));
        let jl = 11.0 + bt * 9.0;
        let jx = fract((w.x + hash2(vec2(bi, 13)) * 40.0) / jl) * jl;
        let seam_x = 1.0 - smoothstep(0.0, 0.7, min(jx, jl - jx));
        c *= 1.0 - max(seam_y, seam_x) * 0.42;
        // light chipped top of each course
        c += vec3(0.06, 0.07, 0.09) * (1.0 - smoothstep(0.8, 1.8, fy));
        let r = abs(vnoise(w * vec2(0.07, 0.13) + vec2(3.0, 41.0)) - 0.5);
        let crack = 1.0 - smoothstep(0.006, 0.02, r);
        c *= 1.0 - crack * 0.3;
        c = mix(c, vec3(0.66, 0.72, 0.84), (1.0 - smoothstep(0.0, 1.0, du)) * 0.55);
    } else if (m == 3u) {
        // plank: golden boards with lengthwise grain and dark gaps
        c = vec3(0.88, 0.62, 0.27) * (0.9 + 0.16 * n1);
        let row = floor(w.y / 3.0);
        let ri = i32(row);
        c *= 0.92 + 0.12 * hash2(vec2(ri, 5));
        let grain = vnoise(w * vec2(0.05, 0.9) + vec2(row * 3.1, 0.0));
        c *= 0.9 + 0.16 * grain;
        let jl = 26.0 + hash2(vec2(ri, 37)) * 10.0;
        let jx = fract((w.x + hash2(vec2(ri, 91)) * 40.0) / jl) * jl;
        let gap_x = 1.0 - smoothstep(0.0, 0.6, min(jx, jl - jx));
        let fy = fract(w.y / 3.0) * 3.0;
        let gap_y = (1.0 - smoothstep(0.0, 0.45, fy)) * step(1.0, du);
        c *= 1.0 - max(gap_x, gap_y) * 0.55;
        c = mix(c, vec3(1.0, 0.86, 0.52), (1.0 - smoothstep(0.0, 0.8, du)) * 0.5);
    } else if (m == 4u) {
        // crystal: icy blue facets with a slow diagonal sheen
        let a = (w.x * 0.8 + w.y) / 13.0;
        let b = (w.x - w.y * 0.6) / 10.0;
        let fid = hash2(vec2<i32>(i32(floor(a)), i32(floor(b))));
        c = mix(vec3(0.30, 0.54, 0.86), vec3(0.46, 0.73, 0.96), fid) * (0.9 + 0.15 * n1);
        let fa = abs(fract(a) - 0.5);
        let fb = abs(fract(b) - 0.5);
        let edge = smoothstep(0.44, 0.5, max(fa, fb));
        c += vec3(0.10, 0.13, 0.16) * edge;
        let s = fract((w.x + w.y) * 0.006 - t * 0.1);
        let sheen = smoothstep(0.0, 0.02, s) * (1.0 - smoothstep(0.02, 0.07, s));
        c += vec3(0.40, 0.48, 0.52) * sheen;
        c = mix(c, vec3(0.82, 0.95, 1.0), (1.0 - smoothstep(0.0, 1.0, du)) * 0.5);
    } else {
        // soil: warm brown with a mossy teal-green cap where air is above
        let n3 = vnoise(w * 0.22 + vec2(5.0, 61.0));
        c = vec3(0.43, 0.27, 0.17) * (0.8 + 0.2 * n1 + 0.14 * n3) + (n2 - 0.5) * 0.025;
        let peb = vnoise(w * 0.38 + vec2(53.0, 11.0));
        c = mix(c, vec3(0.55, 0.40, 0.29), smoothstep(0.78, 0.86, peb) * 0.6);
        c = mix(c, vec3(0.25, 0.15, 0.10), smoothstep(0.8, 0.9, 1.0 - peb) * 0.5);
        let cap = 1.8 + vnoise(vec2(w.x * 0.45, 5.0)) * 1.1;
        if (du < cap) {
            let g = mix(vec3(0.14, 0.50, 0.42), vec3(0.30, 0.78, 0.58), vnoise(w * vec2(0.9, 0.3)) * 0.6);
            let lit = 1.0 - smoothstep(0.0, 0.9, du);
            c = mix(g, vec3(0.55, 0.95, 0.75), lit * 0.5);
            c *= 1.0 - smoothstep(cap - 0.7, cap, du) * 0.35;
        }
    }
    return c;
}

// Backdrop with the level frame: a soft fade to darker outside the world rectangle, faint rim on its border.
fn framed_space(sp: vec2<f32>, t: f32) -> vec3<f32> {
    let z = max(cam.zoom, 0.0001);
    var bg = space(sp, t);
    let r0 = -cam.origin * z;
    let r1 = (cam.world - cam.origin) * z;
    let q = abs(sp - (r0 + r1) * 0.5) - (r1 - r0) * 0.5;
    let bd = length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0);
    bg *= 1.0 - 0.08 * smoothstep(-8.0, 60.0, bd);

    return bg;
}

// How far the smooth edge is pushed out past the texel staircase, in world pixels.
const EDGE_GROW = 0.25;
// Furthest the smooth edge may reach into air past the solid texels, in world pixels.
const EDGE_FILL = 0.75;

fn thin_texel(p: vec2<i32>) -> bool {
    let hi = vec2<i32>(cam.world) - 1;
    return textureLoad(soft_tex, clamp(p, vec2(0), max(hi, vec2(0))), 0).a > 0.5;
}

// Signed distance to the union of solid texel squares around w, positive inside, within 1.5.
// Thin texels are left out: the fitted band draws them.
fn texel_sd(w: vec2<f32>) -> f32 {
    let ip = vec2<i32>(floor(w));
    let inside = mat_at(ip) != 0u && !thin_texel(ip);
    var d = 1.5;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = ip + vec2(x, y);
            if ((mat_at(q) != 0u && !thin_texel(q)) != inside) {
                let a = max(abs(w - vec2<f32>(q) - 0.5) - 0.5, vec2(0.0));
                d = min(d, length(a));
            }
        }
    }
    return select(-d, d, inside);
}

// Horizontal distance in world pixels from w to the nearest plank texel that rests on the soil
// surface above w: rows from w up to 2 px above the surface (d is the depth below it). 9 when
// none is within 3 columns. Ground under a ramp with air between keeps its grass.
fn plank_gap(w: vec2<f32>, d: f32) -> f32 {
    let ip = vec2<i32>(floor(w));
    let rows = i32(ceil(d)) + 2;
    var best = 9.0;
    for (var dx = -3; dx <= 3; dx++) {
        for (var k = 0; k <= rows; k++) {
            if (mat_at(vec2(ip.x + dx, ip.y - k)) == 3u) {
                best = min(best, max(abs(w.x - f32(ip.x + dx) - 0.5) - 0.5, 0.0));
                break;
            }
        }
    }
    return best;
}

fn soft_at(w: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(soft_tex, tex_clamp, w / cam.world, 0.0);
}

// Smooth terrain edge at a world position, from the blurred coverage.
struct Edge {
    band: f32,
    // signed distance to the edge in world pixels, positive inside solid, +-8 far from any edge
    sd: f32,
    // outward surface normal (towards air) near the edge, zero far from it
    n: vec2<f32>,
    // 1 on and next to thin features, drawn from the exact texel shape
    thin: f32,
    // depth below the edge from the blur profiles (exact for level edges), for the grass cap
    depth: f32,
    // normal from the wide blur, valid further from the edge
    wide_n: vec2<f32>,
    // signed distance from the narrow blur alone, before the texel union, +-8 far away
    raw: f32,
};

// Inverse of the narrow blur profile across a level edge (box 5 then box 3): coverage to depth.
fn narrow_depth(f: f32) -> f32 {
    if (f <= 0.7) {
        return (f - 0.5) * 5.0;
    }
    return 4.0 - sqrt(30.0 * max(1.0 - f, 0.0));
}

// Inverse of the wide blur profile (box 9 twice): coverage to depth, for coverage >= 0.5.
fn wide_depth(f: f32) -> f32 {
    return 9.0 - 9.0 * sqrt(2.0 * max(1.0 - f, 0.0));
}

// Outward normal of the wide blur at w, zero on flat coverage.
fn wide_normal(w: vec2<f32>) -> vec2<f32> {
    let g = vec2(soft_at(w + vec2(1.0, 0.0)).g - soft_at(w - vec2(1.0, 0.0)).g,
        soft_at(w + vec2(0.0, 1.0)).g - soft_at(w - vec2(0.0, 1.0)).g);
    let l = length(g);
    return select(vec2(0.0), -g / l, l > 0.004);
}

fn edge_at(w: vec2<f32>) -> Edge {
    let c = soft_at(w);
    let gx = (soft_at(w + vec2(1.0, 0.0)) - soft_at(w - vec2(1.0, 0.0))) * 0.5;
    let gy = (soft_at(w + vec2(0.0, 1.0)) - soft_at(w - vec2(0.0, 1.0))) * 0.5;
    let gr = vec2(gx.r, gy.r);
    let gg = vec2(gx.g, gy.g);
    var e: Edge;
    let lr = length(gr);
    // the 0.5 level of the narrow blur is a straight line over pixel staircases
    e.sd = select(-8.0, 8.0, c.r > 0.5);
    e.n = vec2(0.0);
    if (lr > 0.004) {
        // the gradient floor keeps the estimate growing steadily where the blur flattens out
        e.sd = clamp((c.r - 0.5) / max(lr, 0.12), -8.0, 8.0);
        e.n = -gr / lr;
    }
    e.raw = e.sd;
    // Ordinary banks follow the continuous coverage contour. The exact
    // texel union is a fallback for thin features and tight gaps, where the
    // blurred gradient is too weak to resolve two opposing edges.
    let band = (c.b - 0.5) * 4.0;
    var ts = select(-1.5, 1.5, e.sd > 0.0);
    if (abs(e.sd) < 1.5 || band > -1.5) {
        ts = texel_sd(w);
    }
    let exact = max(ts, min(e.sd + EDGE_GROW, ts + EDGE_FILL));
    let body = mix(exact, e.sd + 0.14, smoothstep(0.055, 0.14, lr));
    // Thin features (built ramps, ledges) come from a straight band fitted to their texels.
    // inside thin features only the band counts, so their texel steps never show
    e.thin = smoothstep(0.02, 0.25, c.a);
    e.sd = mix(max(body, band), band, e.thin);
    e.band = band;
    let gb = vec2(gx.b, gy.b) * 4.0;
    if (e.thin > 0.5 && length(gb) > 0.05) {
        e.n = -normalize(gb);
    }
    let dn = narrow_depth(c.r);
    e.depth = mix(dn, max(wide_depth(c.g), dn), smoothstep(2.0, 3.0, dn));
    let lg = length(gg);
    e.wide_n = vec2(0.0);
    if (lg > 0.002) {
        e.wide_n = -gg / lg;
    }
    return e;
}

fn coverage_at(w: vec2<f32>, z: f32) -> f32 {
    return clamp(edge_at(w).sd * z + 0.5, 0.0, 1.0);
}

// Plank look for thin bands (built ramps): one honey board along the band direction with soft
// grain, faint joints and a continuous lit rim on the upper edge.
fn thin_plank(w: vec2<f32>, e: Edge, up: f32) -> vec3<f32> {
    // across the board: depth into the band; along it: world x, steady at any slope
    let b = max(e.band, 0.0);
    var c = vec3(0.86, 0.58, 0.27) * (0.92 + 0.1 * vnoise(vec2(w.x * 0.05, b * 1.3)));
    // a faint grain line along the middle of the board
    c *= 1.0 - 0.08 * (1.0 - smoothstep(0.0, 0.35, abs(b - 1.1)));
    // one lit rim along the whole top edge
    return mix(c, vec3(1.0, 0.85, 0.52), (1.0 - smoothstep(0.0, 0.6, b)) * up * 0.6);
}

// Exact distance from w to the nearest rock, soil or plank texel within 4, and its material.
// (9, 0) when there is none.
fn nearest_stone(w: vec2<f32>) -> vec2<f32> {
    let ip = vec2<i32>(floor(w));
    var best = vec2(9.0, 0.0);
    for (var y = -4; y <= 4; y++) {
        for (var x = -4; x <= 4; x++) {
            let q = ip + vec2(x, y);
            let mq = mat_at(q);
            if (mq != 0u && mq != 4u) {
                let d = length(max(abs(w - vec2<f32>(q) - 0.5) - 0.5, vec2(0.0)));
                if (d < best.x) {
                    best = vec2(d, f32(mq));
                }
            }
        }
    }
    return best;
}

// How far ice grows out into open air at w, 0 to 2.2 px along noise. It fades out near stone
// (stone: distance to it), so corners where ice meets stone stay clean.
fn ice_growth(w: vec2<f32>, stone: f32) -> f32 {
    return 2.2 * smoothstep(0.1, 0.9, vnoise(w * 0.3 + vec2(23.0, 5.0))) * smoothstep(0.8, 3.0, stone);
}

fn earth_tint(m: u32, color: vec3<f32>) -> vec3<f32> {
    if (m == 1u) {
        let soil = color * vec3(0.82,0.63,0.78) + vec3(0.01,0.0,0.03);
        if (cam.theme == 2u || cam.theme == 7u) {
            return mix(soil * vec3(1.25,0.56,0.96), vec3(0.22,0.072,0.35), 0.48);
        }
        return soil;
    }
    if (cam.theme == 1u) {
        return mix(color * vec3(0.28,0.45,0.70), vec3(0.03,0.07,0.18), 0.34);
    }
    return color;
}

@fragment
fn fs_terrain(i: TerrainOut) -> @location(0) vec4<f32> {
    let t = cam.time;
    let z = max(cam.zoom, 0.0001);
    let sp = i.pos.xy;
    let w = cam.origin + sp / z;

    if (cam.menu != 0u) {
        return vec4(space(sp, t), 1.0);
    }
    // Close off solid outer walls into shadow instead of showing a rectangle
    // suspended in the middle of an ultrawide screen. Pits stay open.
    if (any(w < vec2(0.0)) || any(w >= cam.world)) {
        let edge = vec2<i32>(floor(w));
        let mat = mat_at(edge);
        if (mat == 1u || mat == 2u) {
            let border = length(w - clamp(w,vec2(0.0),cam.world));
            let bed = material_color(mat,w,edge,8.0,7.0,t);
            let tint = select(vec3(0.57),vec3(0.22,0.32,0.56),mat == 2u);
            return vec4(mix(bed*tint,vec3(0.055,0.04,0.15),0.36 + 0.64*smoothstep(0.0,32.0,border)),1.0);
        }
        return vec4(framed_space(sp, t), 1.0);
    }

    let fl = floor(w);
    let ip = vec2<i32>(fl);
    let f = w - fl;
    let m0 = mat_at(ip);

    // Smooth edge, ramped over one screen pixel. Zoomed out, average a few samples over the
    // pixel footprint so thin features do not flicker.
    let e = edge_at(w);
    var cover = clamp(e.sd * z + 0.5, 0.0, 1.0);
    if (z < 1.0) {
        let o = 1.0 / z;
        cover = 0.25 * (coverage_at(w + vec2(-0.125, -0.375) * o, z) + coverage_at(w + vec2(0.375, -0.125) * o, z)
            + coverage_at(w + vec2(0.125, 0.375) * o, z) + coverage_at(w + vec2(-0.375, 0.125) * o, z));
    }

    // Ice grows out into open air by up to 2.2 px along noise, so its outline is irregular
    // instead of the straight texel edge. Drawing only, the solid shape is unchanged.
    var ice_near = m0 == 4u;
    if (!ice_near && e.sd < 0.5 && e.raw > -3.0 && dot(e.n, e.n) > 0.25) {
        ice_near = mat_at(vec2<i32>(floor(w - e.n * (max(-e.raw, 0.0) + 0.6)))) == 4u;
    }
    var ns = vec2(9.0, 0.0);
    var ice_g = 0.0;
    if (ice_near) {
        ns = nearest_stone(w);
        ice_g = ice_growth(w, ns.x);
    }
    var ice_grow = 0.0;
    if (ice_near && m0 == 0u) {
        ice_grow = ice_g;
        cover = max(cover, clamp((e.raw + ice_grow) * z + 0.5, 0.0, 1.0));
    }

    var bg = vec3(0.0);
    if (cover < 1.0) {
        bg = framed_space(sp, t);
        // soft contact shadow on the background just around solid terrain
        bg *= 1.0 - 0.37 * soft_at(w - vec2(0.7, 3.0)).g;
        if (cover <= 0.0) {
            return vec4(bg, 1.0);
        }
    }

    // Material: this texel, or for an edge smoothed over air, the nearest solid neighbour.
    var m = m0;
    if (m == 0u) {
        let sx = select(-1, 1, f.x >= 0.5);
        let sy = select(-1, 1, f.y >= 0.5);
        let mh = mat_at(ip + vec2(sx, 0));
        let mv = mat_at(ip + vec2(0, sy));
        // the nearest solid texel by exact distance, so the choice does not jump texel by texel
        var bd = 9.0;
        for (var y = -1; y <= 1; y++) {
            for (var x = -1; x <= 1; x++) {
                let q = ip + vec2(x, y);
                let mq = mat_at(q);
                if (mq != 0u) {
                    let d = length(max(abs(w - vec2<f32>(q) - 0.5) - 0.5, vec2(0.0)));
                    if (d < bd) {
                        bd = d;
                        m = mq;
                    }
                }
            }
        }
        if (m == 0u) {
            m = mat_at(vec2<i32>(floor(w - e.n)));
        }
        if (m == 0u) {
            m = mat_at(vec2<i32>(floor(w - e.n * 2.0)));
        }
        if (m == 0u) {
            m = select(1u, 4u, ice_grow > 0.0);
        }
        // outside a plank band, an edge pixel takes the other solid neighbour, not plank
        if (m == 3u && e.band < 0.0) {
            let md = mat_at(ip + vec2(sx, sy));
            if (mv != 0u && mv != 3u) {
                m = mv;
            } else if (mh != 0u && mh != 3u) {
                m = mh;
            } else if (md != 0u && md != 3u) {
                m = md;
            }
        }
    }

    // Ice set into rock or soil: the stone spills over the ice along an irregular line, so a
    // crystal block reads as ice filling a crevice, not a rectangle pasted on top.
    // ice_k: distance from that line into the ice, 9 far from any other solid.
    var ice_k = 9.0;
    if (m == 4u && !ice_near) {
        ns = nearest_stone(w);
    }
    // ice_mix: 1 ice, 0 the stone next to it, cross-faded over 1.4 px along an irregular line
    var ice_mix = 1.0;
    var ice_stone = 0u;
    if (m == 4u && ns.y > 0.0) {
        let reach = 1.2 + 2.4 * vnoise(w * 0.22 + vec2(7.0, 3.0));
        ice_k = ns.x - reach;
        ice_stone = u32(ns.y);
        ice_mix = smoothstep(-0.7, 0.7, ice_k);
        if (ice_mix <= 0.0) {
            m = ice_stone;
        }
    }

    // Rim, outline and edge shading all follow the smooth edge. du: depth below an upward-facing
    // edge, growing on steep sides so the rim fades out there.
    var dist = select(max(e.sd, 0.0), max(e.raw + ice_grow, 0.0), ice_grow > 0.0 && e.sd < 0.5);
    if (m == 4u && m0 == 4u && e.sd < 4.0) {
        // inside the ice the edge shading follows the grown outline, not the texel square
        dist = e.sd + ice_g;
    }
    let up = clamp((-e.n.y - 0.3) / 0.5, 0.0, 1.0);
    let du = dist + (1.0 - up) * 3.0;
    let thick = mix(4.0, 2.2, e.thin);

    // Internal contacts have no air edge. Follow the equal-coverage contour
    // between soil and rock, with a single screen pixel of antialiasing.
    var soil = select(0.0, 1.0, m == 1u);
    var seam = 1.0;
    if ((m == 1u || m == 2u) && m0 != 4u) {
        let weights = textureSampleLevel(contact_tex, tex_clamp, w / cam.world, 0.0).rg;
        if (min(weights.x, weights.y) > 0.0) {
            let d = 1.5 * (weights.x - weights.y) / (weights.x + weights.y);
            soil = ink_edge(d);
            m = select(2u, 1u, d >= 0.0);
            seam = 0.63 + 0.37 * smoothstep(0.0, 0.75, abs(d));
        }
    }
    var c = material_color(m, w, ip, du, dist, t);
    if (m == 3u && e.thin > 0.0) {
        // full strength right at the band, so no textured plank pixel shows at its rim
        c = mix(c, thin_plank(w, e, up), select(e.thin, 1.0, e.band > -1.0));
    }

    if (m == 1u || m == 2u) {
        c = earth_tint(m, c);
        if (soil > 0.0 && soil < 1.0) {
            let other = 3u - m;
            let adjacent = earth_tint(other, material_color(other, w, ip, du, dist, t));
            c = mix(c, adjacent, select(soil, 1.0 - soil, m == 1u));
        }
        c *= seam;
        let bed = vnoise(w * vec2(0.025, 0.086));
        c *= (0.80 + 0.32 * bed) * (1.0 - 0.25 * smoothstep(1.0, 8.0, dist));
        c = mix(c, vec3(0.11, 0.065, 0.19), 0.28 * smoothstep(2.0, 8.0, du));
        let glow = 1.0 - smoothstep(0.0, 27.0, length((w - cam.gate) * vec2(0.8, 1.5)));
        c += vec3(0.48, 0.24, 0.02) * glow;
    }

    // Grass cap on soil, laid along the surface normal: strip v is the depth along the normal,
    // u the x of the surface point. Full on flat and gentle slopes, gone on steep ones and overhangs.
    if (m == 1u && cam.theme >= 4u && cam.theme <= 6u && textured() && grass_loaded() && mat_sample(0, w).a > 0.5) {
        // slope of the surface point above this pixel, so the fade is the same at every depth
        let d = max(e.depth, 0.0);
        let sn = wide_normal(w + e.wide_n * d);
        var fade = smoothstep(GRASS_NONE, GRASS_FULL, -sn.y);
        // hidden only where a plank rests on the soil, with a short soft fade beside it
        if (fade > 0.0 && d < GRASS_H) {
            fade *= smoothstep(0.5, 3.0, plank_gap(w, d));
        }
        if (fade > 0.0) {
            // where the cap fades out it gets shorter, then see-through, so it tapers off cleanly
            let k = fade;
            if (k > 0.05 && d < GRASS_H * k) {
                c = mix(c, grass_over(c, w.x, d / k), smoothstep(0.2, 0.5, k));
            }
        }
    }

    if (m == 4u) {
        // translucent: a little of the night sky shows through the ice
        c = mix(c, framed_space(sp, t) * 1.3 + vec3(0.06, 0.14, 0.26), 0.42);
        if (ice_mix < 1.0) {
            c = mix(material_color(ice_stone, w, ip, du, dist, t), c, ice_mix);
        }
    }

    // inner shadow towards edges and a dark outline in screen pixels, both lighter on thin features
    let solid = smoothstep(1.0, 3.0, thick);
    c *= mix(mix(0.9, 0.72, solid), 1.0, smoothstep(0.0, 2.0, dist));
    let ow = max(1.0, z * 0.28) * mix(0.5, 1.0, solid);
    let outline = 1.0 - smoothstep(ow * 0.5, ow * 1.4, dist * z);
    c = mix(c, c * 0.25 + vec3(0.03, 0.02, 0.06), outline * mix(0.55, 0.85, solid));

    if (m == 1u) {
        c = mix(c,vec3(0.075,0.045,0.15),0.67*smoothstep(0.0,28.0,w.y-cam.world.y+28.0));
    }
    return vec4(mix(bg, c, cover), 1.0);
}

// ---- quads ----

struct QuadIn {
    @location(0) pos: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) uv: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) space: f32,
    @location(5) radius: f32,
    @location(6) kind: f32,
    @location(7) bounds: vec2<f32>,
};

struct QuadOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv: vec2<f32>,
    // position inside the quad relative to its center, half size, radius, screen pixels per unit
    @location(2) local: vec2<f32>,
    @location(3) @interpolate(flat) half_size: vec2<f32>,
    @location(4) @interpolate(flat) shape: vec2<f32>,
    // 0 plain or sprite, 1 water, 2 vortex, 3 gate, 4+ screen symbol
    @location(5) @interpolate(flat) kind: f32,
    @location(6) @interpolate(flat) bounds: vec2<f32>,
};

// Coverage at a painted cut. The only partial opacity is antialiasing
// over one screen pixel, independent of the zoom level.
fn ink_edge(distance:f32)->f32 {
    return clamp(0.5+distance*cam.zoom,0.0,1.0);
}

fn painted_band(kind:f32)->bool {
    return kind==13.0 || kind==14.0 || kind==16.0;
}

fn baseline(kind:f32)->f32 {
    if (kind==14.0) {return 0.0;}
    return select(6.55/10.5,7.2/18.5,kind==16.0);
}

@vertex
fn vs_quad(@builtin(vertex_index) vi: u32, q: QuadIn) -> QuadOut {
    let c = corner(vi);
    var p = q.pos + c * q.size;
    var o: QuadOut;
    o.color = q.color;
    o.uv = mix(q.uv.xy, q.uv.zw, c);
    o.half_size = q.size * 0.5;
    o.local = (c - 0.5) * q.size;
    if (painted_band(q.kind)) {
        // Interpolate the path, then resolve texture coordinates per fragment.
        // Vertical slices keep holes aligned with the simulation at any angle.
        let path = mix(q.color.xy,q.color.zw,c.x);
        let dy = (c.y-baseline(q.kind))*q.size.y*length(vec2(1.0,path.y));
        let surface = q.pos.y + c.x*q.radius;
        p.y = surface + dy;
        o.uv = path;
        // Carry the world height independently of screen position and zoom.
        o.local = vec2(surface, dy);
        o.color = q.uv;
    }
    let world = q.space < 0.5;
    if (world) {
        p = world_to_screen(p);
    }
    o.pos = screen_to_clip(p);
    var px = 1.0;
    if (world) {
        px = cam.zoom;
    }
    o.shape = vec2(q.radius, px);
    o.kind = q.kind;
    o.bounds = q.bounds;
    return o;
}

@fragment
fn fs_quad(i: QuadOut) -> @location(0) vec4<f32> {
    var uv = select(i.uv, i.local / i.half_size * 0.5 + 0.5, i.kind == 3.0);
    var depth = 0.0;
    if (painted_band(i.kind)) {
        // Project the vertical offset onto the local tangent and normal.
        // On a straight incline this is a rotation, with no shear or stretch.
        let tangent = normalize(vec2(1.0,i.uv.y));
        // Bound the displacement below the crest. Otherwise the normals
        // converge inside tight curves and fold a leaf back on itself.
        let offset = select(i.local.y, i.local.y*inverseSqrt(1.0+0.05*i.local.y*i.local.y),i.kind==14.0);
        let along = i.uv.x + offset*tangent.y;
        depth = i.local.y*tangent.x;
        let period = select(select(19.25,169.0,i.kind==14.0),170.0,i.kind==16.0);
        let u = 1.0-abs(fract(0.5*along/period)*2.0-1.0);
        // Roots hang down with gravity while turf follows the surface.
        let v = clamp(baseline(i.kind)+select(depth,i.local.y,i.kind==14.0)/(2.0*i.half_size.y),0.0,1.0);
        uv = mix(i.color.xy,i.color.zw,vec2(u,v));
    }
    let t = textureSampleBias(atlas, atlas_sampler, uv, select(0.0, 1.25, i.kind == 12.0));
    if (i.kind == 17.0) {
        return shaft(i);
    }
    if (i.kind == 15.0) {
        let w = cam.origin + i.pos.xy / cam.zoom;
        let d=i.local.y+i.half_size.y;
        let earth=i.half_size.y>8.0;
        let lip=select(6.55,0.0,earth);
        let depth=d-lip;
        let grain=vnoise(w*vec2(0.65,0.82))-0.5;
        let radius=select(3.2,5.0,earth);
        let side=abs(w.x-i.shape.x);
        let edge=length(vec2(side,depth*select(0.83,0.4,earth)));
        var a=i.color.a*ink_edge(radius+grain-edge);
        if (earth && d>3.0) {
            let p=vec2<i32>(floor(vec2(w.x,w.y-d+7.0)));
            if (mat_at(p)==2u && mat_at(p-vec2(0,6))==1u) {
                a*=ink_edge(6.9-d+grain);
            }
        }
        return t * vec4(i.color.rgb * a,a);
    }
    if (painted_band(i.kind)) {
        let w = cam.origin + i.pos.xy / cam.zoom;
        let top = i.local.x;
        let row = i32(round(top));
        // The edge is tied to the complete surface, not to an individual
        // column. Round the ends in the plane of the cut.
        let end = min(w.x-i.bounds.x,i.bounds.y-w.x);
        let radius = select(2.5,4.0,i.kind==14.0);
        let dy = abs(select(i.local.y*0.98,i.local.y*0.30,i.kind==14.0));
        let side=max(radius-end,0.0);
        let cap=radius+max(end-radius,0.0)*1.5;
        var a = ink_edge(cap-length(vec2(side,dy)));
        // Let the actual ramp silhouette occlude the grass underneath.
        // A plank never removes the turf or the earth in its column.
        if (depth<=0.5) {
            let profile=soft_at(w);
            a*=ink_edge((0.5-profile.b)*4.0);
            let m=mat_at(vec2<i32>(floor(w)));
            if (m==4u) {a=0.0;}
        }
        var tint = vec3(1.0);
        if (i.kind == 14.0) {
            if (cam.theme==1u || cam.theme==3u) {tint=vec3(0.82,0.72,1.0);}
            if (cam.theme==5u) {tint=vec3(0.66,0.84,1.0);}
            if (cam.theme==6u) {tint=vec3(1.0,0.63,0.52);}
            // Retain the painted scallops on deep soil. Only cut the
            // silhouette where a stone foundation or a tunnel intrudes.
            let p=vec2<i32>(floor(w));
            let bank=vec2(p.x,row+18);
            let ceiling=vec2(p.x,row-1);
            // These worlds have a themed surface in the terrain pass.
            // Keep its snow, brass or embers above the painted soil.
            if (cam.theme>=4u && cam.theme<=6u && grass_loaded() && depth<GRASS_H && mat_at(ceiling)==0u) {
                let cap = grass_over(t.rgb*tint,i.uv.x,depth);
                return vec4(cap*a,t.a*a);
            }
            if (mat_at(ceiling)==1u && abs(i.uv.y)<0.05 && mat_at(ceiling-vec2(0,3))==1u) {
                // A course of earth meets the foot of a wall. A chipped
                // upper contour keeps the freshly cut tunnel distinct.
                let edge=depth-0.85-1.45*vnoise(w*vec2(0.45,0.17));
                a*=ink_edge(edge);
                tint*=0.60+0.40*smoothstep(0.0,1.4,edge);
            }
            if (mat_at(bank)==1u && depth>2.0 && mat_at(p)==0u) {a=0.0;}
            // The vertical slice is taller than the art on an incline.
            // Stop at its transparent margin before the next atlas row.
            a*=ink_edge(18.6-i.local.y);
            if (depth>3.0) {
                // Sample the underlying rock continuously in both axes. A
                // single grid row can switch material at the tip of a hill.
                let bed = vec2(w.x,top+13.5) / cam.world;
                let foundation = textureSampleLevel(contact_tex, tex_clamp, bed, 0.0).g;
                let lip=6.85+1.65*(vnoise(w*vec2(0.38,0.15))-0.5);
                let limit=lip+14.5*(1.0-smoothstep(0.20,0.88,foundation));
                a*=ink_edge(limit-depth);
                tint*=0.68+0.32*smoothstep(0.0,1.1,limit-depth);
            }
        }
        return t*vec4(tint*a,a);
    }
    if (i.kind == 12.0) {
        // A deliberately softer plane in front of the sharp walking surface.
        return t * vec4(i.color.rgb*i.color.a,i.color.a);
    }
    if (i.kind == 11.0) {
        let w = cam.origin + i.pos.xy / cam.zoom;
        return select(vec4(0.0),t * i.color.a,mat_at(vec2<i32>(floor(w))) == 1u);
    }
    if (i.kind == 10.0) {
        return enamel(i);
    }
    if (i.kind >= 4.0) {
        return symbol(i);
    }
    if (i.kind == 3.0) {
        return star_gate(i, t);
    }
    if (i.kind == 2.0) {
        return vortex(i);
    }
    if (i.kind == 1.0) {
        return water(i.uv, i.local.y + i.half_size.y, i.half_size.y * 2.0, i.shape.y);
    }
    var a = i.color.a;
    if (i.shape.x > 0.0) {
        let r = i.shape.x;
        let q = abs(i.local) - i.half_size + r;
        let d = length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
        a *= clamp(0.5 - d * i.shape.y, 0.0, 1.0);
    }
    return t * vec4(i.color.rgb * a, a);
}

// A fresh cross section. The narrow lip is attached to surviving soil.
// A translucent column of dust continues past the ledge and disperses.
fn shaft(i: QuadOut) -> vec4<f32> {
    let w = cam.origin + i.pos.xy / cam.zoom;
    let y = i.local.y + i.half_size.y;
    let cut = i.shape.x;
    let x = i.half_size.x - 2.0 - abs(i.local.x);
    let side = select(-1.0,1.0,i.local.x > 0.0);
    let wall = vec2<i32>(floor(w + vec2(side*(x+0.5),0.0)));
    let n = vnoise(w*vec2(1.35,0.72));
    let grain = vnoise(w*2.7);
    let edge = x - 1.35*(n-0.38) - 0.4*(grain-0.5);
    let below = max(y-cut,0.0);
    let fall = max(1.0,i.half_size.y*2.0-cut);
    let dust = 1.0-smoothstep(0.0,fall,below);
    let solid = mat_at(wall) == 1u && y < cut;
    let strength = select(0.60*dust,1.0,solid);
    let rim = (1.0-smoothstep(0.25,0.88,abs(edge+0.24)))*strength;
    let light = (1.0-smoothstep(0.0,0.25,abs(edge-0.04)))*exp(-y*0.08);
    let stone = mat_sample(0,w*1.65).rgb;
    let soil = stone*vec3(0.89,0.63,0.64)*(0.6+0.7*grain)+vec3(0.10,0.03,0.04)
        + vec3(0.56,0.27,0.06)*light;
    let haze = smoothstep(-1.0,0.35,edge)*(0.54+0.15*n)*dust;
    let a = (rim+(1.0-rim)*haze)*smoothstep(0.0,0.9,y);
    return vec4(mix(vec3(0.14,0.062,0.17),soil,rim)*a,a);
}

// Gloss and edge lighting follow the contour at every UI scale.
fn enamel(i: QuadOut) -> vec4<f32> {
    let s = i.uv.x;
    let selected = i.uv.y;
    let half = i.half_size - vec2(7.0*s);
    let p = i.local / half;
    let r = min(i.shape.x, min(half.x, half.y));
    let q = abs(i.local) - half + r;
    let d = (length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r)/s;
    let aa = 0.62 / s;
    let width = 2.65 + selected * 0.65;
    let border = smoothstep(-aa, aa, d);
    let gold = vec3(1.0,0.69,0.16) + vec3(0.0,0.24,0.54)*smoothstep(0.0,1.0,0.5 - 0.47*p.y - 0.21*p.x);
    let edge = gold * (0.79 + 0.28 * smoothstep(0.0,1.0,d/width));
    let face = i.color.rgb * (0.98 - p.y*0.15) + vec3(0.05,0.07,0.14)*smoothstep(0.56,1.0,-p.y);
    let rim = mix(edge,vec3(1.0,0.98,0.74),0.75*(1.0-smoothstep(0.0,0.8,abs(d-0.9))));
    var col = mix(face, rim, border);
    let lip = 1.0-smoothstep(width-aa,width+aa,d);
    let shadow = 1.0-smoothstep(width+0.1,6.7,d-p.y*1.4);
    let back = mix(vec3(0.025,0.018,0.084),vec3(1.0,0.48,0.045),selected*shadow);
    col = mix(back, col, lip);
    let a = max(lip,shadow*0.92)*i.color.a;
    return vec4(col*a,a);
}

// Signed distance to a triangle pointing right. Fold its bottom edge over the
// top, then measure the nearest point on the sloping edge or the vertical back.
fn triangle_distance(p: vec2<f32>, back: f32, tip: f32, half_height: f32) -> f32 {
    let v = vec2(p.x - back, abs(p.y) - half_height);
    let edge = vec2(tip - back, -half_height);
    let diag = length(v - edge * clamp(dot(v, edge) / dot(edge, edge), 0.0, 1.0));
    let base = length(vec2(v.x, max(v.y, 0.0)));
    let inside = v.x >= 0.0 && v.x * half_height + v.y * edge.x <= 0.0;
    return select(1.0, -1.0, inside) * min(diag, base);
}

// Work in a 30-unit icon box. The antialias ramp spans a physical pixel at
// every display scale, including while a button is animating.
fn symbol(i: QuadOut) -> vec4<f32> {
    let px = i.half_size.x / 15.0;
    let p = i.local / px;
    var d: f32;
    if (i.kind == 9.0) {
        // Fold a five point star into ten wedges.
        let angle = abs(fract(atan2(p.x + 0.00001,-p.y) * 0.7957747 + 0.5) - 0.5) * 1.256637;
        let pos = length(p)*vec2(sin(angle),cos(angle));
        let edge = vec2(4.45,-7.0);
        let v = pos - vec2(0.0,13.0);
        let side = length(v-edge*clamp(dot(v,edge)/dot(edge,edge),0.0,1.0));
        let sd = side * sign(7.0*v.x+4.45*v.y) - 0.95;
        let fill = mix(vec3(1.0,0.52,0.05),vec3(1.0,0.89,0.31),0.5-p.y*0.036);
        let col = mix(fill,vec3(1.0,0.96,0.68),1.0-smoothstep(1.0,2.6,abs(sd)));
        let a = i.color.a * (1.0-smoothstep(-0.65,0.65,sd*px));
        return vec4(col*a,a);
    }
    if (i.kind == 4.0) {
        d = triangle_distance(p, -7.0, 10.0, 9.6) - 1.9;
    } else if (i.kind == 5.0) {
        // Three-quarter circle with a round tail and a tangent arrowhead.
        let v = p - vec2(1.0, 0.0);
        var arc = abs(length(v) - 9.2);
        if (v.x < 0.0 && v.y < 0.0) {
            arc = min(length(v + vec2(0.0, 9.2)), length(v + vec2(9.2, 0.0)));
        }
        let head = triangle_distance(vec2(-v.y, v.x + 9.2), -1.0, 5.5, 4.8) - 0.95;
        d = min(arc - 2.0, head);
    } else {
        if (i.kind == 8.0) {
            let shaft = max(abs(p.x) - 3.5, abs(p.y + 5.0) - 5.2);
            d = min(shaft, triangle_distance(p.yx, -1.7, 10.0, 10.0)) - 0.75;
        } else {
            let u = select(p.x, -p.x, i.kind == 6.0);
            d = triangle_distance(vec2(u, p.y), -9.4, 9.4, 9.5) - 0.95;
        }
        let ink = 1.0 - smoothstep(-0.65, 0.65, d * px);
        let a = i.color.a * (1.0 - smoothstep(-0.65, 0.65, (d - 2.3) * px));
        return vec4(mix(vec3(0.035, 0.04, 0.10), i.color.rgb, ink) * a, a);
    }
    let a = i.color.a * (1.0 - smoothstep(-0.65, 0.65, d * px));
    return vec4(i.color.rgb * a, a);
}

fn glint(p: vec2<f32>, size: f32, aa: f32) -> f32 {
    let v = abs(p);
    let d = max(v.x, v.y) + 3.6 * min(v.x, v.y);
    return 1.0 - smoothstep(size * 0.25, size + aa, d);
}

// Three arms curl into a dark centre. Changes in radius, angle and light
// are continuous, even between simulation ticks. Only shaded over the portal.
fn vortex(i: QuadOut) -> vec4<f32> {
    let t = i.uv.x;
    let pulse = i.uv.y;
    let radius = i.half_size.x * (0.70 + pulse * 0.036);
    let p = i.local / radius;
    let aa = 0.65 / max(radius * i.shape.y, 1.0);
    let r = length(p);
    let a = atan2(p.y, p.x + 0.00001);
    let phase = a - 1.55 * t + 3.65 * r + 0.12 * sin(5.0 * r - t);
    let ribbon = 0.5 + 0.5 * cos(phase * 3.0);
    let wake = 0.5 + 0.5 * cos(phase * 6.0 + 2.0 * r + 0.8 * sin(t));
    let edge = abs(r - 0.94 - 0.023 * sin(4.0 * a - 2.2 * t));
    let ring = 1.0 - smoothstep(0.008, 0.053 + aa, edge);
    let fade = smoothstep(0.02, 0.36, r);
    var col = mix(vec3(0.055, 0.035, 0.22), vec3(0.34, 0.14, 0.75), smoothstep(0.08, 1.0, r));
    col += vec3(0.33, 0.25, 0.56) * ribbon * ribbon * fade;
    let cyan = smoothstep(0.62, 0.99, ribbon) * smoothstep(0.35, 0.97, r);
    col = mix(col, vec3(0.24, 0.96, 1.0), cyan);
    col += vec3(0.21, 0.29, 0.37) * smoothstep(0.89, 1.0, wake) * fade;
    col += vec3(0.15, 0.42, 0.37) * (1.0 - smoothstep(0.0, 0.22, edge));
    col = mix(col, vec3(0.76, 1.0, 1.0), ring);
    col += vec3(0.27, 0.56, 0.78) * pulse * (1.0 - smoothstep(0.0, 0.88, r));
    let disc = 1.0 - smoothstep(1.0 - aa, 1.0 + aa, r);
    let halo = 0.64 * (1.0 - smoothstep(0.88, 1.32, r));
    var alpha = mix(halo, 1.0, disc);
    col = mix(vec3(0.26, 0.57, 1.0), col, disc);
    var shine = 0.0;
    for (var j = 0; j < 6; j++) {
        let k = f32(j);
        let angle = k * 2.40 + t * (0.35 + k * 0.06);
        let pos = vec2(cos(angle), sin(angle)) * (0.96 - 0.33 * f32(j % 2));
        shine += glint(p - pos, 0.128 + 0.057 * sin(t * 3.4 + k), aa);
    }
    col = mix(col, vec3(1.0, 0.99, 0.79), min(1.0, shine));
    alpha = max(alpha, min(1.0, shine)) * i.color.a;
    return vec4(col * alpha, alpha);
}

// Fill the open arch behind the painted, premultiplied frame. Rays stream
// upwards and the door brightens when a Stellar is rescued.
fn star_gate(i: QuadOut, frame: vec4<f32>) -> vec4<f32> {
    let t = i.uv.x;
    let pulse = i.uv.y;
    let p = i.local / i.half_size * 0.5 + 0.5;
    let uv = p - vec2(0.5, 0.61);
    let inside = length(vec2(uv.x, min(uv.y, 0.0))) < 0.345;
    let wave = sin(uv.x * 34.0 + sin(t * 1.7 + p.y * 4.0)) + 0.6 * sin(uv.x * 79.0 - t);
    let glow = smoothstep(0.0, 1.1, p.y - abs(uv.x) + 0.064 * wave);
    var light = mix(vec3(0.97, 0.42, 0.075), vec3(1.0, 1.0, 0.83), glow);
    light += vec3(0.04, 0.22, 0.35) * pulse;
    let aa = 0.4 / max(i.half_size.x * i.shape.y, 1.0);
    for (var j = 0; j < 6; j++) {
        let k = f32(j);
        let age = fract(t * (0.24 + 0.023 * k) + k * 0.38);
        let x = 0.5 + 0.18 * sin(k * 2.35 + age * 0.9);
        let spark = glint(p - vec2(x, 1.0 - 0.67 * age), 0.046, aa);
        light = mix(light, vec3(1.0, 1.0, 0.94), spark * sin(age * 3.14159));
    }
    let door = select(0.0, 1.0, inside);
    let alpha = frame.a + (1.0 - frame.a) * door;
    var col = frame.rgb + (1.0 - frame.a) * light * door;
    let crown = p - vec2(0.5, 0.142);
    let gleam = 0.5 + 0.5 * sin(t * 2.8);
    col += vec3(1.0, 0.92, 0.65) * frame.a * (0.08 * gleam + 0.46 * pulse) * (1.0 - smoothstep(0.04, 0.24, length(crown)));
    col += vec3(0.6, 0.84, 1.0) * glint(crown + vec2(0.046, 0.05), 0.053, aa) * gleam * frame.a;
    return vec4(col, alpha) * i.color.a;
}

// Water body: depth gradient, moving wave band with a light rim, caustic shimmer, rising bubbles.
// w: world position, d: depth below the quad top, depth: quad height, px: screen pixels per world pixel.
fn water(w: vec2<f32>, d: f32, depth: f32, px: f32) -> vec4<f32> {
    let t = cam.time;
    let surf = 0.75 + 0.45 * sin(w.x * 0.21 + t * 2.0) + 0.3 * sin(w.x * 0.09 - t * 1.3);
    let below = d - surf;
    var a = clamp(below * px + 0.5, 0.0, 1.0);
    let f = clamp(d / 48.0, 0.0, 1.0);
    var c = mix(vec3(0.16, 0.44, 0.80), vec3(0.04, 0.12, 0.34), f);
    a *= mix(0.58, 0.82, f);
    // caustics: thin bright lines where two drifting noise fields cross
    let cp = w * 0.11;
    let n1 = vnoise(cp + vec2(t * 0.25, t * 0.11));
    let n2 = vnoise(cp * 1.3 + vec2(-t * 0.18, t * 0.21) + vec2(5.2, 1.3));
    let caus = 1.0 - smoothstep(0.0, 0.06, abs(n1 - n2));
    c += vec3(0.30, 0.55, 0.75) * caus * 0.25 * (1.0 - f * 0.7);
    // bright band and rim just under the surface
    let band = 1.0 - smoothstep(0.0, 3.0, below);
    c = mix(c, vec3(0.35, 0.65, 0.95), band * 0.35);
    let rim = 1.0 - smoothstep(0.3, 1.0 + 0.7 / max(px, 0.5), below);
    c = mix(c, vec3(0.75, 0.92, 1.0), rim * 0.8);
    a = max(a, rim * 0.85 * a);
    // a few bubbles, one per column cell at most
    let cell = 9.0;
    let g = floor(w.x / cell);
    let gi = vec2<i32>(i32(g), 91);
    let r = hash2(gi);
    if (r < 0.3 && depth > 6.0) {
        let speed = 5.0 + 7.0 * hash2(gi + vec2(0, 1));
        let ph = fract(t * speed / depth + hash2(gi + vec2(0, 2)));
        let by = depth - ph * (depth - 2.0);
        let bx = g * cell + cell * 0.5 + sin(t * 2.0 + r * 40.0) * 1.2;
        let br = 0.6 + 0.5 * hash2(gi + vec2(0, 3));
        let bd = abs(length(vec2(w.x - bx, d - by)) - br);
        let ring = 1.0 - smoothstep(0.15, 0.15 + 1.0 / max(px, 0.5), bd);
        c = mix(c, vec3(0.80, 0.93, 1.0), ring * 0.6 * smoothstep(0.0, 0.2, ph) * (1.0 - smoothstep(0.85, 1.0, ph)));
    }
    return vec4(c * a, a);
}
