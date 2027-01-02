// Crystal deposition: atoms wander in from outside, and one that touches
// the crystal hops along its surface before it stays (the model of Aarão
// Reis, di Caprio, Alves and Carrasco, arXiv 2610.20361).
//
// The Rhai twin of the built-in `crystal_deposition` model
// (src/sim/models_3d.rs; docs/projects/simulation-3d.md): the same
// parameters, presets and working values, and the same atoms. The example
// of a 3D model with agents: an atom's record is its cell and how many
// hops it has left, 0 while it wanders.
//
// Channels: x = the distance from the start, plus one, where solid (so
// `ctx.field_max` gives the crystal's size); y = the neighbours it settled
// against; z = the step it came.

const PARAMS = #{
    start: #{
        value: 0, choices: ["An atom", "A floor"], caption: "Start",
        hint: "What the crystal grows from: one atom in the middle, or the whole floor.",
    },
    hops: #{
        value: 2000.0, min: 0.0, max: 20000.0, free: true, caption: "Hops",
        hint: "How many times each atom may hop along the surface before it stays. 0 grows feathery dust, thousands grow flat faces.",
    },
    stay: #{
        value: 0.1, min: 0.0001, max: 1.0, caption: "Hop chance",
        hint: "The chance of each hop, for every neighbor past the first that it would leave. Low values hold atoms in corners.",
    },
    crowd: #{
        value: 0.05, min: 0.0005, max: 1.0, caption: "Crowding",
        hint: "How many atoms move at once, for each place on the surface. Less is truer and slower.",
    },
    quick: #{
        value: 300, min: 1, max: 1000, caption: "Hops a step",
        hint: "How many of its hops an atom makes in one step. More is faster, up to what the graphics card bears.",
    },
};
const INFO = #{
    title: "Crystal Deposition",
    id: "crystal_deposition",
    description: "Atoms wander in, touch the crystal, hop along its surface and settle: facets, terraces or dust.",
    dt: 1.0,
    max_dt: 1.0,
    steps: 4000,
    time_step: false,
    settles: false,
    dimensions: 3,
    lattices: ["fcc", "hcp", "cubic", "hexagonal"],
    grid: [128, 128, 128],
    solid: #{ channel: 0, level: 0.5, style: "cells" },
    presets: [
        #{
            name: "terraces",
            title: "Terraced Cube",
            params: #{ start: 0.0, hops: 2000.0, stay: 0.05, crowd: 0.1, quick: 1000.0 },
            steps: 2000,
            boundary: "zero",
            init: "center",
            coloring: "channel",
            coloring_params: #{ channel: 1.0, scale: 0.2, offset: -0.05, wrap: 0.0 },
            lattice: "cubic",
            grid: [64, 64, 64],
        },
        #{
            name: "rings",
            title: "Growth Rings",
            params: #{ start: 0.0, hops: 2000.0, stay: 0.05, crowd: 0.1, quick: 1000.0 },
            steps: 2000,
            boundary: "zero",
            init: "center",
            coloring: "age",
            coloring_params: #{ window: 300.0, invert: 0.0, wrap: 1.0 },
            lattice: "cubic",
            grid: [64, 64, 64],
            cut: "corner",
        },
        #{
            name: "octahedron",
            title: "Octahedron",
            params: #{ start: 0.0, hops: 10000.0, stay: 0.1, crowd: 0.05, quick: 1000.0 },
            steps: 14000,
            boundary: "zero",
            init: "center",
            coloring: "channel",
            coloring_params: #{ channel: 1.0, scale: 0.11, offset: -0.25, wrap: 0.0 },
            lattice: "fcc",
            grid: [80, 80, 80],
        },
        #{
            name: "forest",
            title: "Crystal Forest",
            params: #{ start: 1.0, hops: 1000.0, stay: 0.1, crowd: 0.03, quick: 500.0 },
            steps: 6000,
            boundary: "zero",
            init: "center",
            coloring: "age",
            coloring_params: #{ window: 6000.0, invert: 1.0, wrap: 0.0 },
            lattice: "fcc",
            grid: [100, 100, 80],
        },
        #{
            name: "block",
            title: "Hexagonal Block",
            params: #{ start: 0.0, hops: 10000.0, stay: 0.2, crowd: 0.05, quick: 1000.0 },
            steps: 9000,
            boundary: "zero",
            init: "center",
            coloring: "channel",
            coloring_params: #{ channel: 1.0, scale: 0.11, offset: -0.25, wrap: 0.0 },
            lattice: "hcp",
            grid: [80, 92, 96],
        },
        #{
            name: "plate",
            title: "Plate",
            params: #{ start: 0.0, hops: 2000.0, stay: 0.05, crowd: 0.05, quick: 1000.0 },
            steps: 4000,
            boundary: "zero",
            init: "center",
            coloring: "channel",
            coloring_params: #{ channel: 1.0, scale: 0.16, offset: 0.0, wrap: 0.0 },
            lattice: "hexagonal",
            grid: [80, 92, 80],
        },
        #{
            name: "clusters",
            title: "Clusters",
            params: #{ start: 0.0, hops: 300.0, stay: 0.1, crowd: 0.05, quick: 300.0 },
            steps: 5000,
            boundary: "zero",
            init: "center",
            coloring: "age",
            coloring_params: #{ window: 5000.0, invert: 1.0, wrap: 0.0 },
            lattice: "fcc",
            grid: [112, 112, 112],
        },
        #{
            name: "dust",
            title: "Dust",
            params: #{ start: 0.0, hops: 0.0, stay: 0.1, crowd: 0.3, quick: 100.0 },
            steps: 1000,
            boundary: "zero",
            init: "center",
            coloring: "age",
            coloring_params: #{ window: 3000.0, invert: 1.0, wrap: 0.0 },
            lattice: "cubic",
            grid: [128, 128, 128],
        },
    ],
};

