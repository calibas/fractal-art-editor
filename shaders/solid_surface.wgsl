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
// TILES. A thin sheet gives a pixel few samples, and one with few cannot
// say whether there is a surface: what is behind shows through, for
// billions of iterations. Where the evidence is thin, blocks of 16, 8 or 4
// pixels a side find surfaces of their own (`tile_main`), as a pixel does,
// with 16 to 256 times the samples, each in a plane that leans as the
// surface does (`slope_main`). A pixel then takes its tiles' surface unless
// its own samples speak against it (`from_tiles`), and theirs outweigh the
// tiles' as they gather.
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
    // The tiles: their first word, log2 of the pixels to a side (0, there
    // are none), those of the next epoch's, and the picture's size.
    tile_offset: u32,
    tile_shift: u32,
    next_offset: u32,
    next_shift: u32,
    width: u32,
    height: u32,
    // The amount for a tile at unit magnification: its samples are counted
    // by a share of their own.
    tile_amount: f32,
    // The world to a pixel, at unit magnification.
    pixel: f32,
    // The pixels' two words of evidence.
    seen_offset: u32,
}

const TILE_SLICES: u32 = 32u;
const TILE_WORDS: u32 = 40u;
// The last: how far its surface is off the plane of those about it.
const TILE_OFF: u32 = 39u;
// How many samples' worth a tile's word is to a pixel.
const TILE_SAY: f32 = 8.0;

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

// What a cell's counts say: its surface, and the range to look for it in
// next.
struct Found {
    d: f32,
    lo: f32,
    hi: f32,
    // The mass in front of all it counted, and as far as its surface, in
    // amounts (-1: its surface is before its range).
    total: f32,
    front: f32,
    // Its surface is past its range.
    past: bool,
}

// The mass that makes a surface, seen from a depth: a pixel covers more of
// the world the farther off it looks.
fn amount_at(d: f32, amount: f32) -> f32 {
    let zr = max(1.0 + su.perspective * d, 1.0e-3);
    return amount * zr * zr;
}

fn counted(aux: u32, k: u32) -> f32 {
    var total = 0.0;
    for (var i = 0u; i < k; i = i + 1u) {
        total = total + f32(histogram[aux + 2u + i]);
    }
    return total;
}

fn find(old_d: f32, aux: u32, k: u32, total: f32, amount: f32, narrowest: f32) -> Found {
    let want = max(min(amount, total * 0.5), 0.5);
    let floor_w = max(narrowest, abs(old_d) * 1.0e-5);

    var d = old_d;
    var lo = 0.0;
    var hi = 0.0;
    var front = total;
    var past = false;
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
        front = 0.0;
        for (var i = 0u; i <= min(first.y + 1u, k - 2u); i = i + 1u) {
            front = front + f32(histogram[aux + 2u + i]);
        }
        // Slice i of the range spans lo + (i - 1, i) * step. The first
        // and the last counts are of samples outside it, somewhere on
        // their side: the range opens that way, by more where the surface
        // itself is there.
        if (first.y == 0u) {
            d = lo;
            front = -amount;
        } else if (first.y == k - 1u) {
            d = hi;
            past = true;
        } else {
            // A slice thicker than the shell: its far end, so that the
            // sheet somewhere in it is not hidden by its own surface.
            d = lo + f32(first.y) * step - (1.0 - clamp(part, 0.0, 1.0)) * min(step, su.thickness * 0.5);
        }
        var new_lo = lo + (f32(first.x) - 1.0) * step;
        if (first.x == 0u) {
            new_lo = lo - select(1.0, f32(k) * 0.5, first.y == 0u) * width;
        }
        var new_hi = lo + f32(first.z) * step;
        if (first.z == k - 1u) {
            new_hi = hi + select(1.0, f32(k) * 0.5, first.y == k - 1u) * width;
        }
        // Seeing nothing where the surface was says little when so few
        // samples were due there: by chance none fell, e^-amount of the
        // time. It moves back only once they were due; until then the
        // nearest sample stands. (Where there are tiles, they speak for a
        // surface it has few samples of; and the old depth may be theirs.)
        if (su.tile_shift == 0u && amount < 3.0 && d > old_d) {
            d = old_d;
            new_lo = min(new_lo, old_d - 0.5 * step);
            new_hi = max(min(new_hi, hi), old_d + step);
        }
        let slack = max(floor_w - (new_hi - new_lo), 0.0) * 0.5;
        lo = new_lo - slack;
        hi = new_hi + slack;
    }
    return Found(d, lo, hi, total / max(amount, 1.0e-6), front / max(amount, 1.0e-6), past);
}

