// Solid rendering: where the surface is (docs/projects/flame-solids.md).
//
// A flame has no surface, only a measure: samples everywhere, thinner and
// thinner. The nearest sample a pixel ever saw therefore never settles --
// render longer and a stray lands closer. The surface here is where the
// MASS in front of it reaches a set amount (Surface Density), which the
// render only measures better as it goes on.
//
// Each cell (a pixel, or a texel of a light's shadow map) keeps a depth
// range and counts of the samples that fell in front of it, in each of its
// slices, and behind it (`surface_sample`, core/header.wgsl). This pass runs
// at the end of an EPOCH -- each half as long as all before it -- and
// for every cell finds the depth at which the count reaches the amount,
// makes it the cell's surface for the next epoch, and closes the range
// about it, to the depths the count's own uncertainty allows. The range
// opens again where the surface turns out to lie outside.
//
// A cell whose whole mass is less than twice the amount is dust, or an
// edge: its surface is the middle of its mass, and it hides what is behind
// it in proportion (its OPACITY, in the stored depth's four lowest bits).
//
// Depth here is away from the eye; a shadow map's is away from the light,
// and is stored alike (`~order(d) == order(-d)`).

struct SurfaceParams {
    cells: u32,
    // Word offsets in the histogram: the cells' depths (one word each),
    // and their ranges and counts (`slices + 2` words each).
    depth_offset: u32,
    aux_offset: u32,
    slices: u32,
    // The amount, in this epoch's samples, for a cell at unit
    // magnification.
    amount: f32,
    perspective: f32,
    // The narrowest range worth having.
    min_width: f32,
    // Samples in the accumulator, and what a move of the surface does to
    // them: 0, nothing (a shadow map; no occlusion).
    history: f32,
    strength: f32,
    thickness: f32,
    // Cells to a dispatch row.
    row: u32,
    _pad: u32,
}

@group(0) @binding(0) var<storage, read_write> histogram: array<u32>;
@group(0) @binding(1) var<uniform> su: SurfaceParams;
// How many samples' worth of a pixel's history still stands (f32 bits; 0:
// all of it). See accumulate.wgsl.
@group(0) @binding(2) var<storage, read_write> standing: array<u32>;

fn order(b: u32) -> u32 {
    return select(b | 0x80000000u, ~b, (b & 0x80000000u) != 0u);
}

fn unorder(o: u32) -> u32 {
    return select(~o, o ^ 0x80000000u, (o & 0x80000000u) != 0u);
}

