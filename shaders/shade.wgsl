// Solid-rendering deferred shade pass (splat-native lighting).
//
// Runs between accumulate and tonemap (via tonemap_pass_with_input, like
// density effects): reads the accumulator (rgb = density-weighted mean
// flame color = "albedo", a = density) plus the per-pixel nearest-depth
// region the SOLID splat path maintains inside the histogram buffer, and
// writes a shaded Rgba32Float image (alpha passed through untouched so
// the tonemap's log-density math is unaffected).
//
// Per pixel:
//   1. decode nearest depth (inverted ordered-float encoding; 0 = no
//      sample → emissive pass-through),
//   2. reconstruct the camera-space position (inverting the Apophysis
//      projection: zr = 1 + persp·d, camera xy = projected xy · zr),
//   3. estimate a camera-space normal from depth differences (picking
//      the smaller of forward/backward differences per axis to avoid
//      silhouette smearing),
//   4. SSAO: spiral depth taps, occluded when a neighbor is closer than
//      the center by more than a normal-dependent bias,
//   5. Blinn-Phong: ambient + up to 4 directional lights (directions
//      precomputed host-side in camera space) with diffuse + specular,
//   6. final rgb = mix(albedo, lit, shading_strength).
//
// All reads are textureLoad / raw buffer indexing — no samplers, no
// FLOAT32_FILTERABLE dependency, WASM-clean.

struct ShadeLight {
    // xyz = normalized camera-space direction TO the light, w = intensity
    // (0 when the light is disabled — host bakes enabled into intensity).
    dir_intensity: vec4<f32>,
    // rgb = light color (linear), w unused.
    color: vec4<f32>,
}

struct ShadeParams {
    // FULL image dimensions — reconstruction and depth indexing always
    // work in full-image coordinates, even when shading a strip.
    width: u32,
    height: u32,
    // View-transform inverse inputs (must match utilities.wgsl
    // world_to_pixel_3d / project_3d_full).
    zoom: f32,
    rotation: f32,
    pan_x: f32,
    pan_y: f32,
    perspective_strength: f32,
    // Master emissive↔lit blend (0 = pass-through; the host skips the
    // whole pass at 0).
    shading_strength: f32,

    ambient: f32,
    diffuse: f32,
    specular: f32,
    shininess: f32,

    ssao_strength: f32,   // 0 = off
    ssao_radius: f32,     // world units at the surface
    // Depth-noise scale for the bilateral smooth: the nearest-depth field
    // carries Monte-Carlo variance on the order of the surface shell, so
    // neighbors within ~2 shells of the center are averaged before
    // normals are taken from the smoothed field.
    surface_thickness: f32,
    // Word offset of the depth region inside the bound buffer:
    // interactive = W*H*4 (depth region inside the histogram binding);
    // export = 0 (a dedicated full-image depth buffer).
    depth_word_offset: u32,

    // Region rendering (strip-tiled exporters): the bound input/output
    // textures cover full-width rows [tex_y0, tex_y0 + tex_height).
    // Interactive: tex_y0 = 0, tex_height = height.
    tex_y0: u32,
    tex_height: u32,
    // Bit 0: read normals from the texture at binding 4 rather than
    // estimating them inline. That texture is either the pre-smoothed
    // one this pass builds from the depth field (normals + à-trous) or
    // one a GENERATOR supplied — a distance marcher has the gradient
    // of its own field and has no reason to hand this pass a depth
    // buffer to guess from. Inline estimation is the fallback, used by
    // the strip-tiled export path where the full-image textures do not
    // exist. Either way the texture is full-image sized and indexed
    // with GLOBAL coordinates.
    //
    // Bit 1: take ambient occlusion from the texture at binding 5
    // instead of the screen-space estimate, for the same reason and
    // with the same division of labour — the generator says what the
    // geometry occludes, this pass says what the lights do.
    use_normal_tex: u32,
    // Surface closing (0 = off): fill pixels with NO sample when a ring
    // of neighbors within this radius agree they are one surface (valid
    // depths, tight spread) — closes the see-through pinholes a sparse
    // chaos game leaves in solid surfaces. Requires use_normal_tex.
    gap_fill: u32,

    // Effective camera matrix rows (world→camera: cam = E·(w − cam_pos),
    // E orthonormal), so world = cam.x·row0 + cam.y·row1 + cam.z·row2 +
    // cam_pos. Host computes E exactly as project_3d_full does
    // (utilities.wgsl build_camera_matrix + camera_transform's transposed
    // application). Used by the shadow-map lookup (world-space
    // reconstruction of the shaded point).
    cam_row0: vec4<f32>,
    cam_row1: vec4<f32>,
    cam_row2: vec4<f32>,
    cam_pos: vec4<f32>,
    // Shadow-map strength (0 = off).
    shadow_strength: f32,
    // Interactive temporal smoothing (0 = off): final = mix(current,
    // previous frame's shade output, this). During progressive
    // accumulation the shading tracks genuinely drifting data —
    // per-frame raw it reads as patchy strobing; blended over ~7 frames
    // it's a calm drift. Exports and the first post-reset frames pass 0.
    temporal_ema: f32,
    // Depth fog, applied POST-LIGHTING (0 = off). When the shade pass
    // runs, it owns fog — the host zeroes the at-splat fog so specular
    // highlights and shadows sit UNDER the fog instead of being drawn
    // on top of it (field-reported). Same formula as the at-splat
    // version: factor = 1 − exp(−strength · max(depth − start, 0)).
    fog_strength: f32,
    fog_start: f32,
    // Fog blend target (the scene background color).
    background_r: f32,
    background_g: f32,
    background_b: f32,
    // Half-angle tangent of a PINHOLE projection, with `projection`
    // below. Unused (and zero) for the splat convention.
    tan_half: f32,

