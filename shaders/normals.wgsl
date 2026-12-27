// Solid-rendering normal estimation pass (Phase 1, à-trous pipeline).
//
// For every pixel with a surface, the camera-space normal fitted to the
// depths about it (`solid_normal`, solid_normal.wgsl; its length how far to
// believe it), written as (normal.xyz, depth) to
// an Rgba32Float texture. Pixels without depth write (0,0,0, 3e38).
//
// The à-trous smoothing passes (atrous.wgsl) then refine this texture
// before the shade pass consumes it. Shares the ShadeParams uniform (and
// its buffer) with shade.wgsl — declared identically here.

struct ShadeLight {
    dir_intensity: vec4<f32>,
    color: vec4<f32>,
}

struct ShadeParams {
    width: u32,
    height: u32,
    zoom: f32,
    rotation: f32,
    pan_x: f32,
    pan_y: f32,
    perspective_strength: f32,
    shading_strength: f32,
    ambient: f32,
    diffuse: f32,
    specular: f32,
    shininess: f32,
    ssao_strength: f32,
    ssao_radius: f32,
    surface_thickness: f32,
    depth_word_offset: u32,
    tex_y0: u32,
    tex_height: u32,
    _pad0: u32,           // use_normal_tex (unused here)
    _pad1: u32,           // gap_fill (unused here)
    // Camera + shadow + fog block (unused here; layout must match
    // shade.wgsl — same buffer): 4 camera vec4s + 2 scalar quads
    // (shadow_strength/temporal_ema/fog + background) + shadow fit
    // vec4 + shadow scalar quad.
    _pad_cam0: vec4<f32>,
    _pad_cam1: vec4<f32>,
    _pad_cam2: vec4<f32>,
    _pad_cam3: vec4<f32>,
    _pad_sp: vec4<f32>,
    _pad_fog: vec4<f32>,
    _pad_sm0: vec4<f32>,
    _pad_sm1: vec4<f32>,
    _pad_coat: vec4<f32>,
    lights: array<ShadeLight, 4>,
    _pad_even: vec2<f32>,
    depth_cell: u32,
    band_y: u32,
}

@group(0) @binding(0) var<storage, read> histogram: array<u32>;
@group(0) @binding(1) var<uniform> sp: ShadeParams;
@group(0) @binding(2) var normals_out: texture_storage_2d<rgba32float, write>;

fn depth_at(px: i32, py: i32) -> f32 {
    if (px < 0 || py < 0 || px >= i32(sp.width) || py >= i32(sp.height)) {
        return 3.0e38;
    }
    let idx = sp.depth_word_offset + u32(py) * sp.width + u32(px);
    let enc = histogram[idx];
    if (enc == 0u) {
        return 3.0e38;
    }
    let ord = ~enc;
    let bits = select(~ord, ord ^ 0x80000000u, (ord & 0x80000000u) != 0u);
    return bitcast<f32>(bits);
}

fn reconstruct(px: f32, py: f32, d: f32) -> vec3<f32> {
    let scale = f32(min(sp.width, sp.height)) * 0.25;
    let center = vec2<f32>(f32(sp.width), f32(sp.height)) * 0.5;
    var t = (vec2<f32>(px + 0.5, py + 0.5) - center) / scale;
    t = t / max(sp.zoom, 1e-6);
    let c = cos(-sp.rotation);
    let s = sin(-sp.rotation);
    t = vec2<f32>(t.x * c - t.y * s, t.x * s + t.y * c);
    t = t + vec2<f32>(sp.pan_x, sp.pan_y);
    let zr = 1.0 + sp.perspective_strength * d;
    return vec3<f32>(t * zr, -d);
}

fn depth_cell() -> i32 {
    return max(i32(sp.depth_cell), 1);
}

//__SOLID_NORMAL__

@compute @workgroup_size(8, 8, 1)
fn normals_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    // A band of a large picture's, and the 32 rows about it (`NORMALS_MARGIN`):
    // its smoothing reads 14.
    let first = max(i32(sp.tex_y0 + sp.band_y) - 32, 0);
    let at = vec2<i32>(gid.xy);
    let px = at.x;
    let py = at.y + first;
    if (px >= i32(sp.width) || py >= i32(sp.height)) {
        return;
    }
    let d = depth_at(px, py);
    if (d > 1.0e37) {
        textureStore(normals_out, at, vec4<f32>(0.0, 0.0, 0.0, 3.0e38));
        return;
    }

    textureStore(normals_out, at, solid_normal(px, py, d));
}
