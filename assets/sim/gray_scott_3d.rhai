// Gray–Scott reaction–diffusion in a block of cells.
//
// The Rhai twin of the built-in `gray_scott_3d` model
// (src/sim/models_3d.rs; docs/projects/simulation-3d.md): the same
// parameters, presets and working values, and the same field. The example
// of a 3D model that reads at offsets: `read(dx, dy, dz)`.
//
// Channels: x = A, y = B, z = the step the cell last changed appreciably.

const PARAMS = #{
    feed: #{
        value: 0.03, min: 0.0, max: 0.1, caption: "Feed rate (F)",
        hint: "How fast fresh A flows in. Together with the kill rate, this picks the pattern.",
    },
    kill: #{
        value: 0.063, min: 0.0, max: 0.08, caption: "Kill rate (k)",
        hint: "How fast B is removed. Together with the feed rate, this picks the pattern.",
    },
    diffusion_a: #{
        value: 1.0, min: 0.0, max: 2.0, caption: "Diffusion A",
        hint: "How fast A spreads. The pattern grows larger as it rises.",
    },
    diffusion_b: #{
        value: 0.5, min: 0.0, max: 2.0, caption: "Diffusion B",
        hint: "How fast B spreads. It has to be slower than A, or the pattern fades.",
    },
};
const INFO = #{
    title: "Gray–Scott 3D",
    id: "gray_scott_3d",
    description: "Two chemicals spread and react through a block: spots become balls, stripes become sheets and tubes.",
    dt: 1.0,
    max_dt: 1.25,
    steps: 6000,
    diffusion: ["diffusion_a", "diffusion_b"],
    dimensions: 3,
    lattices: ["cubic"],
    grid: [96, 96, 96],
    solid: #{ channel: 1, level: 0.2, style: "smooth" },
    presets: [
        #{
            name: "worms",
            title: "Worms",
            params: #{ feed: 0.03, kill: 0.063, diffusion_a: 1.0, diffusion_b: 0.5 },
            steps: 4000,
            boundary: "periodic",
            init: #{ blobs: #{ count: 8, radius: 8 } },
            coloring: "channel",
            coloring_params: #{ channel: 0.0, scale: 2.0, offset: -0.4, wrap: 0.0 },
            lattice: "cubic",
            grid: [96, 96, 96],
        },
        #{
            name: "labyrinth",
            title: "Labyrinth",
            params: #{ feed: 0.037, kill: 0.06, diffusion_a: 1.0, diffusion_b: 0.5 },
            steps: 4000,
            boundary: "periodic",
            init: #{ blobs: #{ count: 8, radius: 8 } },
            coloring: "channel",
            coloring_params: #{ channel: 0.0, scale: 2.0, offset: -0.4, wrap: 0.0 },
            lattice: "cubic",
            grid: [96, 96, 96],
        },
        #{
            name: "sponge",
            title: "Sponge",
            params: #{ feed: 0.039, kill: 0.058, diffusion_a: 1.0, diffusion_b: 0.5 },
            steps: 4000,
            boundary: "periodic",
            init: #{ blobs: #{ count: 8, radius: 8 } },
            coloring: "channel",
            coloring_params: #{ channel: 0.0, scale: 2.0, offset: -0.4, wrap: 0.0 },
            lattice: "cubic",
            grid: [96, 96, 96],
        },
        #{
            name: "sheets",
            title: "Sheets",
            params: #{ feed: 0.058, kill: 0.063, diffusion_a: 1.0, diffusion_b: 0.5 },
            steps: 4000,
            boundary: "periodic",
            init: #{ blobs: #{ count: 8, radius: 8 } },
            coloring: "channel",
            coloring_params: #{ channel: 0.0, scale: 2.0, offset: -0.4, wrap: 0.0 },
            lattice: "cubic",
            grid: [96, 96, 96],
        },
        #{
            name: "bubbles",
            title: "Bubbles",
            params: #{ feed: 0.014, kill: 0.05, diffusion_a: 1.0, diffusion_b: 0.5 },
            steps: 4000,
            boundary: "periodic",
            init: #{ blobs: #{ count: 8, radius: 8 } },
            coloring: "channel",
            coloring_params: #{ channel: 0.0, scale: 2.0, offset: -0.4, wrap: 0.0 },
            lattice: "cubic",
            grid: [96, 96, 96],
        },
    ],
};

fn cell_step(cell, p, ctx) {
    // The 19-point Laplacian: 6 faces at 0.1, 12 edges at 0.05.
    let fx = read(1, 0, 0) + read(-1, 0, 0);
    let fy = read(0, 1, 0) + read(0, -1, 0);
    let fz = read(0, 0, 1) + read(0, 0, -1);
    let edge_a = 0.0;
    let edge_b = 0.0;
    for a in 0..2 {
        for b in 0..2 {
            let i = a * 2 - 1;
            let j = b * 2 - 1;
            let e = read(i, j, 0);
            let f = read(i, 0, j);
            let g = read(0, i, j);
            edge_a = edge_a + e.x + f.x + g.x;
            edge_b = edge_b + e.y + f.y + g.y;
        }
    }
    let lap_a = 0.1 * (fx.x + fy.x + fz.x) + 0.05 * edge_a - 1.2 * cell.x;
    let lap_b = 0.1 * (fx.y + fy.y + fz.y) + 0.05 * edge_b - 1.2 * cell.y;
    let abb = cell.x * cell.y * cell.y;
    let na = clamp(cell.x + (p.diffusion_a * lap_a - abb + p.feed * (1.0 - cell.x)) * ctx.dt, 0.0, 1.0);
    let nb = clamp(cell.y + (p.diffusion_b * lap_b + abb - (p.kill + p.feed) * cell.y) * ctx.dt, 0.0, 1.0);
    let age = if abs(nb - cell.y) > 0.0001 { ctx.step } else { cell.z };
    vec4(na, nb, age, 0.0)
}

fn cell_seed(inside, noise) {
    vec4(1.0 - 0.5 * inside, 0.5 * inside, 0.0, 0.0)
}
