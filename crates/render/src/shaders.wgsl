struct Camera {
    // world pixel at screen top-left
    origin: vec2<f32>,
    // screen pixels per world pixel
    zoom: f32,
    // seconds, for slow ambient animation
    time: f32,
    screen: vec2<f32>,
    world: vec2<f32>,
};

@group(0) @binding(0) var<uniform> cam: Camera;
@group(0) @binding(1) var terrain: texture_2d<u32>;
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

// Distance in texels from sub-texel position f to the nearest air along dir, given the
// material one step away. Checks up to `steps` texels (2 or 3). 4 means no air found.
fn air_dist(p: vec2<i32>, dir: vec2<i32>, f: f32, first: u32, steps: i32) -> f32 {
    if (first == 0u) {
        return f;
    }
    if (mat_at(p + dir * 2) == 0u) {
        return f + 1.0;
    }
    if (steps > 2 && mat_at(p + dir * 3) == 0u) {
        return f + 2.0;
    }
    return 4.0;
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

fn space(s: vec2<f32>, t: f32) -> vec3<f32> {
    let v = clamp(s.y / max(cam.screen.y, 1.0), 0.0, 1.0);
    var c = mix(vec3(0.020, 0.030, 0.085), vec3(0.075, 0.040, 0.120), v);
    let scroll = cam.origin * cam.zoom;
    // nebula blobs, far layer
    let np = (s + scroll * 0.1) / 340.0;
    let n = vnoise(np) * 0.65 + vnoise(np * 2.3 + vec2(7.3, 1.7)) * 0.35;
    let neb = smoothstep(0.52, 0.85, n);
    let hue = vnoise(np * 0.6 + vec2(31.0, 13.0));
    c += neb * mix(vec3(0.11, 0.035, 0.15), vec3(0.025, 0.085, 0.13), hue) * 0.75;
    // two parallax star layers
    let far = star_layer(s + scroll * 0.2, 30.0, t, 0.9, 0.45);
    let near = star_layer(s + scroll * 0.45, 64.0, t * 1.3, 1.4, 0.4);
    c += vec3(0.70, 0.75, 1.0) * far * 0.55 + vec3(1.0, 0.92, 0.85) * near * 0.8;
    return c;
}

// Terrain colour for material m at world position w. du: air distance upwards, dist: nearest air distance.
fn material_color(m: u32, w: vec2<f32>, ip: vec2<i32>, du: f32, dist: f32, t: f32) -> vec3<f32> {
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

// Space background with the level frame: darker outside the world rectangle, thin rim on its border.
fn framed_space(sp: vec2<f32>, t: f32) -> vec3<f32> {
    let z = max(cam.zoom, 0.0001);
    var bg = space(sp, t);
    let r0 = -cam.origin * z;
    let r1 = (cam.world - cam.origin) * z;
    let q = abs(sp - (r0 + r1) * 0.5) - (r1 - r0) * 0.5;
    let bd = length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0);
    if (bd > 0.0) {
        bg *= mix(0.5, 0.22, smoothstep(0.0, 90.0, bd));
        bg *= 0.55 + 0.45 * smoothstep(0.0, 14.0, bd);
    } else {
        bg *= 0.82 + 0.18 * smoothstep(0.0, 60.0, -bd);
    }
    bg += vec3(0.42, 0.36, 0.70) * 0.28 * (1.0 - smoothstep(0.0, 2.0, abs(bd)));
    return bg;
}

@fragment
fn fs_terrain(i: TerrainOut) -> @location(0) vec4<f32> {
    let t = cam.time;
    let z = max(cam.zoom, 0.0001);
    let sp = i.pos.xy;
    let w = cam.origin + sp / z;

    if (any(w < vec2(0.0)) || any(w >= cam.world)) {
        return vec4(framed_space(sp, t), 1.0); // opaque, so premultiplied equals straight
    }

    let fl = floor(w);
    let ip = vec2<i32>(fl);
    let f = w - fl;
    let m0 = mat_at(ip);
    // quadrant of the texel that this fragment is in
    let sx = select(-1, 1, f.x >= 0.5);
    let sy = select(-1, 1, f.y >= 0.5);
    let ml = mat_at(ip + vec2(-1, 0));
    let mr = mat_at(ip + vec2(1, 0));
    let mu = mat_at(ip + vec2(0, -1));
    let md = mat_at(ip + vec2(0, 1));
    let mh = select(ml, mr, sx > 0);
    let mv = select(mu, md, sy > 0);
    // distance from the quadrant corner edges, 0..0.5
    let qc = vec2(select(f.x, 1.0 - f.x, sx > 0), select(f.y, 1.0 - f.y, sy > 0));
    let rd = length(qc - vec2(0.5)) - 0.5;

    var m = m0;
    var cover = 1.0;
    if (m0 != 0u) {
        if (mh == 0u && mv == 0u) {
            cover = clamp(0.5 - rd * z, 0.0, 1.0); // round convex corner
        }
    } else {
        if (mh != 0u && mv != 0u) {
            m = mh;
            cover = clamp(0.5 + rd * z, 0.0, 1.0); // fill concave corner
        } else {
            cover = 0.0;
        }
    }

    var bg = vec3(0.0);
    if (cover < 1.0) {
        bg = framed_space(sp, t);
        if (m0 == 0u) {
            // soft contact shadow on the background just around solid terrain
            var near = 0.0;
            if (mh != 0u) {
                near = max(near, 1.0 - qc.x * 1.6);
            }
            if (mv != 0u) {
                near = max(near, 1.0 - qc.y * 1.6);
            }
            bg *= 1.0 - 0.3 * clamp(near, 0.0, 1.0);
        }
        if (cover <= 0.0) {
            return vec4(bg, 1.0);
        }
    }

    var du = 4.0;
    var dist = 0.0;
    var thick = 4.0;
    if (m0 != 0u) {
        du = air_dist(ip, vec2(0, -1), f.y, mu, 3);
        let dd = air_dist(ip, vec2(0, 1), 1.0 - f.y, md, 2);
        let dl = air_dist(ip, vec2(-1, 0), f.x, ml, 2);
        let dr = air_dist(ip, vec2(1, 0), 1.0 - f.x, mr, 2);
        dist = min(min(du, dd), min(dl, dr));
        thick = min(du + dd, dl + dr);
        if (mh == 0u && mv == 0u) {
            dist = min(dist, max(-rd, 0.0));
        } else if (mh != 0u && mv != 0u && mat_at(ip + vec2(sx, sy)) == 0u) {
            dist = min(dist, length(qc)); // inner stair corner: air only on the diagonal
        }
    } else {
        dist = max(0.0, -rd) * 0.5;
        thick = 1.0;
        if (sy > 0) {
            du = dist; // filled corner sits on solid below, so it is a top surface
        }
    }

    var c = material_color(m, w, ip, du, dist, t);
    // inner shadow towards edges and a dark outline in screen pixels, both lighter on thin features
    let solid = smoothstep(1.0, 3.0, thick);
    c *= mix(mix(0.9, 0.72, solid), 1.0, smoothstep(0.0, 2.0, dist));
    let ow = max(1.0, z * 0.28) * mix(0.5, 1.0, solid);
    let outline = 1.0 - smoothstep(ow * 0.5, ow * 1.4, dist * z);
    c = mix(c, c * 0.25 + vec3(0.03, 0.02, 0.06), outline * mix(0.35, 0.85, solid));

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
};

struct QuadOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv: vec2<f32>,
    // position inside the quad relative to its center, half size, radius, screen pixels per unit
    @location(2) local: vec2<f32>,
    @location(3) @interpolate(flat) half_size: vec2<f32>,
    @location(4) @interpolate(flat) shape: vec2<f32>,
};

@vertex
fn vs_quad(@builtin(vertex_index) vi: u32, q: QuadIn) -> QuadOut {
    let c = corner(vi);
    var p = q.pos + c * q.size;
    if (q.space < 0.5) {
        p = world_to_screen(p);
    }
    var o: QuadOut;
    o.pos = screen_to_clip(p);
    o.color = q.color;
    o.uv = mix(q.uv.xy, q.uv.zw, c);
    o.half_size = q.size * 0.5;
    o.local = (c - 0.5) * q.size;
    var px = 1.0;
    if (q.space < 0.5) {
        px = cam.zoom;
    }
    o.shape = vec2(q.radius, px);
    return o;
}

@fragment
fn fs_quad(i: QuadOut) -> @location(0) vec4<f32> {
    // atlas texels are premultiplied; tint is straight alpha
    let t = textureSample(atlas, atlas_sampler, i.uv);
    var a = i.color.a;
    if (i.shape.x > 0.0) {
        let r = i.shape.x;
        let q = abs(i.local) - i.half_size + r;
        let d = length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
        a *= clamp(0.5 - d * i.shape.y, 0.0, 1.0);
    }
    return t * vec4(i.color.rgb * a, a);
}
