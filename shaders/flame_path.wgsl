// A 3D flame's side of the path tracer (`escape::path_core`), after the
// rig's accessors and the core (`renderer::flame_path`).
//
// What the camera sees first is the solid render's own surface, a pixel's
// each (`surface_main` in shade.wgsl). Every ray after that goes through
// the light grid: the flame's samples counted in cells of the world
// (`renderer::light_grid`), a cell stopping a ray by chance, by how much
// is in it.
//
// The core works in a world with z up; the flame's has y down and z toward
// the viewer. `flame_turn` goes between them, either way.

@group(0) @binding(1) var grid_cells: texture_3d<f32>;
@group(0) @binding(2) var grid_blocks: texture_3d<f32>;
@group(0) @binding(3) var grid_colours: texture_3d<f32>;
@group(0) @binding(4) var surface_colour: texture_2d<f32>;
@group(0) @binding(5) var surface_normal: texture_2d<f32>;
@group(0) @binding(6) var lit_picture: texture_2d<f32>;

fn flame_turn(v: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(v.x, -v.z, -v.y);
}

// The flame's camera space to the core's world.
fn flame_from_camera(c: vec3<f32>) -> vec3<f32> {
    return flame_turn(c.x * params.fdata[21].xyz + c.y * params.fdata[22].xyz + c.z * params.fdata[23].xyz);
}

fn pt_eye() -> vec3<f32> {
    return params.eye.xyz;
}

fn pt_scene_begin() {
}

fn pt_tile() -> vec4<u32> {
    return params.tile;
}

// The walk's own random numbers, a stream a ray (PCG): how many a ray
// takes depends on what it meets.
var<private> walk_state: u32;
fn walk_rand() -> f32 {
    walk_state = walk_state * 747796405u + 2891336453u;
    let w = ((walk_state >> ((walk_state >> 28u) + 4u)) ^ walk_state) * 277803737u;
    return f32(((w >> 22u) ^ w) >> 8u) / 16777216.0;
}

struct GridHit {
    hit: bool,
    // In cells along the ray.
    t: f32,
    cell: vec3<i32>,
}

const GRID_BLOCK: i32 = 8;
// A block whose densest cell is thinner than this (an optical depth) is
// crossed by chance collisions; a thicker one cell by cell.
const GRID_THIN: f32 = 0.5;

// Where a ray from `p` along the unit vector `d` (in cells) is stopped, as
// far as `reach`. In a thin block it draws where it would next be stopped
// were the whole block as dense as its densest cell, and is stopped there
// with the chance that its cell is as dense as that (delta tracking).
fn grid_walk(p: vec3<f32>, d: vec3<f32>, reach: f32) -> GridHit {
    var out: GridHit;
    out.hit = false;
    let n = i32(params.fdata[1].x);
    let inv = 1.0 / select(d, vec3<f32>(1.0e-9), abs(d) < vec3<f32>(1.0e-9));
    let a = -p * inv;
    let b = (vec3<f32>(f32(n)) - p) * inv;
    let lo = min(a, b);
    let hi = max(a, b);
    var t = max(max(lo.x, max(lo.y, lo.z)), 0.0);
    let end = min(min(hi.x, min(hi.y, hi.z)), reach);
    if (!(t < end)) {
        return out;
    }
    let up = select(vec3<f32>(0.0), vec3<f32>(1.0), d > vec3<f32>(0.0));
    let step = select(vec3<i32>(-1), vec3<i32>(1), d > vec3<f32>(0.0));
    var c = clamp(vec3<i32>(floor(p + d * t)), vec3<i32>(0), vec3<i32>(n - 1));
    var block = vec3<i32>(-1);
    var most = 0.0;
    var left = -log(max(1.0 - pt_rand(), 1.0e-7));
    walk_state = pt_hash(pt_seed ^ pt_hash(pt_index * 0x9E3779B9u + pt_dim));
    for (var i = 0; i < 6 * n; i = i + 1) {
        if (t >= end) {
            return out;
        }
        let k = c / GRID_BLOCK;
        if (any(k != block)) {
            block = k;
            most = textureLoad(grid_blocks, k, 0).x;
        }
        let thin = most < GRID_THIN;
        let far3 = select((vec3<f32>(c) + up - p) * inv, ((vec3<f32>(k) + up) * f32(GRID_BLOCK) - p) * inv, thin);
        let far = max(min(far3.x, min(far3.y, far3.z)), t);
        var axis = 2;
        if (far3.x <= far3.y && far3.x <= far3.z) {
            axis = 0;
        } else if (far3.y <= far3.z) {
            axis = 1;
        }
        if (thin) {
            let corner = k * GRID_BLOCK;
            let run = left / max(most, 1.0e-9);
            if (t + run < far) {
                t = t + run;
                if (t >= end) {
                    return out;
                }
                left = -log(max(1.0 - walk_rand(), 1.0e-7));
                c = clamp(vec3<i32>(floor(p + d * t)), corner, corner + GRID_BLOCK - 1);
                if (walk_rand() * most < textureLoad(grid_cells, c, 0).x) {
                    out.hit = true;
                    out.t = t;
                    out.cell = c;
                    return out;
                }
                continue;
            }
            left = left - (far - t) * most;
            t = far;
            c = clamp(vec3<i32>(floor(p + d * t)), corner, corner + GRID_BLOCK - 1);
            c[axis] = select(corner[axis] - 1, corner[axis] + GRID_BLOCK, step[axis] > 0);
        } else {
            let here = textureLoad(grid_cells, c, 0).x * (far - t);
            if (here >= left && here > 0.0) {
                out.t = t + (far - t) * left / here;
                out.hit = out.t < end;
                out.cell = c;
                return out;
            }
            left = left - here;
            t = far;
            c[axis] = c[axis] + step[axis];
        }
        if (c[axis] < 0 || c[axis] >= n) {
            return out;
        }
    }
    return out;
}