    // Light-space shadow maps (Stage 2): ortho fit (xyz center,
    // w radius) matching the splat's frozen fit exactly.
    shadow_fit: vec4<f32>,
    // Word offset of map 0 inside the histogram binding; maps are
    // shadow_res² words each, light i ↔ map i. shadow_count = 0
    // disables the lookup (exports without maps, shadows off).
    shadow_word_offset: u32,
    shadow_res: u32,
    shadow_count: u32,
    // 0 = the splat pipeline's `zr = 1 − persp·z`, which is depth
    // scaling rather than a projection; 1 = a pinhole with `tan_half`.
    // The difference is confined to `reconstruct`, which is the only
    // place a pixel and a depth become a position.
    projection: u32,

    // The material's coat -- reflectance at normal incidence (0, none)
    // and roughness (GGX's alpha its square) -- and the albedo's glow
    // (docs/archive/projects/materials.md): the path tracer's, which every tier
    // reads alike.
    gloss: f32,
    roughness: f32,
    glow: f32,
    // How much of it is metal (3d-look-and-tools P4).
    metallic: f32,

    lights: array<ShadeLight, 4>,

    // How far a flame's brightness is its colour's and not its density's,
    // and the density that shows as the colour's full strength.
    even_brightness: f32,
    even_density: f32,
    depth_cell: u32,
    // The texture's row this dispatch starts at: a large export shades in
    // bands, a submission each.
    band_y: u32,
}

@group(0) @binding(0) var accum_tex: texture_2d<f32>;
// The full histogram buffer; only the depth region (offset W*H*4 words)
// is read here. Non-atomic read-only view of the same buffer the splat
// pass writes with atomics — the shade pass runs after the batch's
// compute+accumulate, so there are no concurrent writers.
@group(0) @binding(1) var<storage, read> histogram: array<u32>;
@group(0) @binding(2) var<uniform> sp: ShadeParams;
@group(0) @binding(3) var shade_out: texture_storage_2d<rgba32float, write>;
// Pre-smoothed (normal.xyz, depth) from normals.wgsl + atrous.wgsl.
// Bound to a 1x1 dummy when use_normal_tex == 0.
@group(0) @binding(4) var normal_tex: texture_2d<f32>;
// Previous frame's shade output (ping-pong partner of shade_out).
// 1×1 dummy when temporal_ema == 0 — never read then.
// Occlusion supplied by the generator, when bit 1 of `use_normal_tex`
// is set. Bound to the 1x1 dummy otherwise.
@group(0) @binding(5) var occlusion_tex: texture_2d<f32>;

@group(0) @binding(7) var prev_shade: texture_2d<f32>;

// ── Camera helpers (shadow-map lookup) ──

fn cam_to_world(c: vec3<f32>) -> vec3<f32> {
    return c.x * sp.cam_row0.xyz + c.y * sp.cam_row1.xyz + c.z * sp.cam_row2.xyz
        + sp.cam_pos.xyz;
}

