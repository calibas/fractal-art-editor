// Accumulate pass — consumes the sample stream produced by the unified
// iteration shader (with OUTPUT_HISTOGRAM_DIRECT=false) and atomic-adds
// each sample into the right slot of a histogram buffer.
//
// The histogram is laid out flat row-major (same as the direct-histogram
// output the interactive renderer writes to, see main_template.wgsl):
// 4× u32 per pixel — R, G, B, density. Per-pixel base index =
// (pixel_y - bound_y_start) × bound_width + (pixel_x - bound_x_start),
// with `bound_*` describing the histogram region this dispatch is bound
// to.
//
// The bound region lets one dispatch act on a sub-tile of the full
// histogram, so a multi-tile render can pipeline iterate→accumulate
// per tile (Phase 5) or per tile-batch. Samples landing outside the
// bound region get dropped — bin them with an outer dispatch loop, not
// inside the shader.
//
// One thread per sample (workgroup_size 64 along x, dispatch sized to
// the sample-count read back from the counter). See
// docs/archive/projects/unified-render-pipeline.md.

struct Sample {
    x: f32,
    y: f32,
    r: f32,
    g: f32,
    b: f32,
    // Density weight (depth-density compensation; 1.0 = neutral).
    // Scales all four histogram adds below.
    weight: f32,
    // Solid rendering: camera-space depth (positive = in front of the
    // camera). Only meaningful when the iteration shader was built with
    // SOLID; 0 otherwise.
    depth: f32,
    // A forced sample's own share of `weight` (Focused Rendering's
    // `ct_weight`); 0 from the plain render.
    forced: f32,
}

struct AccumulateParams {
    // X/Y origin of the histogram region the dispatch is bound to,
    // in full-image pixel coords. Samples landing outside
    // [bound_x, bound_x + bound_width) × [bound_y, bound_y + bound_height)
    // are dropped.
    bound_x: u32,
    bound_y: u32,
    bound_width: u32,
    bound_height: u32,

    // Sample count actually written by the iteration shader (read from
    // the atomic sample counter on host before dispatch). Threads with
    // global_id.x >= sample_count exit early.
    sample_count: u32,

    // Color scale applied to clamp(r,g,b) before atomic-adding into the
    // histogram, mirroring the direct path's `histogram_color_scale`
    // multiplier so the accumulation precision matches across modes.
    color_scale: f32,

    // Solid rendering (0 = off). When active, the bound histogram region
    // carries one extra u32 per pixel at offset bound_width*bound_height*4
    // — the pixel's surface, found before anything is plotted (`find_main`)
    // and only read here. Samples deeper than it + surface_thickness get
    // weight *= (1 - solid_strength x its opacity).
    solid_strength: f32,
    surface_thickness: f32,
    // `find_main`: the counts a cell keeps, how many pixels wide a cell is
    // (more than one where an image's cells would not fit), and the word
    // the shadow maps' surfaces begin at. `bound_width` x `bound_height` is
    // then the grid of cells.
    slices: u32,
    cell: u32,
    maps_offset: u32,
    // ...and the word the ranges and counts begin at.
    aux_offset: u32,
    // ── Light-space shadow maps (Stage 2, export path) ──
    // shadow_count = 0 disables the splat. Sample coords are FULL-image
    // pixels; the world position is reconstructed from (pixel, depth)
    // with the same inversion as shade.wgsl, so the full view transform
    // rides along. Layout mirrors src/export/accumulate.rs exactly.
    full_width: u32,
    full_height: u32,
    shadow_count: u32,
    // Word offset of the 2-word occlusion-survival counter pair inside
    // the shadow_maps binding (after the maps when they exist, 0 in the
    // small stand-in buffer otherwise). See main_template.wgsl for why
    // the renorm needs occlusion-only counters.
    occ_stats_offset: u32,
    zoom: f32,
    rotation: f32,
    pan_x: f32,
    pan_y: f32,
    persp: f32,
    // Whether the solid is lit (its shade pass runs).
    lit: u32,
    // `find_main`: the cells' tiles, log2 of their side (0: none) and, from
    // the fourth bit, one sample in 2^this is counted in them; and the word
    // they begin at.
    tiles: u32,
    tile_offset: u32,
    // Effective world→camera rotation rows (world = Σ cam_i · row_i +
    // cam_pos; see shade_pass.rs::effective_camera_rows).
    cam_row0: vec4<f32>,
    cam_row1: vec4<f32>,
    cam_row2: vec4<f32>,
    cam_pos: vec4<f32>,
    // xyz = map center, w = bounding radius (must match the lookup).
    shadow_fit: vec4<f32>,
    // xyz = world direction TO each light, w = enabled.
    shadow_dirs: array<vec4<f32>, 4>,
}

// `v` rounded to a whole number by chance, `u` in [0, 1): down, or up
// with the chance of its fraction, so the mean is `v`.
fn sample_round(v: f32, u: f32) -> u32 {
    return u32(max(v, 0.0) + u);
}

