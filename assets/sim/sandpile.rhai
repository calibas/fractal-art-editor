// The abelian sandpile (Bak, Tang and Wiesenfeld): a pile toppling
// grains to its neighbours until every site is stable.
//
// The Rhai twin of the built-in `sandpile` model (src/sim/models.rs;
// docs/projects/rhai-plugins.md, P4): the same parameters, presets and
// working values, and the same field.
//
// Every site topples as often as it can at once (its height over the
// threshold, floored): the abelian property makes the order irrelevant.
// Channels: x = the grains, y = the times it toppled, z = the step it
// last toppled, w spare.

// How many times a site of height `h` topples.

const PARAMS = #{
    grains_log2: #{
        value: 16.0, min: 10.0, max: 24.0, caption: "Grains (2ⁿ)",
        hint: "How many grains are dropped, each step up doubling them. Raise Steps and the grid size with it, or the pile stays unfinished.",
    },
    neighbourhood: #{
        value: 0, choices: ["Von Neumann (4)", "Moore (8)"], caption: "Neighborhood",
        hint: "Which neighbors a cell topples onto.\nVon Neumann (4): The four beside it: the classic pattern.\nMoore (8): All eight, for a denser, rounder pile. Use a color scale of 1/7.",
    },
};
const INFO = #{
    title: "Abelian Sandpile",
    id: "sandpile",
    description: "Grains dropped on one site and toppled until stable. The four-color height field is a fractal limit shape; the edges are sinks.",
    dt: 1.0,
    max_dt: 1.0,
    steps: 12837,
    state: "discrete",
    time_step: false,
    presets: [
        #{
            name: "pile",
            title: "Pile",
            params: #{ grains_log2: 16.0, neighbourhood: 0.0 },
            steps: 12837,
            boundary: "zero",
            init: "center",
            coloring: "channel",
            coloring_params: #{ channel: 0.0, scale: 0.3333333, offset: 0.0, wrap: 0.0 },
        },
        #{
            name: "moore",
            title: "Moore pile",
            params: #{ grains_log2: 16.0, neighbourhood: 1.0 },
            steps: 4652,
            boundary: "zero",
            init: "center",
            coloring: "channel",
            coloring_params: #{ channel: 0.0, scale: 0.1428571, offset: 0.0, wrap: 0.0 },
        },
    ],
};

fn sand_fires(h, thresh) {
    floor(h / thresh)
}

fn cell_step(cell, p, ctx) {
    let moore = p.neighbourhood == 1;
    let thresh = if moore { 8.0 } else { 4.0 };
    let fired = sand_fires(cell.x, thresh);
    let got = sand_fires(read(1, 0).x, thresh) + sand_fires(read(-1, 0).x, thresh) + sand_fires(read(0, 1).x, thresh)
        + sand_fires(read(0, -1).x, thresh);
    if moore {
        got = got + sand_fires(read(1, 1).x, thresh) + sand_fires(read(1, -1).x, thresh) + sand_fires(read(-1, 1).x, thresh)
            + sand_fires(read(-1, -1).x, thresh);
    }
    let h = cell.x - fired * thresh + got;
    vec4(h, cell.y + fired, if fired > 0.0 { ctx.step } else { cell.z }, 0.0)
}

// 2^grains_log2 grains inside the init shape: a whole power of two,
// doubled up exactly.
fn cell_seed(inside, noise, p) {
    let k = to_int(floor(clamp(p.grains_log2, 1.0, 24.0)));
    let n = 1.0;
    for i in 0..k {
        n = n * 2.0;
    }
    n = floor(n + 0.5);
    vec4(if inside >= 0.5 { n } else { 0.0 }, 0.0, 0.0, 0.0)
}