// Rotation-only variants (E is orthonormal: inverse = transpose).
fn dir_to_world(c: vec3<f32>) -> vec3<f32> {
    return c.x * sp.cam_row0.xyz + c.y * sp.cam_row1.xyz + c.z * sp.cam_row2.xyz;
}
// Light-space shadow-map factor for light `li` at world position
// `wpos` (lw = world-space direction TO the light; nw = the surface's
// normal there, its length how far to believe it): 1 = fully lit,
// 0 = fully occluded, against the splat-resolution ortho depth map in the
// histogram tail. A 4x4 window of texels, weighed as a 3x3 box slides over
// them, so an edge is even whichever way it runs. The basis derivation
// must match shadow_map_splat in core/header.wgsl exactly.
fn shadow_map_factor(wpos: vec3<f32>, nw: vec3<f32>, lw: vec3<f32>, li: u32) -> f32 {
    var bu = cross(lw, vec3<f32>(0.0, 0.0, 1.0));
    if (dot(bu, bu) < 1e-6) {
        bu = cross(lw, vec3<f32>(1.0, 0.0, 0.0));
    }
    bu = normalize(bu);
    let bv = cross(lw, bu);
    let r = max(sp.shadow_fit.w, 1e-6);
    let res = f32(sp.shadow_res);
    let texel = 2.0 * r / res;
    // Looked up from off the surface, by the window's reach (3.5 texels,
    // corner to corner) times how
    // steeply it stands to the light: a slope then does not shadow itself
    // where the map's texels step across it (acne), and nothing facing the
    // light is moved (which would detach its shadow).
    let slope = length(cross(nw, lw));
    let rel = wpos + nw * (3.6 * texel * slope) - sp.shadow_fit.xyz;
    let mu = (dot(rel, bu) / r * 0.5 + 0.5) * res;
    let mv = (dot(rel, bv) / r * 0.5 + 0.5) * res;
    if (mu < 0.0 || mu >= res || mv < 0.0 || mv >= res) {
        return 1.0;
    }
    // The map's surface and the picture's are each found to a tenth of a
    // shell; and 2.5 texels, for what has no normal to be moved along.
    let my_d = dot(rel, lw) + 2.5 * texel + 0.2 * sp.surface_thickness;
    let at = vec2<f32>(mu, mv) - 0.5;
    let base = floor(at);
    let f = at - base;
    let wx = vec4<f32>(1.0 - f.x, 1.0, 1.0, f.x);
    let wy = vec4<f32>(1.0 - f.y, 1.0, 1.0, f.y);
    var lit = 0.0;
    for (var y = 0; y < 4; y = y + 1) {
        for (var x = 0; x < 4; x = x + 1) {
            let tx = u32(clamp(base.x + f32(x - 1), 0.0, res - 1.0));
            let ty = u32(clamp(base.y + f32(y - 1), 0.0, res - 1.0));
            let enc = histogram[sp.shadow_word_offset + li * sp.shadow_res * sp.shadow_res + ty * sp.shadow_res + tx];
            var open = 1.0;
            if (enc != 0u) {
                let ord = select(~enc, enc & 0x7FFFFFFFu, (enc & 0x80000000u) != 0u);
                // As far as the texel's surface is opaque (its four lowest
                // bits).
                open = select(1.0 - f32(ord & 15u) / 15.0, 1.0, bitcast<f32>(ord) <= my_d);
            }
            lit = lit + open * wx[x] * wy[y];
        }
    }
    return lit / 9.0;
}

// Decode the splat path's inverted ordered-float depth encoding.
// Returns the out-of-band sentinel 3e38 ("no sample") for empty pixels —
// NOT a sign check: legitimate depths are negative whenever geometry sits
// behind the camera plane (orthographic renders don't clip it, and any
// object straddling z = 0 has a negative-depth front surface).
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

// Camera-space position for a pixel at depth d — the inverse of
// project_3d_full's pixel mapping. Camera looks down -z; the point sits
// at camera z = -d.
fn reconstruct(px: f32, py: f32, d: f32) -> vec3<f32> {
    if (sp.projection == 1u) {
        // A pinhole: the pixel names a ray and the depth says how far
        // along it. Camera space keeps the same convention as below —
        // the eye at the origin looking down −z — so everything
        // downstream (the view vector, the specular half-angle, the
        // fog's use of `d`) is unchanged.
        let aspect = f32(sp.width) / f32(max(sp.height, 1u));
        let uv = (vec2<f32>(px + 0.5, py + 0.5)
            / vec2<f32>(f32(sp.width), f32(sp.height))) - vec2<f32>(0.5, 0.5);
        let sx = uv.x * aspect * 2.0 * sp.tan_half;
        let sy = -uv.y * 2.0 * sp.tan_half;
        return vec3<f32>(sx, sy, -1.0) * d;
    }
    let scale = f32(min(sp.width, sp.height)) * 0.25;
    let center = vec2<f32>(f32(sp.width), f32(sp.height)) * 0.5;
    var t = (vec2<f32>(px + 0.5, py + 0.5) - center) / scale;
    t = t / max(sp.zoom, 1e-6);
    let c = cos(-sp.rotation);
    let s = sin(-sp.rotation);
    t = vec2<f32>(t.x * c - t.y * s, t.x * s + t.y * c);
    t = t + vec2<f32>(sp.pan_x, sp.pan_y);
    // Perspective divide inversion: projected = camera_xy / zr with
    // zr = 1 - persp·camera_z = 1 + persp·d.
    let zr = 1.0 + sp.perspective_strength * d;
    return vec3<f32>(t * zr, -d);
}

// Final write with optional temporal blend against the previous
// frame's shade output.
fn shade_store(lx: i32, ly: i32, v: vec4<f32>) {
    var out = v;
    if (sp.temporal_ema > 0.0) {
        let prev = textureLoad(prev_shade, vec2<i32>(lx, ly), 0);
        out = mix(v, prev, sp.temporal_ema);
    }
    textureStore(shade_out, vec2<i32>(lx, ly), out);
}

// The material's coat (docs/archive/projects/materials.md), as the path tracer
// evaluates it (`escape/path_core.rs`): GGX's distribution, Smith's
// masking for one direction, Schlick's Fresnel on a scalar reflectance.
fn coat_d(nh: f32, a2: f32) -> f32 {
    let k = nh * nh * (a2 - 1.0) + 1.0;
    return a2 / (3.141592654 * k * k);
}