// A cell's opacity, of its mass in amounts: whole from one and a half, none
// below a half.
fn opaque(total: f32) -> f32 {
    return smoothstep(0.5, 1.5, total);
}

fn set_range(aux: u32, k: u32, lo: f32, hi: f32) {
    histogram[aux] = select(bitcast<u32>(lo), 0x00800000u, lo == 0.0);
    histogram[aux + 1u] = bitcast<u32>(hi);
    for (var i = 0u; i < k; i = i + 1u) {
        histogram[aux + 2u + i] = 0u;
    }
}

fn word_of(d: f32, opacity: f32) -> u32 {
    return ~order((bitcast<u32>(d) & 0xFFFFFFF0u) | u32(round(opacity * 15.0)));
}

fn tile_grid(shift: u32) -> vec2<u32> {
    return (vec2<u32>(su.width, su.height) + (1u << shift) - 1u) >> vec2<u32>(shift);
}

fn tile_slot(t: vec2<u32>) -> u32 {
    return su.tile_offset + (t.y * tile_grid(su.tile_shift).x + t.x) * TILE_WORDS;
}

// A thin sheet's surface is the middle of its samples, for a tile: a few of
// them make the amount, and which are nearest is chance. A body's, which
// goes on behind, stays where the amount is reached.
fn middle(aux: u32, d: f32) -> f32 {
    if (histogram[aux] == 0u) {
        return d;
    }
    let lo = bitcast<f32>(histogram[aux]);
    let step = (bitcast<f32>(histogram[aux + 1u]) - lo) / f32(TILE_SLICES - 2u);
    let window = min(0.25 * f32(1u << su.tile_shift) * su.pixel, su.thickness);
    var at = d;
    var behind = 1.0;
    for (var j = 0; j < 2; j = j + 1) {
        var sum = vec2<f32>(0.0);
        var more = 0.0;
        for (var i = 1u; i < TILE_SLICES - 1u; i = i + 1u) {
            let x = (f32(i) - 0.5) * step + lo - d;
            if (abs(x + d - at) <= window) {
                sum = sum + f32(histogram[aux + 2u + i]) * vec2<f32>(x, 1.0);
            } else if (x + d > at && x + d - at <= 2.0 * window) {
                more = more + f32(histogram[aux + 2u + i]);
            }
        }
        if (sum.y > 0.0) {
            at = d + sum.x / sum.y;
            behind = more / sum.y;
        }
    }
    return mix(at, d, smoothstep(0.1, 0.4, behind));
}

// The tiles' surfaces, from their counts.
@compute @workgroup_size(8, 8, 1)
fn tile_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (any(gid.xy >= tile_grid(su.tile_shift))) {
        return;
    }
    let slot = tile_slot(gid.xy);
    let total = counted(slot + 5u, TILE_SLICES);
    if (total <= 0.0) {
        histogram[slot + 3u] = 0u;
        return;
    }
    let old_d = bitcast<f32>(unorder(~histogram[slot]));
    // (Its range is no narrower than itself: a surface bends across it.)
    let found = find(old_d, slot + 5u, TILE_SLICES, total, amount_at(old_d, su.tile_amount), max(su.min_width, f32(1u << su.tile_shift) * su.pixel));
    let d = middle(slot + 5u, found.d);
    set_range(slot + 5u, TILE_SLICES, found.lo, found.hi);
    histogram[slot + 3u] = bitcast<u32>(found.front);
    histogram[slot] = word_of(d, opaque(found.total));
}

// A tile whose surface is not where it looked, as one just made smaller at
// its parent's edge, only knows on which side it is.
fn lost(slot: u32) -> bool {
    return histogram[slot] == 0u || histogram[slot + 5u] == 0u || bitcast<f32>(histogram[slot + 3u]) < 0.3;
}

fn tile_pad(slot: u32) -> f32 {
    return 0.5 * (bitcast<f32>(histogram[slot + 6u]) - bitcast<f32>(histogram[slot + 5u]));
}

// A tile's depth where it knows of one.
fn tile_depth(t: vec2<i32>) -> f32 {
    if (any(t < vec2<i32>(0)) || any(t >= vec2<i32>(tile_grid(su.tile_shift)))) {
        return 3.0e38;
    }
    let slot = tile_slot(vec2<u32>(t));
    if (lost(slot)) {
        return 3.0e38;
    }
    return bitcast<f32>(unorder(~histogram[slot]));
}

