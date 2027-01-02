// The snow crystal of Gravner and Griffeath's three-dimensional model
// ("Modeling snow crystal growth III: three-dimensional snowfakes",
// arXiv 0711.4020).
//
// The Rhai twin of the built-in `snow_crystal_3d` model
// (src/sim/models_3d.rs; docs/projects/simulation-3d.md): the same
// parameters, presets and working values, and the same cells. Hexagonal
// prisms: neighbours 0 to 5 are a cell's own layer's, 6 is above and 7
// below.
//
// Passes: the vapor within each layer; the vapor between layers; then the
// drift, the freezing, the joining and the melting.
//
// Channels: x = 1 in the crystal; y = the ice gathered at a place; z = the
// step it joined; w = the vapor.

const PARAMS = #{
    vapor: #{
        value: 0.1, min: 0.0, max: 1.0, caption: "Vapor",
        hint: "How much water vapor there is to start with. More grows faster and plainer.",
    },
    drift: #{
        value: 0.0, min: 0.0, max: 0.1, caption: "Drift",
        hint: "How much the vapor falls past the crystal, which makes its top and bottom differ.",
    },
    kappa: #{
        value: 0.1, min: 0.0, max: 1.0, caption: "Held as vapor",
        hint: "The share of the vapor at the crystal's edge that does not freeze there.",
    },
    mu: #{
        value: 0.001, min: 0.0, max: 0.1, caption: "Melting",
        hint: "The share of the gathered ice that turns back into vapor each step. More rounds the small features off.",
    },
    b01: #{
        value: 2.5, min: 0.0, max: 10.0, caption: "Ice for a new layer",
        hint: "How much ice a place needs with only the crystal above or below it. High keeps the crystal thin.",
    },
    b10: #{
        value: 2.0, min: 0.0, max: 10.0, caption: "Ice for a tip",
        hint: "With one or two neighbors in its layer. High makes smooth-edged plates, low makes branches.",
    },
    b11: #{
        value: 2.0, min: 0.0, max: 10.0, caption: "Ice for a step",
        hint: "With one neighbor in its layer and one above or below.",
    },
    b30: #{
        value: 1.0, min: 0.0, max: 10.0, caption: "Ice for a notch",
        hint: "With three or more neighbors in its layer.",
    },
    b21: #{
        value: 1.0, min: 0.0, max: 10.0, caption: "Ice for a corner",
        hint: "With two neighbors in its layer and one above or below.",
    },
    b31: #{
        value: 1.0, min: 0.0, max: 10.0, caption: "Ice for a hollow",
        hint: "With three or more neighbors in its layer and one above or below.",
    },
};
const INFO = #{
    title: "Snow Crystal 3D",
    id: "snow_crystal_3d",
    description: "Vapor freezes onto a growing crystal: stars, plates, columns and needles.",
    dt: 1.0,
    max_dt: 1.0,
    steps: 6000,
    state: "discrete",
    time_step: false,
    settles: false,
    dimensions: 3,
    lattices: ["hexagonal"],
    grid: [128, 148, 32],
    solid: #{ channel: 0, level: 0.5, style: "cells" },
    presets: [
        #{
            name: "star",
            title: "Star",
            params: #{ vapor: 0.1, drift: 0.0, kappa: 0.05, mu: 0.001, b01: 3.0, b10: 1.5, b11: 1.5, b30: 1.0, b21: 1.0, b31: 1.0 },
            steps: 4400,
            boundary: "zero",
            init: #{ blob: #{ radius: 2 } },
            coloring: "age",
            coloring_params: #{ window: 4400.0, invert: 1.0, wrap: 0.0 },
            lattice: "hexagonal",
            grid: [144, 166, 32],
        },
        #{
            name: "sectored_plate",
            title: "Sectored Plate",
            params: #{ vapor: 0.1, drift: 0.0, kappa: 0.1, mu: 0.001, b01: 2.5, b10: 2.0, b11: 2.0, b30: 1.0, b21: 1.0, b31: 1.0 },
            steps: 6000,
            boundary: "zero",
            init: #{ blob: #{ radius: 2 } },
            coloring: "age",
            coloring_params: #{ window: 6000.0, invert: 1.0, wrap: 0.0 },
            lattice: "hexagonal",
            grid: [128, 148, 32],
        },
        #{
            name: "fern",
            title: "Fern",
            params: #{ vapor: 0.15, drift: 0.0, kappa: 0.1, mu: 0.003, b01: 2.0, b10: 1.3, b11: 1.3, b30: 0.9, b21: 0.9, b31: 0.9 },
            steps: 2600,
            boundary: "zero",
            init: #{ blob: #{ radius: 2 } },
            coloring: "age",
            coloring_params: #{ window: 2600.0, invert: 1.0, wrap: 0.0 },
            lattice: "hexagonal",
            grid: [160, 184, 40],
        },
        #{
            name: "capped_column",
            title: "Capped Column",
            params: #{ vapor: 0.1, drift: 0.0, kappa: 0.1, mu: 0.001, b01: 1.0, b10: 3.0, b11: 1.5, b30: 1.5, b21: 1.0, b31: 1.0 },
            steps: 5000,
            boundary: "zero",
            init: #{ blob: #{ radius: 2 } },
            coloring: "age",
            coloring_params: #{ window: 5000.0, invert: 1.0, wrap: 0.0 },
            lattice: "hexagonal",
            grid: [112, 130, 112],
        },
        #{
            name: "spool",
            title: "Spool",
            params: #{ vapor: 0.1, drift: 0.0, kappa: 0.1, mu: 0.001, b01: 1.0, b10: 2.0, b11: 1.4, b30: 2.4, b21: 1.2, b31: 1.0 },
            steps: 5000,
            boundary: "zero",
            init: #{ blob: #{ radius: 2 } },
            coloring: "age",
            coloring_params: #{ window: 5000.0, invert: 1.0, wrap: 0.0 },
            lattice: "hexagonal",
            grid: [96, 112, 128],
        },
    ],
};

