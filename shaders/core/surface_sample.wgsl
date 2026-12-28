// Spliced into the flame shader (core/header.wgsl) and the exporter's
// scatter (core/accumulate_samples.wgsl), after their `histogram`.

// One sample of a cell -- a pixel's, or a shadow map texel's -- at depth
// `d` (away from the eye, or from the light): recorded, and the cell's
// surface returned (its depth, and its opacity).
//
// `depth_slot` is the word of the surface; `aux` the cell's range and
// counts (shaders/solid_surface.wgsl): lo, hi, then `slices` counts --
// in front of lo, the range's equal slices, from hi on -- and the nearest
// sample's depth. The surface is then what that pass last found, and this
// only counts.
//
// A cell with no range yet (lo's bits 0: the first samples after a reset,
// and always while a drag clears it each frame), or none to have (`aux` 0,
// `slices` 0), keeps the nearest sample as its surface, and with counts to
// keep, how many there were and the farthest.
//
// The surface's encoding: the depth's bits made monotone and INVERTED, so
// larger is nearer, 0 is "no sample", and atomicMax keeps the nearest. Its
// four lowest bits hold the opacity, 15 = whole.
//
// `quiet`: a sample not counted, where the render has evidence to spare
// (`SurfacePass::share`): the surface is only read.
fn surface_sample(depth_slot: u32, aux: u32, d: f32, slices: u32, quiet: bool) -> vec2<f32> {
    if (slices != 0u && aux != 0u) {
        if (quiet) {
            let found = atomicLoad(&histogram[depth_slot]);
            if (found == 0u) {
                return vec2<f32>(3.0e38, 0.0);
            }
            return surface_decode(found);
        }
        let lo_bits = atomicLoad(&histogram[aux]);
        if (lo_bits != 0u) {
            let lo = bitcast<f32>(lo_bits);
            let hi = bitcast<f32>(atomicLoad(&histogram[aux + 1u]));
            let inner = slices - 2u;
            var slice = 1u + min(u32(clamp((d - lo) / (hi - lo), 0.0, 1.0) * f32(inner)), inner - 1u);
            if (d < lo) {
                slice = 0u;
            } else if (d >= hi) {
                slice = slices - 1u;
            }
            atomicAdd(&histogram[aux + 2u + slice], 1u);
            let near = ~surface_order(d);
            if (near > atomicLoad(&histogram[aux + 2u + slices])) {
                atomicMax(&histogram[aux + 2u + slices], near);
            }
            return surface_decode(atomicLoad(&histogram[depth_slot]));
        }
        atomicAdd(&histogram[aux + 2u], 1u);
        atomicMax(&histogram[aux + 1u], surface_order(d));
    }
    let enc = ~surface_order(bitcast<f32>(bitcast<u32>(d) | 15u));
    return surface_decode(max(atomicMax(&histogram[depth_slot], enc), enc));
}

// How far behind a pixel's surface (`here`, its nearest part) a sample may
// lie and be of it: the shell (`shell`, `lit` or not) past where the surface
// is at the sample's own place in the pixel, `within` it (0 to 1). Measured from the nearest part alone, a pixel near
// a ball's edge hides the rest of its own surface, and the ball wears a dark
// rim some pixels wide; and with all the pixel's depth let through, a bright
// one, an edge-on surface having more samples to a pixel.
//
// The slope along each axis is the lesser of the two sides' where they
// agree in sign, and none where they do not: a jump to another surface is
// on one side only, and noise is on either. At most eight pixels' width a
// pixel (`pixel`, in the world, at the surface).
//
// `base` is the first word of a `size` grid of surfaces, `at` the pixel.
fn surface_tilt(base: u32, at: vec2<u32>, size: vec2<u32>, here: f32, pixel: f32, within: vec2<f32>, shell: f32, lit: bool) -> f32 {
    let slot = base + at.y * size.x + at.x;
    let across = surface_slope(slot, at.x, size.x, 1u, here, 8.0 * pixel);
    let along = surface_slope(slot, at.y, size.y, size.x, here, 8.0 * pixel);
    let slope = clamp(vec2<f32>(across.x, along.x), vec2<f32>(-8.0 * pixel), vec2<f32>(8.0 * pixel));
    let from_nearest = select(vec2<f32>(1.0) - within, within, slope >= vec2<f32>(0.0));
    // A lit surface's shell is as thick across it however it is turned, and
    // the shade pass takes back what that adds; an unlit one has no pass to.
    let facing = select(1.0, length(vec3<f32>(slope * vec2<f32>(across.y, along.y) / pixel, 1.0)), lit);
    return dot(abs(slope), from_nearest) + shell * facing;
}

// The slope along an axis (`slot` the pixel's, `at` of `size` along it,
// `stride` words a step), and how far to believe it is one (0 to 1): noise
// seldom has the same on both sides.
//
// At a surface's edge one side is nothing, or another surface: a jump past
// `steep`. The slope is then the other side's, believed if the step beyond
// it has the same. (Unbelieved, the pixel would gather a facing surface's
// samples where the next one in gathers a steep one's, and look the less
// covered for it.)
fn surface_slope(slot: u32, at: u32, size: u32, stride: u32, here: f32, steep: f32) -> vec2<f32> {
    var before = 0u;
    var after = 0u;
    if (at > 0u) {
        before = atomicLoad(&histogram[slot - stride]);
    }
    if (at + 1u < size) {
        after = atomicLoad(&histogram[slot + stride]);
    }
    if (before == 0u && after == 0u) {
        return vec2<f32>(0.0, 0.0);
    }
    var a = 0.0;
    var b = 0.0;
    if (before != 0u) {
        a = here - surface_decode(before).x;
    }
    if (after != 0u) {
        b = surface_decode(after).x - here;
    }
    var beyond = 0u;
    var slope = 0.0;
    if (before != 0u && (after == 0u || abs(b) > max(steep, 4.0 * abs(a)))) {
        slope = a;
        if (at > 1u) {
            beyond = atomicLoad(&histogram[slot - 2u * stride]);
        }
        if (beyond == 0u) {
            return vec2<f32>(a, 0.0);
        }
        b = here - a - surface_decode(beyond).x;
    } else if (after != 0u && (before == 0u || abs(a) > max(steep, 4.0 * abs(b)))) {
        slope = b;
        if (at + 2u < size) {
            beyond = atomicLoad(&histogram[slot + 2u * stride]);
        }
        if (beyond == 0u) {
            return vec2<f32>(b, 0.0);
        }
        a = surface_decode(beyond).x - here - b;
    }
    let same = (a < 0.0) == (b < 0.0);
    let least = min(abs(a), abs(b));
    let belief = select(0.0, smoothstep(0.1, 0.5, least / max(max(abs(a), abs(b)), 1.0e-20)), same);
    if (beyond != 0u) {
        return vec2<f32>(slope, belief);
    }
    return vec2<f32>(select(0.0, select(b, a, abs(a) < abs(b)), same), belief);
}

fn surface_decode(enc: u32) -> vec2<f32> {
    let ord = ~enc;
    let bits = select(~ord, ord ^ 0x80000000u, (ord & 0x80000000u) != 0u);
    return vec2<f32>(bitcast<f32>(bits), f32(bits & 15u) / 15.0);
}

// The bits of `v` as a u32 that rises with it.
fn surface_order(v: f32) -> u32 {
    let b = bitcast<u32>(v);
    return select(b | 0x80000000u, ~b, (b & 0x80000000u) != 0u);
}