fn coat_g1(nx: f32, a2: f32) -> f32 {
    return 2.0 * nx / (nx + sqrt(a2 + (1.0 - a2) * nx * nx));
}

//
// Its value at grazing is 1 for anything that reflects 2% or more head on,
// and falls to 0 with the reflectance below that (the usual rule: nothing
// real reflects less), so a coat turned up from 0 comes in gradually
// rather than lighting every edge at once.
fn coat_f90(f0: f32) -> f32 {
    return clamp(50.0 * f0, 0.0, 1.0);
}

fn coat_fresnel(f0: f32, c: f32) -> f32 {
    let m = clamp(1.0 - c, 0.0, 1.0);
    let m2 = m * m;
    return f0 + (coat_f90(f0) - f0) * m2 * m2 * m;
}

// Schlick's Fresnel on a coloured reflectance: a metal's.
fn coat_fresnel3(f0: vec3<f32>, c: f32) -> vec3<f32> {
    let m = clamp(1.0 - c, 0.0, 1.0);
    let m2 = m * m;
    let f90 = coat_f90(max(f0.x, max(f0.y, f0.z)));
    return f0 + max(vec3<f32>(f90, f90, f90) - f0, vec3<f32>(0.0, 0.0, 0.0)) * (m2 * m2 * m);
}

// `coat_ess` and `coat_energy`, generated from the path tracer's fit
// (`renderer::coat::coat_energy_wgsl`), spliced here at load.
//__COAT_ENERGY__

// Pixels between depths found apart (the exporter's cells).
// The picture's row the normals' texture begins at, as normals.wgsl's.
fn normals_from() -> i32 {
    return max(i32(sp.tex_y0 + sp.band_y) - 32, 0);
}

fn depth_cell() -> i32 {
    return max(i32(sp.depth_cell), 1);
}

//__SOLID_NORMAL__

// At a surface's edge a pixel is part that surface, part what is behind
// it, and holds the front's samples alone: too few, for the part it covers,
// and dark for it. This says which neighbour shows what is behind (`xy`, a
// step), and how much of the pixel the front covers (`z`: 1, not an edge):
// its samples, over those of the pixels inside the edge.
//
// An edge is a jump away to a neighbour's depth, over twice the shell and
// the step from the pixel on its other side, so that a slope is none; or
// half of them, where the pixel has under half the samples of either side,
// as where a ball comes down near a floor.
//
// A pixel behind the edge may be part front too, and have found what is
// behind for its surface: it holds under 0.6 of the samples of the pixels
// away from the edge, and the step is then to the front.
fn edge_of(lx: i32, ly: i32) -> vec3<f32> {
    let none = vec3<f32>(0.0, 0.0, 1.0);
    if (sp.projection == 1u) {
        return none;
    }
    let y0 = i32(sp.tex_y0);
    let d = depth_at(lx, ly + y0);
    if (d > 1.0e37) {
        return none;
    }
    let shell = max(sp.surface_thickness, 0.0005);
    let own = textureLoad(accum_tex, vec2<i32>(lx, ly), 0).a;
    var best = 0.0;
    var reach = 0.0;
    var step = vec2<i32>(0, 0);
    var front = 0.0;
    var front_step = vec2<i32>(0, 0);
    for (var k = 0; k < 9; k = k + 1) {
        let o = vec2<i32>(k % 3 - 1, k / 3 - 1);
        if (k == 4 || ly + o.y < 0 || ly + o.y >= i32(sp.tex_height)) {
            continue;
        }
        let behind = depth_at(lx + o.x, ly + y0 + o.y);
        let inside = depth_at(lx - o.x, ly + y0 - o.y);
        if (behind > 1.0e37 || inside > 1.0e37) {
            continue;
        }
        var least = 2.0;
        if (ly - o.y >= 0 && ly - o.y < i32(sp.tex_height)) {
            let sides = min(textureLoad(accum_tex, vec2<i32>(lx, ly) + o, 0).a, textureLoad(accum_tex, vec2<i32>(lx, ly) - o, 0).a);
            least = select(2.0, 0.5, own < 0.5 * sides);
        }
        let slope = max(shell, abs(d - inside));
        let jump = behind - d - least * slope;
        let nearer = d - behind - 2.0 * slope;
        if (jump <= best && nearer <= front) {
            continue;
        }
        // Surfaces both, and no dust: a step farther each is where it was
        // going, against the jump.
        let farther = depth_at(lx + 2 * o.x, ly + y0 + 2 * o.y);
        let deeper = depth_at(lx - 2 * o.x, ly + y0 - 2 * o.y);
        if (max(abs(farther - behind), abs(deeper - inside)) < 0.5 * abs(behind - d)) {
            if (nearer > front) {
                front = nearer;
                front_step = o;
                continue;
            }
            best = jump;
            reach = max(jump, 2.0 * abs(d - inside));
            step = o;
        }
    }
    let covered = best <= 0.0;
    if (covered) {
        if (front <= 0.0) {
            return none;
        }
        reach = front;
        step = front_step;
    }
    // Two pixels in, where that is still the surface: the first may be an
    // edge itself.
    var full = 0.0;
    for (var i = 1; i <= 2; i = i + 1) {
        let q = vec2<i32>(lx, ly) - i * step;
        if (q.x < 0 || q.y < 0 || q.x >= i32(sp.width) || q.y >= i32(sp.tex_height)) {
            break;
        }
        if (abs(depth_at(q.x, q.y + y0) - d) > reach) {
            break;
        }
        full = max(full, textureLoad(accum_tex, q, 0).a);
    }
    if (full <= own || (covered && own > 0.6 * full)) {
        return none;
    }
    return vec3<f32>(vec2<f32>(step), max(own / full, 0.02));
}

