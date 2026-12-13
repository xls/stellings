struct Camera {
    // world pixel at screen top-left
    origin: vec2<f32>,
    // screen pixels per world pixel
    zoom: f32,
    _pad: f32,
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

// ---- terrain ----

struct TerrainOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) world: vec2<f32>,
};

@vertex
fn vs_terrain(@builtin(vertex_index) vi: u32) -> TerrainOut {
    let w = corner(vi) * cam.world;
    var o: TerrainOut;
    o.pos = screen_to_clip(world_to_screen(w));
    o.world = w;
    return o;
}

fn hash(p: vec2<u32>) -> f32 {
    var h = p.x * 374761393u + p.y * 668265263u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    return f32(h & 255u) / 255.0;
}

@fragment
fn fs_terrain(i: TerrainOut) -> @location(0) vec4<f32> {
    let p = vec2<u32>(clamp(i.world, vec2(0.0), cam.world - 1.0));
    let m = textureLoad(terrain, p, 0).r;
    if (m == 0u) {
        discard;
    }
    let n = hash(p) * 0.12;
    // edge highlight where the pixel above is air
    var top = 0.0;
    if (p.y > 0u && textureLoad(terrain, p - vec2(0u, 1u), 0).r == 0u) {
        top = 0.25;
    }
    var base = vec3(0.55, 0.36, 0.22);
    if (m == 2u) {
        base = vec3(0.45, 0.47, 0.52);
    } else if (m == 3u) {
        base = vec3(0.86, 0.66, 0.30);
    } else if (m == 4u) {
        base = vec3(0.55, 0.80, 0.95);
    }
    return vec4(base + n + top, 1.0); // opaque, so premultiplied equals straight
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