// The slope a tile, from the tiles beside it: the lesser of the two sides'
// where they agree in sign, none where they do not (`surface_slope`,
// core/surface_sample.wgsl); and where one side jumps away, or is nothing,
// the other's if the step beyond it is the same.
fn tile_slope(t: vec2<i32>, o: vec2<i32>, here: f32) -> f32 {
    var a = here - tile_depth(t - o);
    var b = tile_depth(t + o) - here;
    let none = vec2<bool>(abs(a) > 1.0e37, abs(b) > 1.0e37);
    if (all(none)) {
        return 0.0;
    }
    let left = none.y || (!none.x && abs(b) > 4.0 * abs(a) + su.thickness);
    let right = none.x || (!none.y && abs(a) > 4.0 * abs(b) + su.thickness);
    if (left) {
        b = tile_depth(t - o) - tile_depth(t - 2 * o);
    } else if (right) {
        a = tile_depth(t + 2 * o) - tile_depth(t + o);
    }
    if (max(abs(a), abs(b)) > 1.0e37 || (a < 0.0) != (b < 0.0)) {
        return 0.0;
    }
    // Two steps on one side that are not alike: a jump is one of them.
    if ((left || right) && max(abs(a), abs(b)) > 4.0 * min(abs(a), abs(b)) + su.thickness) {
        return 0.0;
    }
    return select(b, a, abs(a) < abs(b));
}

@compute @workgroup_size(8, 8, 1)
fn slope_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (any(gid.xy >= tile_grid(su.tile_shift))) {
        return;
    }
    let t = vec2<i32>(gid.xy);
    let here = tile_depth(t);
    if (here > 1.0e37) {
        return;
    }
    let slot = tile_slot(gid.xy);
    let side = f32(1u << su.tile_shift);
    var off = 0.0;
    // (One that knows its own depth poorly keeps the slope it had.)
    if (tile_pad(slot) < 2.0 * su.thickness + side * su.pixel) {
        var slope = vec2<f32>(tile_slope(t, vec2<i32>(1, 0), here), tile_slope(t, vec2<i32>(0, 1), here));
        // Where all about it are of its surface, the plane that fits them
        // best.
        var sum = vec3<f32>(0.0);
        var all_of_it = true;
        for (var i = 0; i < 9; i = i + 1) {
            let o = vec2<f32>(f32(i % 3 - 1), f32(i / 3 - 1));
            let d = tile_depth(t + vec2<i32>(o)) - here;
            all_of_it = all_of_it && abs(d - dot(slope, o)) < side * su.pixel + 0.5 * length(slope);
            sum = sum + d * vec3<f32>(o / 6.0, 1.0 / 9.0);
        }
        if (all_of_it) {
            slope = sum.xy;
            off = sum.z;
        }
        histogram[slot + 1u] = bitcast<u32>(slope.x / side);
        histogram[slot + 2u] = bitcast<u32>(slope.y / side);
    }
    histogram[slot + TILE_OFF] = bitcast<u32>(off);
    // The least mass of it and those about it that are of its surface: what
    // a pixel of it can count on, whatever bright line passes near.
    var least = bitcast<f32>(histogram[slot + 3u]);
    for (var i = 0; i < 9; i = i + 1) {
        let q = t + vec2<i32>(i % 3 - 1, i / 3 - 1);
        let d = tile_depth(q);
        if (abs(d - here) < 8.0 * su.thickness + 2.0 * side * su.pixel) {
            least = min(least, bitcast<f32>(histogram[tile_slot(vec2<u32>(q)) + 3u]));
        }
    }
    histogram[slot + 4u] = bitcast<u32>(max(least, 0.7));
}