@compute @workgroup_size(8, 8, 1)
fn shade_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= sp.width || gid.y + sp.band_y >= sp.tex_height) {
        return;
    }
    let lx = i32(gid.x);
    let ly = i32(gid.y + sp.band_y);
    let edge = edge_of(lx, ly);
    var out = vec4<f32>(0.0);
    for (var i = 0; i < 2; i = i + 1) {
        let c = shade_pixel(lx + i * i32(edge.x), ly + i * i32(edge.y));
        if (i == 0) {
            out = c;
            if (edge.z >= 1.0) {
                break;
            }
        } else {
            // As bright as the surface inside the edge, for its part.
            let whole = out.a * pow(1.0 / edge.z, 1.0 - sp.even_brightness);
            out = vec4<f32>(mix(c.rgb, out.rgb, edge.z), mix(c.a, whole, edge.z));
        }
    }
    shade_store(lx, ly, out);
}

// A pixel's surface, as it is lit: its depth, colour, the density that
// shows it, its normal and how far to believe that. Not found: nothing
// there, or nothing to light.
struct Surface {
    found: bool,
    d: f32,
    albedo: vec3<f32>,
    alpha: f32,
    n: vec3<f32>,
    belief: f32,
}

fn surface_at(lx: i32, ly: i32) -> Surface {
    var none: Surface;
    none.found = false;
    // Local (texture) vs global (image) coordinates: albedo reads and the
    // output write are texture-local; depth, reconstruction, and SSAO use
    // full-image coordinates so strips shade identically to a one-shot.
    let px = lx;
    let py = ly + i32(sp.tex_y0);
    let accum = textureLoad(accum_tex, vec2<i32>(lx, ly), 0);

    var d = depth_at(px, py);

    // ── Depth-buffer shading (splat-native pipeline) ─────────────────
    var albedo = accum.rgb;
    var alpha_out = accum.a;
    var fill_normal = vec3<f32>(0.0);
    var has_fill_normal = false;
    var filled = false;

    if (d > 1.0e37) {
        // No sample here. Surface closing: if a ring of neighbors agree
        // they're one continuous surface, synthesize this pixel from
        // them (density-weighted so sparse neighbors grow in smoothly) —
        // the chaos game leaves pinholes wherever the IFS measure is
        // thin, and those read as see-through geometry.
        if ((sp.use_normal_tex & 1u) != 0u && sp.gap_fill > 0u) {
            let win = max(sp.surface_thickness, 0.005) * 6.0;
            for (var g = 1; g <= i32(sp.gap_fill); g = g + 1) {
                var cnt = 0.0;
                var dmin = 3.0e38;
                var dmax = -3.0e38;
                var wsum = 0.0;
                var dsum = 0.0;
                var nsum = vec3<f32>(0.0);
                var asum_rgb = vec3<f32>(0.0);
                var asum_a = 0.0;
                for (var k = 0; k < 8; k = k + 1) {
                    var ox = 0; var oy = 0;
                    switch (k) {
                        case 0: { ox = g; oy = 0; }
                        case 1: { ox = -g; oy = 0; }
                        case 2: { ox = 0; oy = g; }
                        case 3: { ox = 0; oy = -g; }
                        case 4: { ox = g; oy = g; }
                        case 5: { ox = -g; oy = g; }
                        case 6: { ox = g; oy = -g; }
                        default: { ox = -g; oy = -g; }
                    }
                    let sx = px + ox;
                    let sy = py + oy;
                    if (sx < 0 || sy < 0 || sx >= i32(sp.width) || sy >= i32(sp.height)) {
                        continue;
                    }
                    let nt = textureLoad(normal_tex, vec2<i32>(sx, sy - normals_from()), 0);
                    if (nt.w > 1.0e37) {
                        continue;
                    }
                    let acc_n = textureLoad(accum_tex, vec2<i32>(lx + ox, ly + oy), 0);
                    let wn = acc_n.a;
                    cnt = cnt + 1.0;
                    dmin = min(dmin, nt.w);
                    dmax = max(dmax, nt.w);
                    wsum = wsum + wn;
                    dsum = dsum + nt.w * wn;
                    nsum = nsum + nt.xyz * wn;
                    asum_rgb = asum_rgb + acc_n.rgb * wn;
                    asum_a = asum_a + acc_n.a;
                }
                // Fill only when most of the ring is surface AND it's
                // ONE surface (tight depth spread) — silhouette gaps
                // between different surfaces stay open.
                if (cnt >= 5.0 && (dmax - dmin) < win && wsum > 1e-6) {
                    d = dsum / wsum;
                    let nl = length(nsum);
                    if (nl > 1e-9) {
                        fill_normal = nsum / nl;
                        has_fill_normal = true;
                    }
                    albedo = asum_rgb / wsum;
                    alpha_out = asum_a / cnt;
                    filled = true;
                    break;
                }
            }
        }
        if (!filled) {
            // Genuinely empty — emissive pass-through.
            return none;
        }
    }

    // A pixel alone among its neighbours is taken from them. Either they
    // agree on another depth -- a stray sample's pixel, dark for having
    // gathered nothing behind it, or one that has not met its surface yet
    // (in front, only where it is dark: a bright point is a point). Or it is
    // far darker than all of them but one, whatever the depths: in a haze
    // just thin enough to be a surface in one pixel and not in the next,
    // none agree. (But one: so a dark line stays.)
    var lone = false;
    if (!filled && sp.projection != 1u) {
        let shell = max(sp.surface_thickness, 0.0005);
        // Of the neighbours at another depth, and of all.
        var others = 0.0;
        var like = 0;
        var lo = 3.0e38;
        var hi = -3.0e38;
        var depth = 0.0;
        var other = vec4<f32>(0.0);
        var taken = 0.0;
        var every = vec4<f32>(0.0);
        var count = 0.0;
        var middle = 0.0;
        var least = vec2<f32>(3.0e38, 3.0e38);
        for (var k = 0; k < 9; k = k + 1) {
            let ox = k % 3 - 1;
            let oy = k / 3 - 1;
            let nd = depth_at(px + ox, py + oy);
            if (k == 4 || nd > 1.0e37) {
                continue;
            }
            // A strip's edge has neighbours in the next one, unread here.
            let read = ly + oy >= 0 && ly + oy < i32(sp.tex_height);
            var a = vec4<f32>(0.0);
            if (read) {
                a = textureLoad(accum_tex, vec2<i32>(lx + ox, ly + oy), 0);
                every = every + vec4<f32>(a.rgb * a.a, a.a);
                count = count + 1.0;
                middle = middle + nd;
                least = select(vec2<f32>(least.x, min(least.y, a.a)), vec2<f32>(a.a, least.x), a.a < least.x);
            }
            if (abs(nd - d) <= 2.0 * shell) {
                like = like + 1;
                continue;
            }
            others = others + 1.0;
            lo = min(lo, nd);
            hi = max(hi, nd);
            depth = depth + nd;
            if (read) {
                other = other + vec4<f32>(a.rgb * a.a, a.a);
                taken = taken + 1.0;
            }
        }
        if (others >= 5.0 && like <= 1 && other.a > 0.0) {
            depth = depth / others;
            let away = depth - d;
            if (hi - lo < 0.5 * abs(away) && (away < 0.0 || accum.a < 0.5 * other.a / taken)) {
                lone = true;
                d = depth;
                albedo = other.rgb / other.a;
                alpha_out = other.a / taken;
            }
        }
        if (!lone && count >= 7.0 && accum.a < 0.35 * least.y) {
            lone = true;
            albedo = every.rgb / every.a;
            alpha_out = every.a / count;
            // The depth of the one nearest their mean: a mean of depths that
            // disagree is nowhere.
            var best = 3.0e38;
            for (var k = 0; k < 9; k = k + 1) {
                let nd = depth_at(px + k % 3 - 1, py + k / 3 - 1);
                if (k != 4 && nd < 1.0e37 && abs(nd - middle / count) < best) {
                    best = abs(nd - middle / count);
                    d = nd;
                }
            }
        }
    }

    var n: vec3<f32>;
    if (filled) {
        n = select(vec3<f32>(0.0, 0.0, 1.0), fill_normal, has_fill_normal);
    } else if ((sp.use_normal_tex & 1u) != 0u && !lone) {
        // Pre-computed + à-trous-smoothed normal.
        let made = textureLoad(normal_tex, vec2<i32>(px, py - normals_from()), 0);
        n = made.xyz;
        if (sp.projection != 1u) {
            d = made.w;
        }
        if (length(n) < 1e-6) {
            return none;
        }
    } else {
        // A lone pixel's, from the depth it was given; unsmoothed.
        let made = solid_normal(px, py, d);
        n = made.xyz;
        d = made.w;
    }
    // How far to believe it (its length), and no farther than the surface is
    // one: a pixel whose mass makes no surface has no side to be lit on.
    var belief = 1.0;
    if (sp.projection != 1u) {
        belief = min(min(length(n), 1.0), opacity_at(px, py));
    }
    return Surface(true, d, albedo, alpha_out, normalize(n), belief);
}

