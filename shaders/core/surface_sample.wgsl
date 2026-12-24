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