// A lost tile takes the surface of one beside it, on the side where its own
// samples were, and looks for its own from where it looked to there.
@compute @workgroup_size(8, 8, 1)
fn mend_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (any(gid.xy >= tile_grid(su.tile_shift))) {
        return;
    }
    let slot = tile_slot(gid.xy);
    if (histogram[slot] == 0u || histogram[slot + 5u] == 0u || !lost(slot)) {
        return;
    }
    histogram[slot + 4u] = 0u;
    let here = bitcast<f32>(unorder(~histogram[slot]));
    let side = f32(1u << su.tile_shift);
    var best = 3.0e38;
    var from_slot = 0u;
    for (var i = 0; i < 9; i = i + 1) {
        let o = vec2<i32>(i % 3 - 1, i / 3 - 1);
        let d = tile_depth(vec2<i32>(gid.xy) + o);
        if (d > 1.0e37) {
            continue;
        }
        let q = tile_slot(vec2<u32>(vec2<i32>(gid.xy) + o));
        let at = d - dot(vec2<f32>(o) * side, vec2<f32>(bitcast<f32>(histogram[q + 1u]), bitcast<f32>(histogram[q + 2u])));
        // (Those at a side come before those at a corner; and none where
        // this one looked, for its own samples say there is nothing.)
        let off = abs(at - here) + select(0.0, su.thickness, all(o != vec2<i32>(0)));
        let nearer = bitcast<f32>(histogram[slot + 3u]) < 0.0;
        if (select(at > here, at < here, nearer) && abs(off) < abs(best)) {
            best = at - here;
            from_slot = q;
        }
    }
    if (from_slot == 0u) {
        return;
    }
    let d = here + best;
    let pad = tile_pad(from_slot);
    histogram[slot] = word_of(d, f32(unorder(~histogram[from_slot]) & 15u) / 15.0);
    histogram[slot + 1u] = histogram[from_slot + 1u];
    histogram[slot + 2u] = histogram[from_slot + 2u];
    histogram[slot + 4u] = histogram[from_slot + 4u];
    histogram[slot + TILE_OFF] = 0u;
    set_range(slot + 5u, TILE_SLICES, min(here, d - pad), max(here, d + pad));
}

// The next epoch's tiles, half the side of these: each begins as the
// quarter of its parent that it is.
@compute @workgroup_size(8, 8, 1)
fn split_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let grid = tile_grid(su.next_shift);
    if (any(gid.xy >= grid)) {
        return;
    }
    let parent = tile_slot(gid.xy >> vec2<u32>(su.tile_shift - su.next_shift));
    let slot = su.next_offset + (gid.y * grid.x + gid.x) * TILE_WORDS;
    for (var i = 0u; i < TILE_WORDS; i = i + 1u) {
        histogram[slot + i] = 0u;
    }
    if (histogram[parent] == 0u || histogram[parent + 5u] == 0u) {
        return;
    }
    let slope = vec2<f32>(bitcast<f32>(histogram[parent + 1u]), bitcast<f32>(histogram[parent + 2u]));
    let middle = (vec2<f32>(gid.xy) + 0.5) * f32(1u << su.next_shift);
    let theirs = (vec2<f32>(gid.xy >> vec2<u32>(su.tile_shift - su.next_shift)) + 0.5) * f32(1u << su.tile_shift);
    let on = dot(slope, middle - theirs);
    let bits = unorder(~histogram[parent]);
    histogram[slot] = word_of(bitcast<f32>(bits) + on, f32(bits & 15u) / 15.0);
    histogram[slot + 1u] = histogram[parent + 1u];
    histogram[slot + 2u] = histogram[parent + 2u];
    histogram[slot + 3u] = histogram[parent + 3u];
    histogram[slot + 4u] = histogram[parent + 4u];
    set_range(slot + 5u, TILE_SLICES, bitcast<f32>(histogram[parent + 5u]) + on, bitcast<f32>(histogram[parent + 6u]) + on);
}

// The samples a cell counted in front of a depth: those in front of its
// range all of them, as where they lie is not known, and of the slice the
// depth is in, all of them too. In `y`, how thick that slice is: no end to
// it, past the range.
fn in_front(aux: u32, x: f32) -> vec2<f32> {
    let k = su.slices;
    let lo = bitcast<f32>(histogram[aux]);
    let hi = bitcast<f32>(histogram[aux + 1u]);
    var n = f32(histogram[aux + 2u]);
    let step = (hi - lo) / f32(k - 2u);
    for (var i = 1u; i < k - 1u; i = i + 1u) {
        if ((x - lo) / step > f32(i - 1u) + 0.01) {
            n = n + f32(histogram[aux + 2u + i]);
        }
    }
    if (x > hi + step) {
        return vec2<f32>(n, 3.0e38);
    }
    return vec2<f32>(n, select(0.0, step, x > lo));
}

// Those that are certainly in front of it: of the slices wholly so.
fn before(aux: u32, x: f32) -> f32 {
    let k = su.slices;
    let lo = bitcast<f32>(histogram[aux]);
    let step = (bitcast<f32>(histogram[aux + 1u]) - lo) / f32(k - 2u);
    var n = 0.0;
    for (var i = 0u; i < k - 1u; i = i + 1u) {
        if (lo + f32(i) * step <= x) {
            n = n + f32(histogram[aux + 2u + i]);
        }
    }
    return n;
}

// The surfaces a pixel's four tiles know of, the nearest first, where the
// pixel is; how much of the pixel's surroundings is of the first (`share`),
// and the mass a pixel of it can count on.
struct Told {
    count: u32,
    d: vec4<f32>,
    opacity: vec4<f32>,
    pad: vec4<f32>,
    share: f32,
    mass: f32,
}

