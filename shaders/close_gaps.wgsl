// Solid rendering: closing the small gaps in a surface
// (docs/archive/projects/flame-3d-next.md, 2).
//
// A cell (a pixel, or a texel of a light's shadow map) is a gap where the
// surface about it, on opposite sides and at one depth, is nearer than its
// own, and the way across is no longer than `gap`, in the world. It then
// takes that surface's depth (`close_cells`, into a copy: the render finds
// its surface from its own depths, and must go on finding it) and its
// colour and density (`close_colour`).
//
// Not looked for past `REACH` cells: a gap wider than that on the screen
// stays open however small it is in the world.

struct GapParams {
    width: u32,
    height: u32,
    // Word offsets of the depths read, and of their closed copy.
    source_offset: u32,
    closed_offset: u32,
    // The widest gap closed, and a cell's width at unit magnification.
    gap: f32,
    unit: f32,
    perspective: f32,
    thickness: f32,
    // The rows of this dispatch; and the first the colours in hand cover,
    // and the first of the picture they are written to.
    from_row: u32,
    rows: u32,
    in_row: u32,
    out_row: u32,
}

@group(0) @binding(0) var<storage, read> source: array<u32>;
@group(0) @binding(1) var<uniform> gp: GapParams;
@group(0) @binding(2) var<storage, read_write> closed: array<u32>;
@group(0) @binding(3) var colour: texture_2d<f32>;
@group(0) @binding(4) var closed_colour: texture_storage_2d<rgba32float, write>;

const REACH: i32 = 16;
const NONE: f32 = 3.0e38;

fn decode(enc: u32) -> u32 {
    let ord = ~enc;
    return select(~ord, ord ^ 0x80000000u, (ord & 0x80000000u) != 0u);
}

fn encode(b: u32) -> u32 {
    return ~select(b | 0x80000000u, ~b, (b & 0x80000000u) != 0u);
}

fn at(p: vec2<i32>) -> u32 {
    if (p.x < 0 || p.y < 0 || p.x >= i32(gp.width) || p.y >= i32(gp.height)) {
        return 0u;
    }
    return source[gp.source_offset + u32(p.y) * gp.width + u32(p.x)];
}

// A cell's depth, `NONE` where it has none.
fn depth_of(p: vec2<i32>) -> f32 {
    let enc = at(p);
    if (enc == 0u) {
        return NONE;
    }
    return bitcast<f32>(decode(enc));
}

// The same, of a surface: dust closes nothing.
fn surface_of(p: vec2<i32>) -> f32 {
    let enc = at(p);
    if (enc == 0u) {
        return NONE;
    }
    let bits = decode(enc);
    return select(NONE, bitcast<f32>(bits), (bits & 15u) >= 8u);
}

// A cell's width in the world at a depth.
fn cell_width(d: f32) -> f32 {
    return gp.unit * max(1.0 + gp.perspective * d, 1.0e-3);
}

struct Across {
    // Cells to the surface on either side; 0 where they are no pair.
    sides: vec2<i32>,
    // The surface's depth here, between the two.
    depth: f32,
}

// The surface on both sides of `p` along `o`, where `p`, at depth `d`, is
// a gap in it.
fn across(p: vec2<i32>, d: f32, o: vec2<i32>) -> Across {
    let open = Across(vec2<i32>(0, 0), 0.0);
    let long = length(vec2<f32>(o));
    let nearer = d - 2.0 * gp.thickness;
    var sides = vec2<i32>(0, 0);
    var depths = vec2<f32>(0.0, 0.0);
    // As far as the gap may be where the surface is half as far off.
    let most = min(REACH, i32(gp.gap / (0.5 * long * select(cell_width(d), gp.unit * 0.5, d > 1.0e37))) + 2);
    for (var i = 1; i <= most; i = i + 1) {
        for (var s = 0; s < 2; s = s + 1) {
            if (sides[s] == 0) {
                let there = surface_of(p + select(-o, o, s == 0) * i);
                if (there < nearer) {
                    sides[s] = i;
                    depths[s] = there;
                }
            }
        }
        if (sides.x > 0 && sides.y > 0) {
            break;
        }
    }
    if (sides.x == 0 || sides.y == 0) {
        return open;
    }
    let step = cell_width(min(depths.x, depths.y)) * long;
    let way = f32(sides.x + sides.y) * step;
    // As wide as the surface is there, tilted or not. Half a cell is as
    // well as a width is known.
    let tilt = (depths.y - depths.x) / way;
    if ((way - 1.5 * step) * sqrt(1.0 + tilt * tilt) > gp.gap) {
        return open;
    }
    // A surface, which goes on past its edge, and no thread: closed
    // across, a lone line's every bend would thicken it.
    for (var s = 0; s < 2; s = s + 1) {
        let beyond = surface_of(p + select(-o, o, s == 0) * (sides[s] + 1));
        if (abs(beyond - depths[s]) > 3.0 * step + 2.0 * gp.thickness) {
            return open;
        }
    }
    // One surface, however it slopes, short of edge on.
    if (abs(depths.y - depths.x) > 1.5 * way + 2.0 * gp.thickness) {
        return open;
    }
    let depth = mix(depths.x, depths.y, f32(sides.x) / f32(sides.x + sides.y));
    // Deeper than it is wide: a groove's floor is surface too.
    if (d - depth < max(2.0 * gp.thickness, way)) {
        return open;
    }
    return Across(sides, depth);
}

