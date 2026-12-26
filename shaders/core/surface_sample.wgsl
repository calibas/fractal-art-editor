// Spliced into the flame shader (core/header.wgsl) and the exporter's
// scatter (core/accumulate_samples.wgsl), after their `histogram`.

// One sample of a cell -- a pixel's, or a shadow map texel's -- at depth
// `d` (away from the eye, or from the light): recorded, and the cell's
// surface returned (its depth, and its opacity).
//
// `depth_slot` is the word of the surface; `aux` the cell's range and
// counts (shaders/solid_surface.wgsl): lo, hi, then `slices` counts --
// in front of lo, the range's equal slices, from hi on. The surface is
// then what that pass last found, and this only counts.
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
            return surface_decode(atomicLoad(&histogram[depth_slot]));
        }
        atomicAdd(&histogram[aux + 2u], 1u);
        atomicMax(&histogram[aux + 1u], surface_order(d));
    }
    let enc = ~surface_order(bitcast<f32>(bitcast<u32>(d) | 15u));
    return surface_decode(max(atomicMax(&histogram[depth_slot], enc), enc));
}

// How far behind a pixel's surface (`here`, its nearest part) that surface
// is at the sample's own place in the pixel, `within` it (0 to 1): the shell
// is measured from there. Measured from the nearest part alone, a pixel near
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
fn surface_tilt(base: u32, at: vec2<u32>, size: vec2<u32>, here: f32, pixel: f32, within: vec2<f32>) -> f32 {
    let slot = base + at.y * size.x + at.x;
    var left = 0u;
    var right = 0u;
    var up = 0u;
    var down = 0u;
    if (at.x > 0u) {
        left = atomicLoad(&histogram[slot - 1u]);
    }
    if (at.x + 1u < size.x) {
        right = atomicLoad(&histogram[slot + 1u]);
    }
    if (at.y > 0u) {
        up = atomicLoad(&histogram[slot - size.x]);
    }
    if (at.y + 1u < size.y) {
        down = atomicLoad(&histogram[slot + size.x]);
    }
    let slope = clamp(vec2<f32>(surface_slope(left, right, here), surface_slope(up, down, here)), vec2<f32>(-8.0 * pixel), vec2<f32>(8.0 * pixel));
    let from_nearest = select(vec2<f32>(1.0) - within, within, slope >= vec2<f32>(0.0));
    return dot(abs(slope), from_nearest);
}

// The slope between two neighbours' surfaces; one with no surface (0)
// leaves the other's word for it.
fn surface_slope(before: u32, after: u32, here: f32) -> f32 {
    let a = here - surface_decode(before).x;
    let b = surface_decode(after).x - here;
    if (before == 0u) {
        return select(b, 0.0, after == 0u);
    }
    if (after == 0u) {
        return a;
    }
    return select(select(b, a, abs(a) < abs(b)), 0.0, (a < 0.0) != (b < 0.0));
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