// The surfaces for the path tracer (`renderer::flame_path`): the colour,
// with the edge (`edge_of`) in its w -- the step to what is behind as
// 0 to 8 (4, no edge), plus 16 for each fifteenth the surface is opaque,
// and how much of the pixel the front covers -- and the normal, its length
// how far to believe it, with the depth.
@group(0) @binding(8) var surface_colour: texture_storage_2d<rgba32float, write>;
@group(0) @binding(9) var surface_normal: texture_storage_2d<rgba32float, write>;

@compute @workgroup_size(8, 8, 1)
fn surface_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= sp.width || gid.y + sp.band_y >= sp.tex_height) {
        return;
    }
    // A band's own textures begin at it.
    let at = vec2<i32>(gid.xy);
    let px = at + vec2<i32>(0, i32(sp.band_y));
    let edge = edge_of(px.x, px.y);
    var code = 4.0;
    if (edge.z < 1.0) {
        code = edge.x + 1.0 + (edge.y + 1.0) * 3.0 + min(edge.z, 0.999);
    }
    let s = surface_at(px.x, px.y);
    if (!s.found) {
        textureStore(surface_colour, at, vec4<f32>(0.0, 0.0, 0.0, code));
        textureStore(surface_normal, at, vec4<f32>(0.0, 0.0, 0.0, 3.0e38));
        return;
    }
    var opacity = opacity_at(px.x, px.y);
    if (depth_at(px.x, px.y) > 1.0e37) {
        // Filled in from its neighbours, and as opaque as they are.
        var sum = vec2<f32>(0.0);
        for (var k = 0; k < 9; k = k + 1) {
            let q = px + vec2<i32>(k % 3 - 1, k / 3 - 1);
            if (depth_at(q.x, q.y) < 1.0e37) {
                sum = sum + vec2<f32>(opacity_at(q.x, q.y), 1.0);
            }
        }
        opacity = sum.x / max(sum.y, 1.0);
    }
    code = code + 16.0 * round(opacity * 15.0);
    textureStore(surface_colour, at, vec4<f32>(s.albedo, code));
    textureStore(surface_normal, at, vec4<f32>(s.n * max(s.belief, 1.0e-3), s.d));
}