fn from_tiles(cell: u32) -> Told {
    let p = vec2<f32>(f32(cell % su.width), f32(cell / su.width)) + 0.5;
    let side = f32(1u << su.tile_shift);
    let at = p / side - 0.5;
    let corner = floor(at);
    let part = at - corner;
    let grid = vec2<i32>(tile_grid(su.tile_shift));
    var d: array<f32, 4>;
    var w: array<f32, 4>;
    var part_of: array<f32, 4>;
    var o: array<f32, 4>;
    var m: array<f32, 4>;
    var pad: array<f32, 4>;
    for (var i = 0; i < 4; i = i + 1) {
        let q = vec2<i32>(i & 1, i >> 1u);
        let t = clamp(vec2<i32>(corner) + q, vec2<i32>(0), grid - 1);
        let slot = tile_slot(vec2<u32>(t));
        w[i] = max(select(1.0 - part.x, part.x, q.x == 1) * select(1.0 - part.y, part.y, q.y == 1), 1.0e-3);
        part_of[i] = w[i];
        d[i] = 3.0e38;
        // (A lost tile that found no other's has no mass to count on.)
        if (histogram[slot] == 0u || histogram[slot + 5u] == 0u || histogram[slot + 4u] == 0u) {
            continue;
        }
        let bits = unorder(~histogram[slot]);
        let slope = vec2<f32>(bitcast<f32>(histogram[slot + 1u]), bitcast<f32>(histogram[slot + 2u]));
        d[i] = bitcast<f32>(bits) + bitcast<f32>(histogram[slot + TILE_OFF]) + dot(slope, p - (vec2<f32>(t) + 0.5) * side);
        o[i] = f32(bits & 15u) / 15.0;
        m[i] = bitcast<f32>(histogram[slot + 4u]);
        pad[i] = tile_pad(slot);
        // What it says is worth as much as it is sharp.
        w[i] = w[i] * su.thickness / (su.thickness + pad[i]);
    }
    var told: Told;
    for (var round = 0; round < 4; round = round + 1) {
        var near = 3.0e38;
        for (var i = 0; i < 4; i = i + 1) {
            near = min(near, d[i]);
        }
        if (near > 1.0e37) {
            break;
        }
        var sum = vec3<f32>(0.0);
        var share = 0.0;
        var weight = 0.0;
        var mass = 3.0e38;
        for (var i = 0; i < 4; i = i + 1) {
            if (d[i] < near + 2.0 * su.thickness + pad[i]) {
                share = share + part_of[i];
                weight = weight + w[i];
                sum = sum + w[i] * vec3<f32>(d[i], o[i], pad[i]);
                mass = min(mass, m[i]);
                d[i] = 3.0e38;
            }
        }
        sum = sum / weight;
        told.d[round] = sum.x;
        told.opacity[round] = sum.y;
        told.pad[round] = max(sum.z, su.thickness);
        told.count = told.count + 1u;
        if (round == 0) {
            told.share = share;
            told.mass = mass;
        }
    }
    return told;
}

// Too wide a range to tell what is of a surface and what behind it.
fn blunt(pad: f32) -> bool {
    return 0.5 * pad > 2.0 * su.thickness + f32(1u << su.tile_shift) * su.pixel;
}

// Whether a pixel's own samples leave room for a surface at `d`: where they
// are too few to tell, or it lies past the range they were counted in.
fn allows(aux: u32, d: f32, pad: f32) -> bool {
    if (histogram[aux] == 0u) {
        return true;
    }
    let due = amount_at(d, su.amount);
    let n = in_front(aux, d + 0.5 * pad);
    return due < 4.0 || n.y > 1.0e37 || n.x - before(aux, d - pad) > 0.25 * due;
}

// Whether the pixels about one leave room for a surface at `d`, by this
// epoch's samples: one alone is due too few of it to tell.
fn all_allow(cell: u32, d: f32, pad: f32) -> bool {
    let p = vec2<i32>(i32(cell % su.width), i32(cell / su.width));
    let size = vec2<i32>(i32(su.width), i32(su.height));
    let due = amount_at(d, su.amount);
    var sum = vec2<f32>(0.0);
    for (var i = 0; i < 9; i = i + 1) {
        let q = p + vec2<i32>(i % 3 - 1, i / 3 - 1);
        if (any(q < vec2<i32>(0)) || any(q >= size)) {
            continue;
        }
        let aux = su.aux_offset + u32(q.y * size.x + q.x) * (su.slices + 2u);
        if (histogram[aux] == 0u) {
            continue;
        }
        let n = in_front(aux, d + 0.5 * pad);
        if (n.y < 1.0e37) {
            sum = sum + vec2<f32>(min(n.x - before(aux, d - pad), due + sqrt(due) + 1.0), due);
        }
    }
    return sum.y < 4.0 || sum.x > 0.4 * sum.y;
}

