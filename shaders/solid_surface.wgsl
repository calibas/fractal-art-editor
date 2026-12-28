// Solid rendering: where the surface is (docs/archive/projects/flame-solids.md).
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
// A THIN SHEET gives a pixel few samples, and one with none of them cannot
// know of it: what is behind shows through, for billions of iterations. But
// a sheet's samples lie on a plane, however few. While a pixel is due under
// one of the amount, it asks the pixels about it for theirs (`sheet_about`).
//
// Depth here is away from the eye; a shadow map's is away from the light,
// and is stored alike (`~order(d) == order(-d)`).

struct SurfaceParams {
    cells: u32,
    // Word offsets in the histogram: the cells' depths (one word each),
    // and their ranges, counts and nearest samples (`slices + 3` words each).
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
    // What each pixel tells its neighbours, `TOLD` words each (0: a shadow
    // map, whose texels tell nothing), the picture's size, and the world to
    // a pixel at unit magnification.
    told_offset: u32,
    width: u32,
    height: u32,
    pixel: f32,
    // Whether pixels ask their neighbours yet.
    listens: u32,
}

// The depth of a sample the pixel has of its surface, and of the nearest it
// had this epoch, as surfaces are stored; 0, none. In place of the first,
// where it took its surface from its neighbours: how many samples of it it
// was due and has not had, in 64ths (1 to `NONE`, which no depth is). 0: it
// has had neither, and judges alone.
const TOLD: u32 = 2u;
const NONE: u32 = 256u;

// A pixel due this many of the amount judges alone where its surface is. The
// depth it reads out of its slices still pits a sheet, so where its samples
// lie on one to a twentieth of a pixel (`FLAT`), it takes the sheet's.
const ALONE: f32 = 1.0;
const FLAT: f32 = 0.05;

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

fn decode(word: u32) -> f32 {
    return bitcast<f32>(unorder(~word));
}

// The mass that makes a surface, seen from a depth: a pixel covers more of
// the world the farther off it looks.
fn magnified(d: f32) -> f32 {
    return max(1.0 + su.perspective * d, 1.0e-3);
}

struct Found {
    d: f32,
    lo: f32,
    hi: f32,
}

// What a cell's counts say: its surface, and the range to look for it in
// next.
fn find(aux: u32, k: u32, old_d: f32, total: f32, amount: f32) -> Found {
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
    return Found(d, lo, hi);
}

// A surface the pixels about one agree on: where it is at the pixel, how it
// leans (the world a pixel), and the pixel's own sample of it, if any.
struct Sheet {
    ok: bool,
    d: f32,
    lean: vec2<f32>,
    own: f32,
    // The samples of it a pixel was due this epoch.
    due: f32,
    // Whether they lie on it to a pixel's width: a sheet, not a body's skin.
    thin: bool,
    // How far from it they lie.
    off: f32,
}

// What the pixels of a workgroup, and those within `REACH` of it, tell: each
// is asked a hundred times.
const REACH: i32 = 4;
var<workgroup> heard: array<vec2<f32>, 256>;

fn hear(corner: vec2<i32>, i: u32) {
    let q = corner - REACH + vec2<i32>(i32(i % 16u), i32(i / 16u));
    var d = vec2<f32>(3.0e38);
    if (all(q >= vec2<i32>(0)) && all(q < vec2<i32>(i32(su.width), i32(su.height)))) {
        let at = su.told_offset + TOLD * (u32(q.y) * su.width + u32(q.x));
        let words = vec2<u32>(histogram[at], histogram[at + 1u]);
        d = select(vec2<f32>(decode(words.x), decode(words.y)), d, words < vec2<u32>(NONE));
    }
    heard[i] = d;
}

