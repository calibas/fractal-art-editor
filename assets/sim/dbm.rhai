// The dielectric breakdown model (Niemeyer, Pietronero and Wiesmann):
// a discharge growing where the electric field is strongest -- Lichtenberg
// figures, lightning.
//
// The Rhai twin of the built-in `dbm` model (src/sim/models.rs;
// docs/projects/rhai-plugins.md, P4): the same parameters, presets and
// working values, and the same field.
//
// Three passes, the second repeated `relax` times a step (`INFO.repeat`):
// growth, then Laplace's equation relaxed between the electrode at 1 and
// the pattern at 0 (or its surface tension), then each candidate site's
// growth weight -- or, with one site a step, its exponential race time,
// whose smallest the field's minimum picks (`ctx.field_min`).
// Channels: x = the race time or the weight, y = the potential, z = the
// step a site joined, w = in the pattern.

// The electrode: the grid's rim, or the channel's top row.

const PARAMS = #{
    eta: #{
        value: 1.0, min: 0.0, max: 4.0, caption: "Field exponent η",
        hint: "How strongly growth favors the tips. 0 is a solid blob, 1 a natural lightning pattern; higher is nearly a line.",
    },
    relax: #{
        value: 10.0, min: 1.0, max: 200.0, caption: "Relaxation sweeps",
        hint: "How accurately the field is worked out between growth steps. 5 to 50 works well; more takes longer and looks about the same.",
    },
    surface_tension: #{
        value: 0.0, min: 0.0, max: 0.1, caption: "Tip penalty d₀",
        hint: "Holds back sharp tips, for thinner, straighter branches. Above about 0.05 growth stops; 0 is the original model.",
    },
    selection: #{
        value: 0, choices: ["One site (race)", "All sites (rate)"], caption: "Growth",
        hint: "How many sites grow in each step.\nOne site (race): One, for branching lightning.\nAll sites (rate): The whole edge at once, for fingers of fluid.",
    },
    rate: #{
        value: 0.05, min: 0.001, max: 1.0, caption: "Growth rate",
        hint: "How fast the edge advances with All sites. Small is smooth and slow; large is coarse. One site does not use it.",
    },
    electrode: #{
        value: 0, choices: ["Radial", "Channel"], caption: "Far electrode",
        hint: "Where the current runs to.\nRadial: A circle around the center, for a discharge from a point.\nChannel: One edge, for a discharge from a line. Use a line seed.",
    },
};
const INFO = #{
    title: "Dielectric Breakdown",
    id: "dbm",
    description: "A discharge that branches into whichever gap has the strongest field, one site at a time, exactly as the paper draws it. Lightning and Lichtenberg figures.",
    dt: 1.0,
    max_dt: 1.0,
    steps: 5000,
    state: "discrete",
    time_step: false,
    repeat: #{ pass: 2, param: "relax" },
    presets: [
        #{
            name: "lichtenberg",
            title: "Lichtenberg figure",
            params: #{ eta: 1.0, relax: 10.0, surface_tension: 0.0, selection: 0.0, rate: 0.05, electrode: 0.0 },
            steps: 5000,
            boundary: "clamp",
            init: "center",
            coloring: "channel",
            coloring_params: #{ channel: 3.0, scale: 1.0, offset: 0.0, wrap: 0.0 },
            matte: #{ channel: "w" },
        },
        #{
            name: "dense",
            title: "Dense (η = 0)",
            params: #{ eta: 0.0, relax: 10.0, surface_tension: 0.0, selection: 0.0, rate: 0.05, electrode: 0.0 },
            steps: 5000,
            boundary: "clamp",
            init: "center",
            coloring: "channel",
            coloring_params: #{ channel: 3.0, scale: 1.0, offset: 0.0, wrap: 0.0 },
            matte: #{ channel: "w" },
        },
        #{
            name: "sparse",
            title: "Sparse (η = 2)",
            params: #{ eta: 2.0, relax: 10.0, surface_tension: 0.0, selection: 0.0, rate: 0.05, electrode: 0.0 },
            steps: 5000,
            boundary: "clamp",
            init: "center",
            coloring: "channel",
            coloring_params: #{ channel: 3.0, scale: 1.0, offset: 0.0, wrap: 0.0 },
            matte: #{ channel: "w" },
        },
    ],
};