// Sideways a floor's block goes on round; a crystal's ends at its sides.
fn wrapped(c, p, ctx) {
    if p.start == 0 { return c; }
    let w = to_float(ctx.width);
    let h = to_float(ctx.height);
    vec3(c.x - w * floor(c.x / w), c.y - h * floor(c.y / h), c.z)
}

fn inside_block(c, ctx) {
    c.x >= 0.0 && c.y >= 0.0 && c.z >= 0.0 && c.x < to_float(ctx.width) && c.y < to_float(ctx.height) && c.z < to_float(ctx.depth)
}

fn solid(c, p, ctx) {
    let q = wrapped(c, p, ctx);
    inside_block(q, ctx) && read_at(q).x > 0.0
}

// How many of a cell's neighbours are solid.
fn against(c, p, ctx) {
    let n = 0;
    for k in 0..near_count() {
        if solid(near_cell(c, k), p, ctx) { n = n + 1; }
    }
    n
}

fn far(c, p, ctx) {
    let at = place(c);
    if p.start == 1 { return at.z; }
    length(at - place(ctx.middle))
}

fn cell_step(cell, p, ctx) {
    let come = take_deposit();
    if cell.x > 0.0 || come <= 0.0 { return cell; }
    vec4(far(ctx.cell, p, ctx) + 1.0, against(ctx.cell, p, ctx), ctx.step, 0.0)
}