// The way out of the mass about a cell; its length how plain that is.
fn grid_normal(c: vec3<i32>) -> vec3<f32> {
    let n = i32(params.fdata[1].x);
    var g = vec3<f32>(0.0);
    var all_ = 0.0;
    for (var i = 0; i < 27; i = i + 1) {
        let o = vec3<i32>(i % 3, (i / 3) % 3, i / 9) - vec3<i32>(1);
        let q = c + o;
        if (any(q < vec3<i32>(0)) || any(q >= vec3<i32>(n))) {
            continue;
        }
        let m = min(textureLoad(grid_cells, q, 0).x, 4.0);
        g = g - vec3<f32>(o) * m;
        all_ = all_ + m;
    }
    return g / max(all_, 1.0e-6);
}

fn flame_material(out: ptr<function, PtHit>) {
    (*out).f0 = pt.mat.x;
    (*out).rough = pt.mat.y;
    (*out).metal = ifs_metallic();
    // Off the surface by what its own cells take up.
    (*out).bias = params.fdata[1].y / params.fdata[0].w;
}

// The scene's one cast (`pt_path`): a bounce's, or a light's shadow ray.
fn pt_scene_cast(o: vec3<f32>, d: vec3<f32>, t_end: f32, travelled: f32, kind: u32) -> PtHit {
    var out: PtHit;
    let scale = params.fdata[0].w;
    let at = (flame_turn(o) - params.fdata[0].xyz) * scale;
    let g = grid_walk(at, flame_turn(d), min(t_end, 1.0e30) * scale);
    out.hit = g.hit;
    if (!g.hit || kind == PT_CAST_SHADOW) {
        return out;
    }
    out.t = g.t / scale;
    let c = textureLoad(grid_colours, g.cell / 2, 0).rgb;
    out.albedo = vec4<f32>(c * c, 1.0);
    let way = grid_normal(g.cell);
    let plain = length(way);
    var n = -d;
    // A thin sheet has mass on neither side: it faces where the ray came
    // from.
    if (plain > 0.075) {
        n = flame_turn(way / plain);
        if (dot(n, d) > 0.0) {
            n = -n;
        }
    }
    out.n = n;
    flame_material(&out);
    return out;
}

// A pixel from the picture's middle, in halves of its short side, turned
// as the picture is.
fn flame_pixel(px: vec2<f32>) -> vec2<f32> {
    let size = vec2<f32>(f32(params.width), f32(params.height));
    let t = (px + 0.5 - size * 0.5) / (min(size.x, size.y) * 0.5);
    let c = cos(-params.fdata[6].y);
    let s = sin(-params.fdata[6].y);
    return vec2<f32>(t.x * c - t.y * s, t.x * s + t.y * c);
}

// Its place in the flame's camera plane.
fn flame_plane(px: vec2<f32>) -> vec2<f32> {
    return flame_pixel(px) * 2.0 / params.fdata[6].x + params.fdata[2].xy;
}