fn way(k: i32) -> vec2<i32> {
    switch (k) {
        case 0: { return vec2<i32>(1, 0); }
        case 1: { return vec2<i32>(0, 1); }
        case 2: { return vec2<i32>(1, 1); }
        default: { return vec2<i32>(1, -1); }
    }
}

@compute @workgroup_size(8, 8, 1)
fn close_cells(@builtin(global_invocation_id) gid: vec3<u32>) {
    let y = gid.y + gp.from_row;
    if (gid.x >= gp.width || gid.y >= gp.rows || y >= gp.height) {
        return;
    }
    let p = vec2<i32>(i32(gid.x), i32(y));
    let slot = gp.closed_offset + y * gp.width + gid.x;
    let d = depth_of(p);
    var depth = 0.0;
    var weight = 0.0;
    var ways = 0;
    for (var k = 0; k < 4; k = k + 1) {
        let a = across(p, d, way(k));
        if (a.sides.x > 0) {
            let w = 1.0 / f32(a.sides.x + a.sides.y);
            depth = depth + a.depth * w;
            weight = weight + w;
            ways = ways + 1;
        }
    }
    // Two ways across: one alone is the crook of a corner.
    if (ways < 2) {
        closed[slot] = at(p);
        return;
    }
    closed[slot] = encode(bitcast<u32>(depth / weight) | 15u);
}

fn colour_at(p: vec2<i32>) -> vec4<f32> {
    let q = vec2<i32>(p.x, p.y - i32(gp.in_row));
    let size = vec2<i32>(textureDimensions(colour));
    if (q.x < 0 || q.y < 0 || q.x >= size.x || q.y >= size.y) {
        return vec4<f32>(0.0);
    }
    return textureLoad(colour, q, 0);
}

fn is_closed(p: vec2<i32>) -> bool {
    if (p.x < 0 || p.y < 0 || p.x >= i32(gp.width) || p.y >= i32(gp.height)) {
        return false;
    }
    return closed[gp.closed_offset + u32(p.y) * gp.width + u32(p.x)] != at(p);
}

@compute @workgroup_size(8, 8, 1)
fn close_colour(@builtin(global_invocation_id) gid: vec3<u32>) {
    let y = gid.y + gp.from_row;
    if (gid.x >= gp.width || gid.y >= gp.rows || y >= gp.height) {
        return;
    }
    let p = vec2<i32>(i32(gid.x), i32(y));
    var out = colour_at(p);
    let d = depth_of(p);
    if (is_closed(p)) {
        // The surface's on either side, a cell in from the edge, which the
        // surface covers only part of; the nearer side for more.
        var rgb = vec3<f32>(0.0);
        var mass = 0.0;
        var weight = 0.0;
        for (var k = 0; k < 4; k = k + 1) {
            let o = way(k);
            let a = across(p, d, o);
            for (var s = 0; s < 2 && a.sides.x > 0; s = s + 1) {
                let u = select(-o, o, s == 0);
                let c = colour_at(p + u * (a.sides[s] + 1));
                let w = 1.0 / f32(a.sides[s]);
                rgb = rgb + c.rgb * (c.a * w);
                mass = mass + c.a * w;
                weight = weight + w;
            }
        }
        if (mass > 0.0) {
            out = vec4<f32>(rgb / mass, mass / weight);
        }
    } else if (d < 1.0e37) {
        // Beside a gap that closed, the edge it no longer has: as dense as
        // the surface inside it.
        for (var k = 0; k < 8; k = k + 1) {
            let o = select(-way(k % 4), way(k % 4), k < 4);
            if (!is_closed(p + o)) {
                continue;
            }
            let inner = colour_at(p - o);
            if (inner.a > out.a && !is_closed(p - o) && abs(surface_of(p - o) - d) < cell_width(d) * 3.0 + 2.0 * gp.thickness) {
                out = inner;
            }
        }
    }
    textureStore(closed_colour, vec2<i32>(p.x, p.y - i32(gp.out_row)), out);
}