fn cell_seed(inside, noise, p, ctx) {
    let on = if p.start == 1 { ctx.cell.z == 0.0 } else { ctx.cell.x == ctx.middle.x && ctx.cell.y == ctx.middle.y && ctx.cell.z == ctx.middle.z };
    vec4(if on { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0)
}

// A walk is thousands of draws, each turning on the ones before: one that
// rounds the other way on another machine grows another crystal there. So
// what decides a move is in whole numbers, or in products of a few bits;
// a length, whose root's last digit is anyone's, is cut to a whole one,
// off the values a grid's lengths come near.
fn whole(v) { floor(v + 0.37) }

// The crystal's size, in space.
fn size_now(ctx) { whole(max(ctx.field_max - 1.0, 0.0)) }

// The chance to leave so many neighbors. Multiplied out: the last digits
// of pow() differ between machines, and atoms tried this often would grow
// another crystal.
fn stay_chance(touching, p) {
    let chance = 1.0;
    for j in 1..13 {
        if j >= touching { break; }
        chance *= p.stay;
    }
    chance
}

// How far from the middle a ball stays inside the block.
fn half_block(ctx) {
    let m = place(ctx.middle);
    let top = place(ctx.width - 1, ctx.height - 1, ctx.depth - 1);
    min(min(min(m.x, m.y), m.z), min(min(top.x - m.x, top.y - m.y), top.z - m.z))
}

fn height_of(ctx) { place(0, 0, ctx.depth - 1).z }

// A draw's 24 bits.
fn bits(salt) { to_int(rand(salt) * 16777216.0) }

// A way to go, any as likely as another: a place in whole numbers between
// `least` and 127 from the middle, drawn from the cube about it until one
// is there.
fn ball(salt, least) {
    for t in 0..96 {
        let b = bits(salt + t);
        let x = 2 * (b % 128) - 127;
        let y = 2 * ((b / 128) % 128) - 127;
        let z = 2 * ((b / 16384) % 128) - 127;
        let far = x * x + y * y + z * z;
        if far >= least * least && far <= 16129 {
            return vec3(to_float(x), to_float(y), to_float(z));
        }
    }
    vec3(127.0, 1.0, 1.0)
}

fn launch(salt, p, ctx) {
    let out = size_now(ctx) + 5.0;
    if p.start == 1 {
        let x = floor(rand(salt) * to_float(ctx.width));
        let y = floor(rand(salt + 20) * to_float(ctx.height));
        let z = settle(0.0, 0.0, min(out + 4.0, height_of(ctx) - 1.0)).z;
        return vec4(x, y, z, 0.0);
    }
    // From the distance to a fifteenth past it.
    let r = floor(min(out * 1.0625, half_block(ctx) - 1.0));
    vec4(settle(place(ctx.middle) + ball(2000 + 100 * salt, 119) * r / 128.0), 0.0)
}

fn agent_seed(p, ctx) { launch(1, p, ctx) }

// One move through open space: a long one when the crystal is far.
fn wander(c, k, away, p, ctx) {
    if away > 12.0 {
        return settle(place(c) + ball(4000 + 100 * k, 100) * (away - 6.0) / 128.0);
    }
    let n = min(to_int(floor(rand(100 + k) * to_float(near_count()))), near_count() - 1);
    wrapped(near_cell(c, n), p, ctx)
}

// Where an atom may hop: the places it touches, and where the lattice has
// two faces to a corner, the ones past an edge too -- an atom that could
// not turn a corner would never leave the face it landed on.
fn way_count() {
    if near_count() == 6 { 18 } else if near_count() == 8 { 20 } else { near_count() }
}

fn way(c, k) {
    if k < near_count() { return near_cell(c, k); }
    // Its own layer's neighbours, moved a layer up or down; then, of a
    // square's, the corners of the layer.
    let sides = near_count() - 2;
    let j = k - near_count();
    if j < 2 * sides {
        let up = if j < sides { 1.0 } else { -1.0 };
        return near_cell(c, j % sides) + vec3(0.0, 0.0, up);
    }
    let n = j - 2 * sides;
    near_cell(near_cell(c, n), (n + 1) % sides)
}

fn agent_step(a, p, ctx) {
    let size = size_now(ctx);
    let room = 0.5 * 6.28318530718 * 4.0 * (size + 1.0) * (size + 1.0);
    let edge = floor(half_block(ctx)) - 3.0;
    let reach = min(2.0 * size + 16.0, 1.6 * edge);
    if p.start == 1 {
        room = to_float(ctx.width * ctx.height);
        edge = height_of(ctx) - 5.0;
        reach = min(size + 40.0, edge + 4.0);
    }
    // As many at once as the surface has room for; the rest wait outside.
    if to_float(ctx.agent) >= max(p.crowd * room, 1.0) { return launch(2, p, ctx); }
    // Grown to the block's side: it stops there.
    if size > edge { return a; }
    let c = vec3(a.x, a.y, a.z);
    if solid(c, p, ctx) { return launch(3, p, ctx); }
    if a.w <= 0.0 {
        for k in 0..80 {
            if against(c, p, ctx) > 0 { return vec4(c, max(p.hops, 0.0) + 1.0); }
            let r = whole(far(c, p, ctx));
            if r > reach { return launch(4, p, ctx); }
            // Over a floor no long moves: sideways they could pass through.
            let away = if p.start == 1 { 0.0 } else { r - size };
            c = wander(c, k, away, p, ctx);
        }
        return vec4(c, 0.0);
    }
    let left = a.w;
    let touching = against(c, p, ctx);
    for k in 0..1000 {
        if k >= p.quick || left <= 1.0 { break; }
        left = left - 1.0;
        // One draw: the way, and what is left of it for the chance.
        let q = bits(400 + k) * way_count();
        let n = q / 16777216;
        if touching > 1 && to_float(q % 16777216) / 16777216.0 >= stay_chance(touching, p) { continue; }
        let to = wrapped(way(c, n), p, ctx);
        if !inside_block(to, ctx) || solid(to, p, ctx) { continue; }
        let m = against(to, p, ctx);
        if m > 0 {
            c = to;
            touching = m;
        }
    }
    if left <= 1.0 {
        deposit(c, 1.0);
        return launch(5, p, ctx);
    }
    vec4(c, left)
}

// What the largest crystal the block holds has room for: a ball's surface,
// or the floor.
fn agent_count(p, w, h, d) {
    let side = to_float(min(min(w, h), d));
    let room = if p.start == 1 { to_float(w) * to_float(h) } else { 3.141592653589793 * side * side };
    max(room * p.crowd, 4.0)
}