// The nearest surface that the samples of the pixels within `r` lie on. A
// thin sheet's lie on a plane, whatever their number; strays seldom do, and
// not many. So each depth, nearest first, is asked how many agree with it.
fn sheet_about(p: vec2<i32>, local: vec2<i32>, r: i32, amount: f32, missed: f32, old_d: f32) -> Sheet {
    let from_q = max(p - r, vec2<i32>(0));
    let to_q = min(p + r, vec2<i32>(i32(su.width), i32(su.height)) - 1);
    let cells = f32((to_q.x - from_q.x + 1) * (to_q.y - from_q.y + 1));
    let base = (local.y + REACH - p.y) * 16 + local.x + REACH - p.x;
    var sheet = Sheet(false, 0.0, vec2<f32>(0.0), 3.0e38, 0.0, false, 0.0);
    var past = -3.0e38;
    var gone: array<vec4<f32>, 4>;
    var refused = 0;
    for (var tries = 0; tries < 6; tries = tries + 1) {
        var first = 3.0e38;
        var at = vec2<f32>(0.0);
        for (var y = from_q.y; y <= to_q.y; y = y + 1) {
            for (var x = from_q.x; x <= to_q.x; x = x + 1) {
                let o = vec2<f32>(vec2<i32>(x, y) - p);
                let both = heard[base + y * 16 + x];
                if (min(both.x, both.y) >= first) {
                    continue;
                }
                for (var w = 0; w < 2; w = w + 1) {
                    let d = select(both.x, both.y, w == 1);
                    if (d <= past || d >= first) {
                        continue;
                    }
                    var known = false;
                    for (var g = 0; g < refused; g = g + 1) {
                        known = known || abs(d - gone[g].x - dot(gone[g].yz, o)) < gone[g].w;
                    }
                    if (!known) {
                        first = d;
                        at = o;
                    }
                }
            }
        }
        if (first > 1.0e37) {
            return sheet;
        }
        let pixel = su.pixel * magnified(first);
        let reach = max(su.thickness, pixel);
        // Those a surface through it could pass through, and the plane that
        // fits them best.
        var n = 0.0;
        var s1 = vec3<f32>(0.0);
        var s2 = vec3<f32>(0.0);
        var sd = vec2<f32>(0.0);
        for (var y = from_q.y; y <= to_q.y; y = y + 1) {
            for (var x = from_q.x; x <= to_q.x; x = x + 1) {
                let o = vec2<f32>(vec2<i32>(x, y) - p);
                let e = heard[base + y * 16 + x] - first;
                let d = select(e.y, e.x, abs(e.x) < abs(e.y));
                if (abs(d) <= reach + 4.0 * pixel * length(o - at)) {
                    n = n + 1.0;
                    s1 = s1 + vec3<f32>(o, d);
                    s2 = s2 + vec3<f32>(o.x * o.x, o.x * o.y, o.y * o.y);
                    sd = sd + o * d;
                }
            }
        }
        if (n < 3.0) {
            past = first;
            continue;
        }
        let mid = s1 / n;
        let xx = s2.x - n * mid.x * mid.x + 0.1;
        let xy = s2.y - n * mid.x * mid.y;
        let yy = s2.z - n * mid.y * mid.y + 0.1;
        let v = sd - n * mid.z * mid.xy;
        let lean = vec2<f32>(yy * v.x - xy * v.y, xx * v.y - xy * v.x) / (xx * yy - xy * xy);
        let here = first + mid.z - dot(lean, mid.xy);
        let near = 0.5 * reach + pixel + 0.5 * (abs(lean.x) + abs(lean.y));
        // Those that lie on it.
        var on = 0.0;
        var middle = vec2<f32>(0.0);
        var own = 3.0e38;
        var off = 0.0;
        var lately = 0.0;
        var before = 0.0;
        for (var y = from_q.y; y <= to_q.y; y = y + 1) {
            for (var x = from_q.x; x <= to_q.x; x = x + 1) {
                let o = vec2<f32>(vec2<i32>(x, y) - p);
                let e = heard[base + y * 16 + x] - here - dot(lean, o);
                let d = select(e.y, e.x, abs(e.x) < abs(e.y));
                if (min(e.x, e.y) < -near) {
                    before = before + 1.0;
                }
                if (abs(d) <= near) {
                    on = on + 1.0;
                    middle = middle + o;
                    off = off + d * d;
                    lately = lately + select(0.0, 1.0, abs(e.y) <= near);
                    if (x == p.x && y == p.y) {
                        own = here + d;
                    }
                }
            }
        }
        // Samples of a sheet lie on it, to its own thickness; dust fills all
        // the room it is given. And where a sheet turns edge-on no plane is
        // it: there the pixel's own counts are many, and know better.
        let steep = abs(lean.x) + abs(lean.y);
        let lies = on > 3.0 && sqrt(off / (on - 3.0)) < 0.25 * su.thickness + 0.12 * (pixel + 0.5 * steep);
        // What it gives a pixel in an epoch, which is what the amount is of.
        let due = -log(1.0 - min(lately / cells, 0.98));
        let has = own < 1.0e37;
        // One with none of its own is of it if they are all about it: past
        // the edge they are to one side. The less so, the more it was due
        // and missed; and what has as many in front of it is dust.
        let within = steep < 2.0 * pixel && on >= 5.0 && on > 2.0 * before && missed + due < 1.5 * (1.0 - 2.0 * length(middle) / (f32(r) * on));
        let rough = sqrt(off / on);
        if (due >= select(0.7, 0.35, abs(here - old_d) < near) * min(amount, 3.0) && lies && (has || within)) {
            return Sheet(true, here, lean, own, due, steep < 2.0 * pixel && rough < 0.5 * pixel + 0.3 * steep, rough);
        }
        if (on < 3.0 || refused == 4) {
            past = first;
            continue;
        }
        gone[refused] = vec4<f32>(here, lean, near);
        refused = refused + 1;
    }
    return sheet;
}