@compute @workgroup_size(256, 1, 1)
fn surface_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let cell = gid.y * su.row + gid.x;
    if (gid.x >= su.row || cell >= su.cells) {
        return;
    }
    let k = su.slices;
    let aux = su.aux_offset + cell * (k + 2u);
    var total = 0.0;
    for (var i = 0u; i < k; i = i + 1u) {
        total = total + f32(histogram[aux + 2u + i]);
    }
    if (total <= 0.0) {
        return;
    }
    let slot = su.depth_offset + cell;
    let old_bits = unorder(~histogram[slot]);
    let old_d = bitcast<f32>(old_bits);
    let old_opacity = f32(old_bits & 15u) / 15.0;
    // A pixel covers more of the world the farther off it looks.
    let zr = max(1.0 + su.perspective * old_d, 1.0e-3);
    let amount = su.amount * zr * zr;
    let want = max(min(amount, total * 0.5), 0.5);
    let floor_w = max(su.min_width, abs(old_d) * 1.0e-5);

    var d = old_d;
    var lo = 0.0;
    var hi = 0.0;
    if (histogram[aux] == 0u) {
        // Its first samples: the nearest and the farthest are all it kept.
        let far = max(bitcast<f32>(unorder(histogram[aux + 1u])), old_d);
        if (total < amount) {
            d = (old_d + far) * 0.5;
        }
        let pad = max(floor_w, (far - old_d) * 0.25);
        lo = old_d - pad;
        hi = far + pad;
    } else {
        lo = bitcast<f32>(histogram[aux]);
        hi = bitcast<f32>(histogram[aux + 1u]);
        let width = max(hi - lo, floor_w);
        let step = width / f32(k - 2u);
        // The slices in which the count passes: as low as it may really
        // be, the amount, as high as it may be. Where in a slice its
        // samples lie is not known -- a thin sheet puts them all at one
        // depth -- so the range keeps whole slices.
        let spread = 2.0 * sqrt(want) + 1.0;
        let marks = vec3<f32>(max(want - spread, 0.0), want, want + spread);
        var from_slice = vec3<u32>(k, k, k);
        var part = 0.0;
        var last = 0u;
        var before = 0.0;
        for (var i = 0u; i < k; i = i + 1u) {
            let n = f32(histogram[aux + 2u + i]);
            if (n > 0.0) {
                last = i;
                for (var m = 0; m < 3; m = m + 1) {
                    if (from_slice[m] == k && before + n > marks[m]) {
                        from_slice[m] = i;
                        if (m == 1) {
                            part = (marks[1] - before) / n;
                        }
                    }
                }
            }
            before = before + n;
        }
        let first = min(from_slice, vec3<u32>(last, last, last));
        // Slice i of the range spans lo + (i - 1, i) * step. The first
        // and the last counts are of samples outside it, somewhere on
        // their side: the range opens that way, by more where the surface
        // itself is there.
        if (first.y == 0u) {
            d = lo;
        } else if (first.y == k - 1u) {
            d = hi;
        } else {
            // A slice thicker than the shell: its far end, so that the
            // sheet somewhere in it is not hidden by its own surface.
            d = lo + f32(first.y) * step - (1.0 - clamp(part, 0.0, 1.0)) * min(step, su.thickness * 0.5);
        }
        var new_lo = lo + (f32(first.x) - 1.0) * step;
        if (first.x == 0u) {
            new_lo = lo - select(1.0, 4.0, first.y == 0u) * width;
        }
        var new_hi = lo + f32(first.z) * step;
        if (first.z == k - 1u) {
            new_hi = hi + select(1.0, 4.0, first.y == k - 1u) * width;
        }
        // Seeing nothing where the surface was says little when so few
        // samples were due there: by chance none fell, e^-amount of the
        // time. It moves back only once they were due; until then the
        // nearest sample stands.
        if (amount < 3.0 && d > old_d) {
            d = old_d;
            new_lo = min(new_lo, old_d - 0.5 * step);
            new_hi = max(min(new_hi, hi), old_d + step);
        }
        let slack = max(floor_w - (new_hi - new_lo), 0.0) * 0.5;
        lo = new_lo - slack;
        hi = new_hi + slack;
    }
    // Its opacity: whole from one and a half times the amount, none below
    // half of it.
    let opacity = smoothstep(0.5, 1.5, total / max(amount, 1.0e-6));

    histogram[aux] = select(bitcast<u32>(lo), 0x00800000u, lo == 0.0);
    histogram[aux + 1u] = bitcast<u32>(hi);
    for (var i = 0u; i < k; i = i + 1u) {
        histogram[aux + 2u + i] = 0u;
    }
    let new_bits = (bitcast<u32>(d) & 0xFFFFFFF0u) | u32(round(opacity * 15.0));
    histogram[slot] = ~order(new_bits);

    // What a pixel gathered behind a surface that has moved is not what it
    // would gather now. How much of it stands goes with how far it moved,
    // in shells; it is outweighed, never thrown away, so the pixel is never
    // short of samples.
    if (su.history > 0.0 && su.strength > 0.0) {
        let moved = abs(d - old_d) / max(su.thickness, 1.0e-6) + abs(opacity - old_opacity) * su.strength;
        let keep = clamp(1.0 - moved, 0.05, 1.0);
        if (keep < 0.999) {
            let stands = bitcast<f32>(standing[cell]);
            standing[cell] = bitcast<u32>(select(su.history, stands, stands > 0.0) * keep);
        }
    }
}