// The sky behind a pixel. The flame's perspective is not an eye's, and
// may be none: the sky is seen through one of its own (`fdata[2].z`, the
// tangent of half its angle).
fn flame_sky(px: vec2<f32>) -> vec4<f32> {
    let q = flame_pixel(px) * params.fdata[2].z;
    let s = pt_sky_seen(normalize(flame_from_camera(vec3<f32>(q, -1.0))));
    // Over the background, as the tone map shows it.
    return vec4<f32>(s.rgb + params.fdata[24].rgb * (1.0 - s.a), 1.0);
}

// One sample of a pixel: (radiance times coverage, coverage). Where the
// sky shows, every pixel is covered: by the flame as far as its surface is
// opaque, or its density goes where that is more, and the sky behind it.
fn pt_sample(px: u32, py: u32) -> vec4<f32> {
    // The textures are the tile's.
    let origin = vec2<i32>(params.tile.xy);
    var at = vec2<i32>(i32(px), i32(py)) - origin;
    let jitter = pt_rand2() - 0.5;
    let pick = pt_rand2();
    let sky = params.fdata[24].w > 0.0;
    // An edge's pixel is part what is behind it (`edge_of`).
    let code = textureLoad(surface_colour, at, 0).w;
    let k = i32(floor(code)) % 16;
    if (k != 4 && pick.x >= fract(code)) {
        at = clamp(at + vec2<i32>(k % 3 - 1, k / 3 - 1), vec2<i32>(0), vec2<i32>(params.tile.zw) - 1);
    }
    let made = textureLoad(surface_normal, at, 0);
    let front = textureLoad(surface_colour, at, 0);
    // The opacity was found from a share of the samples; the picture has all
    // of them, and says whether there is the mass for a surface.
    let density = textureLoad(lit_picture, at, 0).a;
    let far = max(1.0 + params.fdata[6].z * made.w, 1.0e-3);
    let mass = density / max(params.fdata[24].w * far * far, 1.0e-6);
    let covers = max(min(floor(front.w / 16.0) / 15.0, smoothstep(0.5, 1.0, mass)), density / params.fdata[1].z);
    if (made.w > 1.0e37 || (sky && pick.y >= covers)) {
        if (sky) {
            return flame_sky(vec2<f32>(f32(px), f32(py)) + jitter);
        }
        return vec4<f32>(0.0);
    }
    let colour = front.rgb;
    let persp = params.fdata[6].z;
    let plane = flame_plane(vec2<f32>(at + origin));
    let place = vec3<f32>(plane * (1.0 + persp * made.w), -made.w);
    let camera = vec3<f32>(params.fdata[21].w, params.fdata[22].w, params.fdata[23].w);
    var p = flame_from_camera(place) + flame_turn(camera);
    let d = normalize(flame_from_camera(vec3<f32>(plane * persp, -1.0)));
    let belief = length(made.xyz);
    let n = normalize(flame_from_camera(made.xyz));

    var h: PtHit;
    h.hit = true;
    h.t = 0.0;
    h.n = n;
    h.albedo = vec4<f32>(colour, 1.0);
    flame_material(&h);
    pt_first(h, d);
    // Behind what the denoiser reads as no surface at all.
    pt_g_t = max(params.fdata[6].w + made.w, 1.0e-3 * params.fdata[6].w);
    // Dust has no side: a grain of it faces anywhere, and shines nowhere.
    if (pt_rand() >= belief) {
        let u = pt_rand2();
        let z = 1.0 - 2.0 * u.x;
        let r = sqrt(max(1.0 - z * z, 0.0));
        h.n = vec3<f32>(r * cos(6.283185307 * u.y), r * sin(6.283185307 * u.y), z);
        h.f0 = 0.0;
        h.metal = 0.0;
    }
    // A pixel whose depth is a little inside the mass would see nothing but
    // it: brought out toward the eye, which sees it.
    let scale = params.fdata[0].w;
    for (var i = 0; i < 16; i = i + 1) {
        let c = vec3<i32>(floor((flame_turn(p + h.n * h.bias) - params.fdata[0].xyz) * scale));
        if (any(c < vec3<i32>(0)) || any(c >= vec3<i32>(i32(params.fdata[1].x))) || textureLoad(grid_cells, c, 0).x < GRID_THIN) {
            break;
        }
        p = p - d / scale;
    }
    let light = pt_clamp(pt_path(p, d, h, false));
    // The rig's strength: at 0, the flame's own colour.
    pt_spec = pt_spec * params.fdata[1].w;
    return vec4<f32>(mix(colour, light, params.fdata[1].w), 1.0);
}