// What each pixel tells: its nearest sample.
@compute @workgroup_size(256, 1, 1)
fn hit_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let cell = gid.y * su.row + gid.x;
    if (gid.x >= su.row || cell >= su.cells) {
        return;
    }
    let aux = su.aux_offset + cell * (su.slices + 3u);
    histogram[su.told_offset + TOLD * cell + 1u] = select(histogram[aux + 2u + su.slices], histogram[su.depth_offset + cell], histogram[aux] == 0u);
}

// ...and the one it keeps, which `pixel_main` left with its counts.
@compute @workgroup_size(256, 1, 1)
fn keep_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let cell = gid.y * su.row + gid.x;
    if (gid.x >= su.row || cell >= su.cells) {
        return;
    }
    let aux = su.aux_offset + cell * (su.slices + 3u);
    histogram[su.told_offset + TOLD * cell] = histogram[aux + 2u + su.slices];
    histogram[aux + 2u + su.slices] = 0u;
}

// A shadow map's texels, each by its own counts.
@compute @workgroup_size(256, 1, 1)
fn surface_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let cell = gid.y * su.row + gid.x;
    if (gid.x >= su.row || cell >= su.cells) {
        return;
    }
    settle(cell, Sheet(false, 0.0, vec2<f32>(0.0), 3.0e38, 0.0, false, 0.0));
}

// The pixels, by theirs and, where those are too few, by what the pixels
// about them tell.
@compute @workgroup_size(8, 8, 1)
fn pixel_main(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(local_invocation_id) lid: vec3<u32>, @builtin(local_invocation_index) index: u32) {
    if (su.listens != 0u) {
        let corner = vec2<i32>(gid.xy) - vec2<i32>(lid.xy);
        for (var i = index; i < 256u; i = i + 64u) {
            hear(corner, i);
        }
    }
    workgroupBarrier();
    if (gid.x >= su.width || gid.y >= su.height) {
        return;
    }
    let cell = gid.y * su.width + gid.x;
    var sheet = Sheet(false, 0.0, vec2<f32>(0.0), 3.0e38, 0.0, false, 0.0);
    if (su.listens != 0u) {
        let word = histogram[su.depth_offset + cell];
        let old_d = select(decode(word), 0.0, word == 0u);
        let zr = magnified(old_d);
        let amount = su.amount * zr * zr;
        let kept = histogram[su.told_offset + TOLD * cell];
        let missed = select(f32(kept) / 64.0, 0.0, kept >= NONE);
        sheet = sheet_about(vec2<i32>(gid.xy), vec2<i32>(lid.xy), select(4, 3, amount >= 0.2), amount, missed, select(old_d, 3.0e38, word == 0u));
        sheet.ok = sheet.ok && (amount < ALONE || (sheet.own < 1.0e37 && sheet.off < FLAT * su.pixel * zr));
    }
    settle(cell, sheet);
}