// What the vapor does at a neighbour: the crystal gives back the cell's
// own, and beyond the block there is as much as there was to start with.
fn vapor_at(s, own, beyond, p) {
    if beyond { p.vapor } else if s.x > 0.5 { own } else { s.w }
}

fn cell_step(cell, p, ctx) {
    if cell.x > 0.5 { return cell; }
    let sum = cell.w;
    for k in 0..6 {
        let d = near_cell(ctx.cell, k) - ctx.cell;
        sum = sum + vapor_at(near(k), cell.w, outside(d), p);
    }
    vec4(cell.x, cell.y, cell.z, sum / 7.0)
}

fn cell_step2(cell, p, ctx) {
    if cell.x > 0.5 { return cell; }
    let up = vapor_at(read(0, 0, 1), cell.w, outside(0, 0, 1), p);
    let down = vapor_at(read(0, 0, -1), cell.w, outside(0, 0, -1), p);
    vec4(cell.x, cell.y, cell.z, 4.0 / 7.0 * cell.w + 3.0 / 14.0 * (up + down))
}

fn cell_step3(cell, p, ctx) {
    if cell.x > 0.5 { return cell; }
    let above = read(0, 0, 1);
    let below = read(0, 0, -1);
    let vapor = cell.w;
    if p.drift > 0.0 {
        let fresh = vapor_at(above, 0.0, outside(0, 0, 1), p);
        vapor = (1.0 - p.drift * (1.0 - below.x)) * cell.w + p.drift * fresh;
    }
    let side = 0;
    for k in 0..6 {
        if near(k).x > 0.5 { side = side + 1; }
    }
    let level = above.x > 0.5 || below.x > 0.5;
    if side == 0 && !level {
        return vec4(cell.x, cell.y, cell.z, vapor);
    }
    let ice = cell.y + (1.0 - p.kappa) * vapor;
    vapor = p.kappa * vapor;
    // How much ice the place needs, by what it touches.
    let need = p.b10;
    if level {
        need = p.b01;
        if side == 1 { need = p.b11; }
        else if side == 2 { need = p.b21; }
        else if side >= 3 { need = p.b31; }
    } else if side >= 3 {
        need = p.b30;
    }
    if ice >= need || (side >= 4 && level) {
        return vec4(1.0, ice, ctx.step, 0.0);
    }
    let melt = p.mu * ice;
    vec4(0.0, ice - melt, 0.0, vapor + melt)
}

fn cell_seed(inside, noise, p, ctx) {
    if inside > 0.5 && ctx.cell.z == ctx.middle.z { return vec4(1.0, 1.0, 0.0, 0.0); }
    vec4(0.0, 0.0, 0.0, p.vapor)
}