// What each pixel has seen of the nearest surface its tiles know of: the
// samples in front of it or well within its shell, and the amounts it was
// due, since the tiles first told of it.
@compute @workgroup_size(256, 1, 1)
fn seen_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let cell = gid.y * su.row + gid.x;
    if (gid.x >= su.row || cell >= su.cells) {
        return;
    }
    let at = su.seen_offset + 2u * cell;
    let told = from_tiles(cell);
    if (told.count == 0u) {
        histogram[at] = 0u;
        histogram[at + 1u] = 0u;
        return;
    }
    let aux = su.aux_offset + cell * (su.slices + 2u);
    var sum = vec2<f32>(0.0);
    if (histogram[aux] != 0u) {
        // Nothing learnt where the slices are too thick to say, whatever
        // was counted: to go by that would favour the pixels with nothing.
        let n = in_front(aux, told.d.x + 0.5 * told.pad.x);
        if (!blunt(2.0 * n.y) && !blunt(told.pad.x)) {
            sum = vec2<f32>(n.x, amount_at(told.d.x, su.amount));
        }
    }
    if (histogram[at + 1u] != 0u && abs(bitcast<f32>(histogram[at]) - told.d.x) < 2.0 * told.pad.x) {
        sum = sum + unpack2x16float(histogram[at + 1u]);
    }
    if (max(sum.x, sum.y) > 3.0e4) {
        sum = sum * 0.5;
    }
    // (In the depth's last bits, which of the others there is room for.)
    var room = 0u;
    for (var i = 1u; i < told.count; i = i + 1u) {
        if (all_allow(cell, told.d[i], told.pad[i])) {
            room = room | (1u << i);
        }
    }
    histogram[at] = (bitcast<u32>(told.d.x) & 0xFFFFFFF0u) | room;
    histogram[at + 1u] = pack2x16float(sum);
}

// Whether a pixel is of the nearest surface its tiles know of. By how much
// of it there is about the pixel, a line through the tiles' middles; and by
// the samples the pixels about it have of it, over as many pixels as it
// takes to tell: half of what they are due is its edge.
fn is_of(cell: u32, told: Told) -> bool {
    let p = vec2<i32>(i32(cell % su.width), i32(cell / su.width));
    let size = vec2<i32>(i32(su.width), i32(su.height));
    var sum = vec2<f32>(0.0);
    // Of the pixels about it: how many tell, how many have any samples of
    // it, and how many samples.
    var about = vec3<f32>(0.0);
    var own = 0.0;
    var enough = false;
    for (var r = 0; r <= 4; r = r + 1) {
        for (var y = -r; y <= r; y = y + 1) {
            for (var x = -r; x <= r; x = x + select(2 * r, 1, abs(y) == r || r == 0)) {
                let q = p + vec2<i32>(x, y);
                if (any(q < vec2<i32>(0)) || any(q >= size)) {
                    continue;
                }
                let at = su.seen_offset + 2u * u32(q.y * size.x + q.x);
                if (histogram[at + 1u] == 0u || abs(bitcast<f32>(histogram[at]) - told.d.x) > 2.0 * told.pad.x + 4.0 * su.pixel * f32(r)) {
                    continue;
                }
                // Each says yes or no, about: a bright one beside the edge
                // does not outweigh the empty ones past it.
                let seen = unpack2x16float(histogram[at + 1u]);
                let due = seen.y * told.mass;
                if (!enough) {
                    sum = sum + vec2<f32>(min(seen.x, due + sqrt(due) + 1.0), seen.y);
                }
                if (r <= 2) {
                    about = about + vec3<f32>(1.0, select(0.0, 1.0, seen.x > 0.5), min(seen.x, 100.0));
                }
                if (r == 0) {
                    own = seen.x;
                }
            }
        }
        enough = enough || sum.y * told.mass > 5.0;
        if (enough && r >= 2) {
            break;
        }
    }
    // Samples of a thin sheet fall one to a pixel, here and there; those of a
    // dense shape many to each it covers, and none past its edge. As many to
    // a pixel that has any is so much to each it covers, by chance; and that
    // makes so many of the empty ones not covered.
    if (about.z > 6.0 && about.z > 4.0 * about.y) {
        let each = about.z / about.y;
        let dense = each * (1.0 - exp(-each));
        let bare = 1.0 - min(about.z / (dense * about.x), 1.0);
        if (own < 0.25 * dense && (own < 0.5 || dense > 8.0) && bare > 0.5 * (1.0 - about.y / about.x)) {
            return false;
        }
    }
    return sum.x + 2.0 * told.share > max(0.5 * told.mass, 1.0) * sum.y + 1.0;
}