// The cell's surface for the next epoch.
fn settle(cell: u32, sheet: Sheet) {
    let k = su.slices;
    let aux = su.aux_offset + cell * (k + 3u);
    let slot = su.depth_offset + cell;
    let tells = su.told_offset + TOLD * cell;
    var total = 0.0;
    for (var i = 0u; i < k; i = i + 1u) {
        total = total + f32(histogram[aux + 2u + i]);
    }
    let had = histogram[slot] != 0u;
    let looked = histogram[aux] != 0u;
    if (su.told_offset == 0u) {
        histogram[aux + 2u + k] = 0u;
        if (total <= 0.0) {
            return;
        }
    }
    var old_d = 0.0;
    var old_opacity = 0.0;
    if (had) {
        let old_bits = unorder(~histogram[slot]);
        old_d = bitcast<f32>(old_bits);
        old_opacity = f32(old_bits & 15u) / 15.0;
    }
    let zr = magnified(old_d);
    let amount = su.amount * zr * zr;
    var found = Found(old_d, 0.0, 0.0);
    if (total > 0.0) {
        found = find(aux, k, old_d, total, amount);
    } else if (looked) {
        found = Found(old_d, bitcast<f32>(histogram[aux]), bitcast<f32>(histogram[aux + 1u]));
    }
    // Its opacity: whole from one and a half times the amount, none below
    // half of it.
    var opacity = old_opacity;
    if (total > 0.0) {
        opacity = smoothstep(0.5, 1.5, total / max(amount, 1.0e-6));
    }
    var known = had;

    if (su.told_offset != 0u) {
        var keeps = histogram[tells];
        let now = histogram[tells + 1u];
        if (su.listens != 0u && amount < ALONE) {
            let missed = select(f32(keeps) / 64.0, 0.0, keeps >= NONE);
            let pixel = su.pixel * zr;
            if (sheet.ok) {
                let has = sheet.own < 1.0e37;
                let steep = abs(sheet.lean.x) + abs(sheet.lean.y);
                let near = max(su.thickness, pixel) + steep;
                if (!had || sheet.thin || abs(found.d - sheet.d) > near) {
                    let d = select(sheet.d, sheet.own, has && !sheet.thin);
                    let pad = select(0.5 * near, 3.0 * pixel + steep, sheet.thin);
                    found = Found(d, d - pad, d + pad);
                    known = true;
                    if (total <= 0.0) {
                        opacity = 1.0;
                    }
                }
                keeps = select(u32(clamp((missed + sheet.due) * 64.0, 1.0, 255.0)), ~order(bitcast<u32>(sheet.own)), has);
            } else if (had && looked && keeps > 0u && keeps < NONE) {
                // It took its surface from its neighbours, who no longer
                // have it: the nearest it has seen itself.
                if (now != 0u) {
                    let d = decode(now);
                    if (abs(d - old_d) > max(su.thickness, pixel)) {
                        found = Found(d, d - su.thickness, d + su.thickness);
                    }
                } else {
                    known = false;
                }
                keeps = 0u;
            }
        } else {
            keeps = now;
            // Its sheet's, if it is as deep as its counts say to look, or if
            // they had the amount by there. Not one in front of that: such a
            // sheet has less than the amount.
            let near = max(su.thickness, su.pixel * zr) + abs(sheet.lean.x) + abs(sheet.lean.y);
            var upto = 0.0;
            let from_d = bitcast<f32>(histogram[aux]);
            let step = (bitcast<f32>(histogram[aux + 1u]) - from_d) / f32(k - 2u);
            for (var i = 0u; i < k; i = i + 1u) {
                if (from_d + (f32(i) - 1.0) * step <= sheet.d) {
                    upto = upto + f32(histogram[aux + 2u + i]);
                }
            }
            if (sheet.ok && ((sheet.d > found.d - near && sheet.d < found.hi + near) || (looked && upto >= amount))) {
                found.d = sheet.d;
            }
            // All it counted lies past where it looked: from its nearest.
            if (looked && now != 0u && total > 0.0 && f32(histogram[aux + 1u + k]) == total) {
                let d = decode(now);
                let width = max(bitcast<f32>(histogram[aux + 1u]) - bitcast<f32>(histogram[aux]), su.thickness);
                found = Found(d, d - 0.5 * width, d + 2.0 * width);
            }
        }
        histogram[aux + 2u + k] = keeps;
    }
    if (!known) {
        for (var i = 0u; i < k + 2u; i = i + 1u) {
            histogram[aux + i] = 0u;
        }
        histogram[slot] = 0u;
        return;
    }
    let d = found.d;
    histogram[aux] = select(bitcast<u32>(found.lo), 0x00800000u, found.lo == 0.0);
    histogram[aux + 1u] = bitcast<u32>(found.hi);
    for (var i = 0u; i < k; i = i + 1u) {
        histogram[aux + 2u + i] = 0u;
    }
    histogram[slot] = ~order((bitcast<u32>(d) & 0xFFFFFFF0u) | u32(round(opacity * 15.0)));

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