fn shade_pixel(lx: i32, ly: i32) -> vec4<f32> {
    let px = lx;
    let py = ly + i32(sp.tex_y0);
    let surface = surface_at(lx, ly);
    if (!surface.found) {
        return textureLoad(accum_tex, vec2<i32>(lx, ly), 0);
    }
    let d = surface.d;
    let albedo = surface.albedo;
    var alpha_out = surface.alpha;
    let n = surface.n;
    let belief = surface.belief;
    let pos = reconstruct(f32(px), f32(py), d);

    // SSAO: spiral taps. A tap occludes by how high its surface point
    // stands over this one's tangent plane -- the sine of its elevation,
    // so that a slope does not occlude itself and nothing switches on at a
    // line -- and less the farther it is, so that distant foreground does
    // not darken the background. Dust, which has no plane, has none.
    var ao = 1.0;
    if ((sp.use_normal_tex & 2u) != 0u) {
        // The generator's own occlusion. A screen-space estimate
        // reconstructs what it can from neighbouring depths; a marcher
        // asks the distance field directly and can also fold in a
        // shadow it actually traced, so when one is offered it REPLACES
        // the estimate rather than multiplying with it.
        ao = clamp(textureLoad(occlusion_tex, vec2<i32>(px, py), 0).x, 0.0, 1.0);
    } else if (sp.ssao_strength > 0.0) {
        let scale = f32(min(sp.width, sp.height)) * 0.25;
        let zr = 1.0 + sp.perspective_strength * d;
        let radius_px = max(sp.ssao_radius * scale * sp.zoom / max(zr, 1e-3), 1.5);
        var occl = 0.0;
        var taps = 0.0;
        let reach = 4.0 * sp.ssao_radius + 1e-6;
        // A depth's own error is no height.
        let bias = 0.5 * sp.surface_thickness;
        for (var i = 0; i < 24; i = i + 1) {
            let ang = f32(i) * 2.39996323;          // golden angle spiral
            let r = radius_px * sqrt((f32(i) + 0.5) / 24.0);
            let sx = px + i32(round(cos(ang) * r));
            let sy = py + i32(round(sin(ang) * r));
            let sd = depth_at(sx, sy);
            if (sd > 1.0e37) {
                continue;
            }
            taps = taps + 1.0;
            let to = reconstruct(f32(sx), f32(sy), sd) - pos;
            let far = max(length(to), 1e-6);
            let near = clamp(1.0 - far / reach, 0.0, 1.0);
            occl = occl + clamp((dot(to, n) - bias) / far, 0.0, 1.0) * near;
        }
        if (taps > 0.0) {
            // Twice: a wall at a floor's edge stands over half the taps.
            ao = 1.0 - sp.ssao_strength * belief * min(2.0 * occl / taps, 1.0);
        }
    }

    // Blinn-Phong with camera-space directional lights, plus
    // splat-resolution shadow maps (Stage 2) -- under the material's coat,
    // evaluated as the path tracer's direct light is (GGX, Smith, Schlick;
    // the diffuse taking what the Fresnel does not), the coat reflecting
    // the ambient sky at this view; and the glow.
    // A metal's (P4) reflectance is the albedo's colour, with nothing
    // under it; either is given back what single scattering loses.
    // The eye: at camera z = 1/perspective in the splat's projection
    // (`zr = 1 - persp * z` is zero there), so the way to it is this, and
    // straight down z when orthographic; a pinhole's is the origin.
    let to_eye = vec3<f32>(-sp.perspective_strength * pos.xy, 1.0 - sp.perspective_strength * pos.z);
    let v = select(normalize(to_eye), normalize(-pos), sp.projection == 1u);
    let f0 = clamp(sp.gloss, 0.0, 1.0);
    let metal = clamp(sp.metallic, 0.0, 1.0);
    let coated = f0 > 0.0 || metal > 0.0;
    let f0c = mix(vec3<f32>(f0, f0, f0), albedo, metal);
    let rough = clamp(sp.roughness, 0.02, 1.0);
    let a2 = max(rough * rough, 1.0e-4) * max(rough * rough, 1.0e-4);
    let nv = max(dot(n, v), 1.0e-4);
    let energy = coat_energy(f0c, nv, rough);
    let coat_v = select(0.0, coat_fresnel(f0, nv), f0 > 0.0);
    let refl_v = select(vec3<f32>(0.0, 0.0, 0.0), coat_fresnel3(f0c, nv), coated);
    var lit = albedo * (sp.ambient * ao * ((1.0 - metal) * (1.0 - coat_v))) + refl_v * (sp.ambient * ao);
    lit = lit + albedo * max(sp.glow, 0.0);
    let p1_shadows = sp.shadow_count > 0u && sp.shadow_strength > 0.0;
    var p1_wpos = vec3<f32>(0.0);
    var p1_nw = vec3<f32>(0.0);
    if (p1_shadows) {
        p1_wpos = cam_to_world(pos);
        p1_nw = dir_to_world(n * belief);
    }
    for (var li = 0; li < 4; li = li + 1) {
        let intensity = sp.lights[li].dir_intensity.w;
        if (intensity <= 0.0) {
            continue;
        }
        let l = sp.lights[li].dir_intensity.xyz;
        let lcol = sp.lights[li].color.rgb * intensity;
        // What faces nowhere takes the light as it falls on every side at
        // once: a ball's mean, a quarter.
        let faced = dot(n, l);
        let ndotl = max(faced, 0.0);
        let even = mix(0.25, ndotl, belief);
        var shadow = 1.0;
        if (p1_shadows && even > 0.0) {
            shadow = mix(1.0, shadow_map_factor(p1_wpos, p1_nw, dir_to_world(l), u32(li)), sp.shadow_strength);
        }
        var diff = 1.0;
        if (coated && ndotl > 0.0) {
            let hc = normalize(l + v);
            let vh = max(dot(v, hc), 0.0);
            let dg = 3.141592654 * coat_d(max(dot(n, hc), 0.0), a2) * coat_g1(ndotl, a2) * coat_g1(nv, a2) / (4.0 * ndotl * nv);
            lit = lit + lcol * coat_fresnel3(f0c, vh) * energy * (dg * ndotl * shadow * belief);
            diff = (1.0 - metal) * select(1.0, 1.0 - coat_fresnel(f0, vh), f0 > 0.0);
        }
        lit = lit + albedo * lcol * (sp.diffuse * diff * even * ao * shadow);
        if (sp.specular > 0.0 && ndotl > 0.0) {
            let hh = normalize(l + v);
            let spec = pow(max(dot(n, hh), 0.0), max(sp.shininess, 1.0));
            lit = lit + lcol * (sp.specular * spec * shadow * belief);
        }
    }

    var rgb = mix(albedo, lit, clamp(sp.shading_strength, 0.0, 1.0));
    // Depth fog AFTER lighting: distant lit surfaces (speculars,
    // shadows and all) fade toward the background, like atmosphere —
    // not the other way around.
    if (sp.fog_strength > 0.0 && d < 1.0e37) {
        let fog_factor = 1.0 - exp(-sp.fog_strength * max(d - sp.fog_start, 0.0));
        // The background arrives as the sRGB the user picked; `rgb` is
        // linear. Decode it as the tonemap does before compositing
        // (`srgb_to_linear` there: the 2.2 power), or the fog heads for
        // a colour lighter than the background behind it.
        let background = pow(max(vec3<f32>(sp.background_r, sp.background_g, sp.background_b), vec3<f32>(0.0)), vec3<f32>(2.2));
        rgb = mix(rgb, background, fog_factor);
    }
    if (sp.even_brightness > 0.0 && alpha_out > 0.0) {
        let even = sp.even_brightness * opacity_at(px, py);
        alpha_out = pow(alpha_out, 1.0 - even) * pow(sp.even_density, even);
    }
    if (sp.projection != 1u) {
        // A surface turned away has more of itself in a pixel, and is no
        // brighter for it, or a ball wears a light rim. One at 45 degrees
        // stays as bright as its samples make it.
        alpha_out = alpha_out * mix(1.0, 1.41421356 * nv, belief);
    }
    return vec4<f32>(rgb, alpha_out);
}