fn electrode(x, y, w, h, channel) {
    if channel {
        y <= 0
    } else {
        let r = min(to_float(w), to_float(h)) * 0.48;
        (complex(to_float(x), to_float(y)) - complex(to_float(w) * 0.5, to_float(h) * 0.5)).abs() >= r
    }
}

// The pattern's sites around the cell, von Neumann.
fn bonds() {
    read(1, 0).w + read(-1, 0).w + read(0, 1).w + read(0, -1).w
}

// The pattern's curvature at a site of it, from its Moore neighbours.
fn curvature() {
    let n = 0.0;
    for dy in -1..=1 {
        for dx in -1..=1 {
            if dx != 0 || dy != 0 {
                n = n + read(dx, dy).w;
            }
        }
    }
    if n > 7.5 { 0.0 } else { (5.0 - n) * (1.0 / 3.0) }
}

// A candidate's growth weight: its bonds to the pattern times the
// potential to the power eta.
fn weight(cell, at_electrode, eta) {
    let b = bonds();
    let phi = max(cell.y, 0.0);
    if cell.w > 0.5 || at_electrode || b < 0.5 || phi <= 0.0 { 0.0 } else { b * phi ** eta }
}

fn cell_step(cell, p, ctx) {
    let joins = false;
    if cell.w < 0.5 {
        if p.selection == 1 {
            let x = to_int(ctx.cell.re);
            let y = to_int(ctx.cell.im);
            let w = weight(cell, electrode(x, y, ctx.width, ctx.height, p.electrode == 1), p.eta);
            let peak = max(ctx.field_max, 0.00000000000000000001);
            joins = w > 0.0 && rand(0x7b) < p.rate * w / peak;
        } else {
            let best = ctx.field_min;
            joins = best < 1e30 * 0.5 && cell.x == best;
        }
    }
    if joins {
        return vec4(1e30, 0.0, to_float(ctx.step), 1.0);
    }
    vec4(1e30, cell.y, cell.z, cell.w)
}

fn cell_step2(cell, p, ctx) {
    let x = to_int(ctx.cell.re);
    let y = to_int(ctx.cell.im);
    if electrode(x, y, ctx.width, ctx.height, p.electrode == 1) {
        return vec4(cell.x, 1.0, cell.z, cell.w);
    }
    if cell.w > 0.5 {
        return vec4(cell.x, -p.surface_tension * curvature(), cell.z, cell.w);
    }
    vec4(cell.x, 0.25 * (read(1, 0).y + read(-1, 0).y + read(0, 1).y + read(0, -1).y), cell.z, cell.w)
}

fn cell_step3(cell, p, ctx) {
    let x = to_int(ctx.cell.re);
    let y = to_int(ctx.cell.im);
    let w = weight(cell, electrode(x, y, ctx.width, ctx.height, p.electrode == 1), p.eta);
    if p.selection == 1 {
        return vec4(w, cell.y, cell.z, cell.w);
    }
    if w <= 0.0 {
        return vec4(1e30, cell.y, cell.z, cell.w);
    }
    // The race: an exponential time at the weight's rate.
    let u = max(rand(0xdb), 0.0000001);
    vec4(-ln(u) / max(w, 1e-30), cell.y, cell.z, cell.w)
}

// The pattern is the init shape, at potential 0; the rest at 1.
fn cell_seed(inside, noise) {
    let pat = if inside >= 0.5 { 1.0 } else { 0.0 };
    vec4(1e30, if pat > 0.5 { 0.0 } else { 1.0 }, 0.0, pat)
}
