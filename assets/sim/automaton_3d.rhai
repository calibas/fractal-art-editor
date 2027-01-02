// A cellular automaton in a block of cells: born and surviving by how many
// neighbours are alive, and fading through the states before a place is
// free again.
//
// The Rhai twin of the built-in `automaton_3d` model
// (src/sim/models_3d.rs; docs/projects/simulation-3d.md): the same
// parameters, presets and working values, and the same cells. The example
// of a 3D model that runs on every lattice: `near(k)` is the state of
// neighbour k, of the `near_count()` a cell touches.
//
// Channels: x = the state, `states - 1` alive, counting down to 0, empty;
// y = the neighbours it was born with; z = the step it was born at.

const PARAMS = #{
    around: #{
        value: 1, choices: ["Touching", "All 26 (cubic)"], caption: "Neighbors",
        hint: "Which cells count: the ones that touch by a face, or all 26 around a cube.",
    },
    born_a: #{
        value: 5, min: 0, max: 27, caption: "Born from",
        hint: "An empty cell with at least this many living neighbors comes alive.",
    },
    born_b: #{
        value: 7, min: 0, max: 27, caption: "Born to",
        hint: "The most neighbors a cell is born with.",
    },
    born_c: #{
        value: 12, min: 0, max: 27, caption: "Or from",
        hint: "A second range a cell is born in. 27 turns it off.",
    },
    born_d: #{
        value: 13, min: 0, max: 27, caption: "Or to",
        hint: "The end of the second range.",
    },
    live_a: #{
        value: 9, min: 0, max: 27, caption: "Survives from",
        hint: "A living cell with at least this many living neighbors stays alive.",
    },
    live_b: #{
        value: 26, min: 0, max: 27, caption: "Survives to",
        hint: "The most neighbors a living cell bears.",
    },
    live_c: #{
        value: 27, min: 0, max: 27, caption: "Or from",
        hint: "A second range a cell survives in. 27 turns it off.",
    },
    live_d: #{
        value: 27, min: 0, max: 27, caption: "Or to",
        hint: "The end of the second range.",
    },
    states: #{
        value: 5, min: 2, max: 50, caption: "States",
        hint: "2 and a dying cell is gone at once; more and it fades through them first.",
    },
    density: #{
        value: 0.5, min: 0.0, max: 1.0, caption: "Starting density",
        hint: "How many of the cells in the starting shape are alive.",
    },
};
const INFO = #{
    title: "Cellular Automaton 3D",
    id: "automaton_3d",
    description: "Cells are born and survive by how many neighbors are alive, in a block of them.",
    dt: 1.0,
    max_dt: 1.0,
    steps: 60,
    state: "discrete",
    time_step: false,
    settles: false,
    dimensions: 3,
    lattices: ["cubic", "hexagonal", "fcc", "hcp"],
    grid: [128, 128, 128],
    solid: #{ channel: 0, level: 0.5, style: "cells" },
    presets: [
        #{
            name: "twelvefold",
            title: "Twelvefold",
            params: #{ around: 0.0, born_a: 1.0, born_b: 1.0, born_c: 27.0, born_d: 27.0, live_a: 0.0, live_b: 12.0, live_c: 27.0, live_d: 27.0, states: 2.0, density: 1.0 },
            steps: 52,
            boundary: "zero",
            init: "center",
            coloring: "age",
            coloring_params: #{ window: 26.0, invert: 0.0, wrap: 1.0 },
            lattice: "fcc",
            grid: [128, 128, 128],
        },
        #{
            name: "octahedron",
            title: "Octahedron",
            params: #{ around: 0.0, born_a: 1.0, born_b: 1.0, born_c: 3.0, born_d: 3.0, live_a: 0.0, live_b: 6.0, live_c: 27.0, live_d: 27.0, states: 2.0, density: 1.0 },
            steps: 60,
            boundary: "zero",
            init: "center",
            coloring: "age",
            coloring_params: #{ window: 40.0, invert: 0.0, wrap: 0.0 },
            lattice: "cubic",
            grid: [128, 128, 128],
        },
        #{
            name: "bipyramid",
            title: "Bipyramid",
            params: #{ around: 0.0, born_a: 1.0, born_b: 1.0, born_c: 27.0, born_d: 27.0, live_a: 0.0, live_b: 8.0, live_c: 27.0, live_d: 27.0, states: 2.0, density: 1.0 },
            steps: 60,
            boundary: "zero",
            init: "center",
            coloring: "age",
            coloring_params: #{ window: 60.0, invert: 0.0, wrap: 0.0 },
            lattice: "hexagonal",
            grid: [128, 128, 128],
        },
        #{
            name: "close_packed",
            title: "Close-Packed",
            params: #{ around: 0.0, born_a: 1.0, born_b: 1.0, born_c: 4.0, born_d: 4.0, live_a: 0.0, live_b: 12.0, live_c: 27.0, live_d: 27.0, states: 2.0, density: 1.0 },
            steps: 50,
            boundary: "zero",
            init: "center",
            coloring: "age",
            coloring_params: #{ window: 70.0, invert: 0.0, wrap: 0.0 },
            lattice: "hcp",
            grid: [128, 128, 128],
        },
        #{
            name: "clouds",
            title: "Clouds",
            params: #{ around: 1.0, born_a: 13.0, born_b: 14.0, born_c: 17.0, born_d: 19.0, live_a: 13.0, live_b: 26.0, live_c: 27.0, live_d: 27.0, states: 2.0, density: 0.495 },
            steps: 40,
            boundary: "periodic",
            init: #{ noise: #{ amplitude: 1.0 } },
            coloring: "age",
            coloring_params: #{ window: 40.0, invert: 1.0, wrap: 0.0 },
            lattice: "cubic",
            grid: [96, 96, 96],
        },
        #{
            name: "amoeba",
            title: "Amoeba",
            params: #{ around: 1.0, born_a: 5.0, born_b: 7.0, born_c: 12.0, born_d: 13.0, live_a: 9.0, live_b: 26.0, live_c: 27.0, live_d: 27.0, states: 5.0, density: 0.5 },
            steps: 70,
            boundary: "zero",
            init: #{ blob: #{ radius: 10 } },
            coloring: "channel",
            coloring_params: #{ channel: 1.0, scale: 0.06, offset: -0.2, wrap: 0.0 },
            lattice: "cubic",
            grid: [96, 96, 96],
        },
        #{
            name: "pyroclastic",
            title: "Pyroclastic",
            params: #{ around: 1.0, born_a: 6.0, born_b: 8.0, born_c: 27.0, born_d: 27.0, live_a: 4.0, live_b: 7.0, live_c: 27.0, live_d: 27.0, states: 10.0, density: 0.5 },
            steps: 80,
            boundary: "zero",
            init: #{ blob: #{ radius: 6 } },
            coloring: "channel",
            coloring_params: #{ channel: 0.0, scale: 0.09, offset: 0.0, wrap: 0.0 },
            lattice: "cubic",
            grid: [96, 96, 96],
        },
    ],
};

fn within(n, a, b, c, d) {
    (n >= a && n <= b) || (n >= c && n <= d)
}

fn cell_step(cell, p, ctx) {
    let top = to_float(p.states - 1);
    let n = 0;
    if p.around == 1 {
        for z in 0..3 {
            for y in 0..3 {
                for x in 0..3 {
                    if x == 1 && y == 1 && z == 1 { continue; }
                    if read(x - 1, y - 1, z - 1).x >= top { n = n + 1; }
                }
            }
        }
    } else {
        for k in 0..near_count() {
            if near(k).x >= top { n = n + 1; }
        }
    }
    if cell.x <= 0.0 {
        if within(n, p.born_a, p.born_b, p.born_c, p.born_d) {
            return vec4(top, n, ctx.step, 0.0);
        }
        return cell;
    }
    if cell.x >= top && within(n, p.live_a, p.live_b, p.live_c, p.live_d) {
        return cell;
    }
    vec4(cell.x - 1.0, cell.y, cell.z, cell.w)
}

fn cell_seed(inside, noise, p) {
    let on = inside > 0.0 && noise < p.density;
    vec4(if on { to_float(p.states - 1) } else { 0.0 }, 0.0, 0.0, 0.0)
}