// A pixel that does not know where its surface is says so, in the sign bits
// of its evidence; and whether it is past where it looked.
const STRAY: u32 = 0x80000000u;
const PAST: u32 = 0x8000u;

fn stray(cell: u32, is: bool, past: bool) {
    if (su.seen_offset != 0u) {
        let at = su.seen_offset + 2u * cell + 1u;
        histogram[at] = (histogram[at] & ~(STRAY | PAST)) | select(0u, STRAY, is) | select(0u, PAST, past);
    }
}

// Such a pixel takes the surface of the nearest that knows its own, where
// its samples leave room for it: it would find it alone, but in epochs, and
// those grow. (It reads only pixels that this leaves alone.)
@compute @workgroup_size(256, 1, 1)
fn heal_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let cell = gid.y * su.row + gid.x;
    if (gid.x >= su.row || cell >= su.cells) {
        return;
    }
    let flags = histogram[su.seen_offset + 2u * cell + 1u];
    if ((flags & STRAY) == 0u) {
        return;
    }
    let stride = su.slices + 2u;
    let aux = su.aux_offset + cell * stride;
    let slot = su.depth_offset + cell;
    let lo = bitcast<f32>(histogram[aux]);
    let hi = select(bitcast<f32>(histogram[aux + 1u]), 3.0e38, (flags & PAST) != 0u);
    let p = vec2<i32>(i32(cell % su.width), i32(cell / su.width));
    var best = 3.0e38;
    var from_cell = 0u;
    for (var r = 1; r <= 3 && best > 1.0e37; r = r + 1) {
        for (var y = -r; y <= r; y = y + 1) {
            for (var x = -r; x <= r; x = x + select(2 * r, 1, abs(y) == r)) {
                let q = p + vec2<i32>(x, y);
                if (any(q < vec2<i32>(0)) || any(q >= vec2<i32>(i32(su.width), i32(su.height)))) {
                    continue;
                }
                let other = u32(q.y) * su.width + u32(q.x);
                let word = histogram[su.depth_offset + other];
                if (word == 0u || (histogram[su.seen_offset + 2u * other + 1u] & STRAY) != 0u) {
                    continue;
                }
                let d = bitcast<f32>(unorder(~word));
                if (d > lo + su.thickness && d < min(hi, best)) {
                    best = d;
                    from_cell = other;
                }
            }
        }
    }
    if (best > 1.0e37) {
        if (histogram[slot] == 0u) {
            histogram[aux] = 0u;
            histogram[aux + 1u] = 0u;
        }
        return;
    }
    let their_aux = su.aux_offset + from_cell * stride;
    var pad = 4.0 * su.thickness;
    if (histogram[their_aux] != 0u) {
        pad = max(pad, 0.5 * (bitcast<f32>(histogram[their_aux + 1u]) - bitcast<f32>(histogram[their_aux])));
    }
    histogram[slot] = histogram[su.depth_offset + from_cell];
    set_range(aux, su.slices, best - pad, best + pad);
    if (su.history > 0.0) {
        let stands = bitcast<f32>(standing[cell]);
        standing[cell] = bitcast<u32>(min(select(su.history, stands, stands > 0.0), su.history * 0.05));
    }
}