@group(0) @binding(0) var<storage, read> samples: array<Sample>;
@group(0) @binding(1) var<uniform> ap: AccumulateParams;
@group(0) @binding(2) var<storage, read_write> histogram: array<atomic<u32>>;
// The occlusion-survival counters, at `occ_stats_offset`: after the
// light-space shadow maps' surfaces (4 × 1024² words, which `find_main`
// found and the shade pass reads), or alone.
@group(0) @binding(3) var<storage, read_write> shadow_maps: array<atomic<u32>>;

//__SURFACE_SAMPLE__

// Camera-space position for a FULL-image pixel at camera depth d —
// identical inversion to shade.wgsl::reconstruct.
fn sm_reconstruct(px: f32, py: f32, d: f32) -> vec3<f32> {
    let scale = f32(min(ap.full_width, ap.full_height)) * 0.25;
    let center = vec2<f32>(f32(ap.full_width), f32(ap.full_height)) * 0.5;
    var t = (vec2<f32>(px + 0.5, py + 0.5) - center) / scale;
    t = t / max(ap.zoom, 1e-6);
    let c = cos(-ap.rotation);
    let sn = sin(-ap.rotation);
    t = vec2<f32>(t.x * c - t.y * sn, t.x * sn + t.y * c);
    t = t + vec2<f32>(ap.pan_x, ap.pan_y);
    let zr = 1.0 + ap.persp * d;
    return vec3<f32>(t * zr, -d);
}

// Count one sample toward every casting light's map. The basis derivation
// must match shadow_map_splat (core/header.wgsl) and shadow_map_factor
// (shade.wgsl) exactly. A casting light's `w` is 1 + its place among the
// maps being found.
fn sm_splat(wpos: vec3<f32>) {
    let rel = wpos - ap.shadow_fit.xyz;
    for (var li = 0u; li < ap.shadow_count; li = li + 1u) {
        let ld = ap.shadow_dirs[li];
        if (ld.w < 1.5) {
            continue;
        }
        let l_dir = ld.xyz;
        var bu = cross(l_dir, vec3<f32>(0.0, 0.0, 1.0));
        if (dot(bu, bu) < 1e-6) {
            bu = cross(l_dir, vec3<f32>(1.0, 0.0, 0.0));
        }
        bu = normalize(bu);
        let bv = cross(l_dir, bu);
        let r = max(ap.shadow_fit.w, 1e-6);
        let mu = dot(rel, bu) / r * 0.5 + 0.5;
        let mv = dot(rel, bv) / r * 0.5 + 0.5;
        if (mu < 0.0 || mu >= 1.0 || mv < 0.0 || mv >= 1.0) {
            continue;
        }
        let res = 1024u;
        let tx = min(u32(mu * f32(res)), res - 1u);
        let ty = min(u32(mv * f32(res)), res - 1u);
        let texel = (u32(ld.w) - 2u) * (res * res) + ty * res + tx;
        let aux = ap.aux_offset + (ap.bound_width * ap.bound_height + texel) * (ap.slices + 2u);
        let ignored = surface_sample(ap.maps_offset + texel, aux, -dot(rel, l_dir), ap.slices, false);
    }
}

// `tile_sample` (core/header.wgsl), of the search's cells.
fn find_tile(at: vec2<f32>, d: f32, i: u32) {
    let shift = ap.tiles & 7u;
    if (shift == 0u || (i & ((1u << (ap.tiles >> 3u)) - 1u)) != 0u) {
        return;
    }
    let size = vec2<u32>(ap.bound_width, ap.bound_height);
    let across = (size + (1u << shift) - 1u) >> vec2<u32>(shift);
    let of_four = (size + 3u) >> vec2<u32>(2u);
    let tile = vec2<u32>(at) >> vec2<u32>(shift);
    let slot = ap.tile_offset + (select(0u, of_four.x * of_four.y, shift == 3u) + tile.y * across.x + tile.x) * 40u;
    let slope = vec2<f32>(bitcast<f32>(atomicLoad(&histogram[slot + 1u])), bitcast<f32>(atomicLoad(&histogram[slot + 2u])));
    let level = d - dot(slope, at - (vec2<f32>(tile) + 0.5) * f32(1u << shift));
    let ignored = surface_sample(slot, slot + 5u, level, 32u, false);
}

// Solid rendering, before anything is plotted: where each pixel's surface
// is, and each shadow map texel's (`export::surface`). `histogram` is then
// the cells: their surfaces, the maps', and the ranges and counts of both.
@compute @workgroup_size(64, 1, 1)
fn find_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= ap.sample_count) {
        return;
    }
    let s = samples[gid.x];
    if (!(s.x >= 0.0 && s.y >= 0.0 && s.x < f32(ap.full_width) && s.y < f32(ap.full_height))) {
        return;
    }
    let cell = (u32(s.y) / ap.cell) * ap.bound_width + u32(s.x) / ap.cell;
    let ignored = surface_sample(cell, ap.aux_offset + cell * (ap.slices + 2u), s.depth, ap.slices, false);
    find_tile(vec2<f32>(s.x, s.y) / f32(ap.cell), s.depth, gid.x);
    if (ap.shadow_count > 0u) {
        let cpos = sm_reconstruct(floor(s.x), floor(s.y), s.depth);
        sm_splat(ap.cam_pos.xyz
            + cpos.x * ap.cam_row0.xyz
            + cpos.y * ap.cam_row1.xyz
            + cpos.z * ap.cam_row2.xyz);
    }
}