@compute @workgroup_size(256, 1, 1)
fn surface_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let cell = gid.y * su.row + gid.x;
    if (gid.x >= su.row || cell >= su.cells) {
        return;
    }
    let aux = su.aux_offset + cell * (su.slices + 2u);
    let slot = su.depth_offset + cell;
    let total = counted(aux, su.slices);
    let had = histogram[slot] != 0u;
    stray(cell, false, false);
    var old_d = 0.0;
    var old_opacity = 0.0;
    if (had) {
        let old_bits = unorder(~histogram[slot]);
        old_d = bitcast<f32>(old_bits);
        old_opacity = f32(old_bits & 15u) / 15.0;
    }
    var d = old_d;
    var opacity = old_opacity;
    var any = false;
    var theirs = 0.0;
    var their_opacity = 0.0;
    var pad = 0.0;
    if (su.tile_shift != 0u) {
        let told = from_tiles(cell);
        if (told.count > 0u) {
            var i = 0;
            any = is_of(cell, told) && (total <= 0.0 || !had || allows(aux, told.d.x, told.pad.x));
            // One behind it is the pixel's unless the pixel's own samples
            // passed it by.
            while (!any && u32(i) + 1u < told.count) {
                i = i + 1;
                any = total <= 0.0 || !had || (allows(aux, told.d[i], told.pad[i]) && (histogram[su.seen_offset + 2u * cell] & (1u << u32(i))) != 0u);
            }
            theirs = told.d[i];
            their_opacity = told.opacity[i];
            pad = told.pad[i];
            // One that is not sharp (a steep edge) speaks for a pixel until
            // that has samples of its own: there is no evidence against it.
            if (blunt(pad) && had && amount_at(theirs, su.amount) >= 2.0) {
                any = false;
                pad = -1.0;
            }
        }
    }
    var found = Found(theirs, theirs, theirs, 0.0, 0.0, false);
    if (total > 0.0 && had) {
        found = find(old_d, aux, su.slices, total, amount_at(old_d, su.amount), su.min_width);
    }
    // A dense surface of its own close behind theirs is the relief of one
    // body, whose heights the tiles only know the highest of.
    let reach = f32(1u << su.tile_shift) * su.pixel + 4.0 * pad;
    let near_total = found.front * amount_at(old_d, su.amount);
    if (any && !found.past && near_total >= 3.0 && found.d > theirs + 0.5 * pad && found.d < theirs + reach) {
        any = false;
    }
    // A surface of the pixel's own in front of theirs takes samples to
    // spare while it is due few: it may be a thread, or strays.
    var ahead = false;
    if (any && total > 0.0 && had && histogram[aux] != 0u) {
        let due = amount_at(theirs, su.amount);
        ahead = before(aux, theirs - pad) >= due + (2.0 * sqrt(due) + 2.0) * max(1.0 - due / 8.0, 0.0);
    }
    if (su.tile_shift != 0u && ahead && found.front < 0.0) {
        // Nearer than where it looked: from its next samples.
        any = false;
        found.front = 0.0;
    }
    let gone = select((pad > 0.0) && (abs(old_d - theirs) < 2.0 * pad), (found.front < 0.3), (total > 0.0));
    if (su.tile_shift != 0u && !any && had && gone) {
        // It is not of the surface it had, and knows no other: it looks
        // again from its next samples, which finds one far behind sooner
        // than its range opens to it.
        for (var i = 0u; i < su.slices + 2u; i = i + 1u) {
            histogram[aux + i] = 0u;
        }
        histogram[slot] = 0u;
        if (total > 0.0) {
            histogram[aux] = bitcast<u32>(found.lo);
            histogram[aux + 1u] = bitcast<u32>(found.hi);
            stray(cell, true, found.past);
        }
        if (su.history > 0.0) {
            let stands = bitcast<f32>(standing[cell]);
            standing[cell] = bitcast<u32>(select(su.history, stands, stands > 0.0) * 0.05);
        }
        return;
    }
    if (total <= 0.0 && !any) {
        if (su.tile_shift != 0u && had && pad == 0.0) {
            // Nor did its tiles count one: there is nothing here, whatever
            // larger tiles made of it.
            histogram[slot] = 0u;
            histogram[aux] = 0u;
        }
        return;
    }
    if (any) {
        let due = amount_at(theirs, su.amount);
        let own = due / (due + TILE_SAY);
        if (total <= 0.0 || !had) {
            d = theirs;
            opacity = their_opacity;
            set_range(aux, su.slices, theirs - pad, theirs + pad);
        } else if (ahead && found.d < theirs - pad) {
            d = found.d;
            opacity = opaque(found.total);
            set_range(aux, su.slices, found.lo, found.hi);
        } else {
            opacity = mix(their_opacity, opaque(found.total), own);
            if (abs(found.d - theirs) < 2.0 * pad) {
                d = mix(theirs, found.d, own);
                set_range(aux, su.slices, min(found.lo, d - pad), max(found.hi, d + pad));
            } else {
                d = theirs;
                set_range(aux, su.slices, theirs - pad, theirs + pad);
            }
        }
    } else {
        d = found.d;
        opacity = opaque(found.total);
        set_range(aux, su.slices, found.lo, found.hi);
        stray(cell, had && found.past, found.past);
    }
    histogram[slot] = word_of(d, opacity);
    if (!had) {
        return;
    }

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