@compute @workgroup_size(64, 1, 1)
fn accumulate_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if (idx >= ap.sample_count) {
        return;
    }
    let s = samples[idx];

    // Reject samples outside the bound histogram region. Coords come
    // from the iteration shader as f32 pixel positions (it converts
    // from world space and stores the pixel, and for a solid the place
    // in it as the fraction); cast
    // to i32 so out-of-range values fail the bounds check rather than
    // wrapping when rounded into u32.
    let px = i32(s.x);
    let py = i32(s.y);
    let bx0 = i32(ap.bound_x);
    let by0 = i32(ap.bound_y);
    let bx1 = bx0 + i32(ap.bound_width);
    let by1 = by0 + i32(ap.bound_height);
    if (px < bx0 || px >= bx1 || py < by0 || py >= by1) {
        return;
    }

    let local_x = u32(px - bx0);
    let local_y = u32(py - by0);
    let pixel_idx = local_y * ap.bound_width + local_x;
    let base = pixel_idx * 4u;

    // Solid rendering: the pixel's surface, from this tile's depth region.
    // Runtime-gated (this pass is export-only, not the hot interactive
    // loop) — with solid off the region doesn't exist and this block never
    // touches it. A word of 0 is a pixel the search never hit: all is let
    // through.
    var solid_weight = 1.0;
    if (ap.solid_strength > 0.0) {
        let word = atomicLoad(&histogram[ap.bound_width * ap.bound_height * 4u + pixel_idx]);
        let near = surface_decode(word);
        if (word != 0u && s.depth > near.x + ap.surface_thickness) {
            // ...measured where the sample is in the pixel (the direct
            // path's test).
            let px_world = 4.0 * max(1.0 + ap.persp * near.x, 1.0e-3) / (f32(min(ap.full_width, ap.full_height)) * max(ap.zoom, 1.0e-6));
            let shell = surface_tilt(ap.bound_width * ap.bound_height * 4u, vec2<u32>(local_x, local_y), vec2<u32>(ap.bound_width, ap.bound_height), near.x, px_world, fract(vec2<f32>(s.x, s.y)), ap.surface_thickness, ap.lit != 0u);
            if (s.depth > near.x + shell) {
                solid_weight = 1.0 - ap.solid_strength * near.y;
            }
        }
        // Occlusion-survival counters (subsampled, 4-bit fixed point) —
        // must accumulate BEFORE the fully-occluded early-out so culled
        // samples count as 0 (see main_template.wgsl).
        if ((gid.x & 1023u) == 0u) {
            atomicAdd(&shadow_maps[ap.occ_stats_offset + 0u], u32(round(solid_weight * 16.0)));
            atomicAdd(&shadow_maps[ap.occ_stats_offset + 1u], 16u);
        }
        if (solid_weight <= 0.0) {
            return;  // fully occluded — depth already recorded
        }
    }

    // All four channels carry the sample's weight so the color
    // recovery ratio Σcolor/Σdensity is weight-invariant, and each is
    // rounded by chance (`sample_round`, the direct path's `deposit`;
    // docs/archive/projects/colour-deposit.md), on one draw for the four: a hash of
    // the sample itself -- where it landed and its colour -- never its slot,
    // which the order samples arrive in decides, so an export is the same
    // twice (and folded or not). Truncated, a dark palette lost up to a
    // quarter of a channel and its hue moved.
    let weighted_scale = ap.color_scale * s.weight * solid_weight;
    var h = bitcast<u32>(s.x) ^ (bitcast<u32>(s.y) * 0x85EBCA6Bu) ^ (bitcast<u32>(s.r) * 0xC2B2AE35u) ^ (bitcast<u32>(s.g) * 0x27D4EB2Fu) ^ bitcast<u32>(s.b);
    h = h * 747796405u + 2891336453u;
    let w = ((h >> ((h >> 28u) + 4u)) ^ h) * 277803737u;
    let u = f32((w ^ (w >> 22u)) >> 16u) * (1.0 / 65536.0);
    let r_u32 = sample_round(clamp(s.r, 0.0, 1.0) * weighted_scale, u);
    let g_u32 = sample_round(clamp(s.g, 0.0, 1.0) * weighted_scale, u);
    let b_u32 = sample_round(clamp(s.b, 0.0, 1.0) * weighted_scale, u);
    let density_u32 = sample_round(weighted_scale, u);

    atomicAdd(&histogram[base + 0u], r_u32);
    atomicAdd(&histogram[base + 1u], g_u32);
    atomicAdd(&histogram[base + 2u], b_u32);
    atomicAdd(&histogram[base + 3u], density_u32);
}
