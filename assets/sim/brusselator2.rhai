// Two coupled Brusselators: a pair of Turing systems in one field,
// exchanging both species (Yang, Dolnik, Zhabotinsky and Epstein's
// superlattices come from such a coupling).
//
// The Rhai twin of the built-in `brusselator2` model (src/sim/models.rs;
// docs/projects/rhai-plugins.md, P4): the same parameters, presets and
// working values, its stable time step, and the same field.
//
// Channels: x = u1, y = v1 (the first system), z = u2, w = v2 (the
// second), on the 5-point Laplacian.

const PARAMS = #{
    a: #{
        value: 3.0, min: 0.5, max: 8.0, caption: "a",
        hint: "How much material is fed in. With b, it decides between spots, stripes and pulsing.",
    },
    b: #{
        value: 9.0, min: 1.0, max: 20.0, caption: "b",
        hint: "How strongly the reaction is driven. Raise it until spots or stripes appear; higher still, everything pulses.",
    },
    du1: #{
        value: 1.85, min: 0.1, max: 100.0, caption: "Layer 1 D_u",
        hint: "How far the first material spreads in layer 1.",
    },
    dv1: #{
        value: 5.66, min: 0.1, max: 400.0, caption: "Layer 1 D_v",
        hint: "How far the second material spreads in layer 1. Compared with the first, it sets the size of the layer's pattern.",
    },
    du2: #{
        value: 50.6, min: 0.1, max: 100.0, caption: "Layer 2 D_u",
        hint: "How far the first material spreads in layer 2.",
    },
    dv2: #{
        value: 186.0, min: 0.1, max: 400.0, caption: "Layer 2 D_v",
        hint: "How far the second material spreads in layer 2. Larger values need smaller time steps.",
    },
    coupling: #{
        value: 1, choices: ["Linear", "Cubic"], caption: "Coupling",
        hint: "How the two layers affect each other.\nLinear: They mix, and the patterns lie on top of each other.\nCubic: They react, and Strength picks the pattern.",
    },
    q: #{
        value: 0.15, min: 0.0, max: 1.0, caption: "Strength (q)",
        hint: "How strongly the layers affect each other. With Cubic: low lays stripes over stripes, 0.09 gives spots, 0.15 to 0.19 boats, 0.28 long stripes.",
    },
};
const INFO = #{
    title: "Two-Layer Brusselator",
    id: "brusselator2",
    description: "Two Brusselator layers with different wavelengths, coupled linearly or cubically. Cubic coupling of the right strength makes patterns that are neither spots nor stripes nor their superposition — Kyttä, Kaski & Barrio's boats and beans.",
    dt: 0.001,
    max_dt: 0.005,
    steps: 200000,
    presets: [
        #{
            name: "boats",
            title: "Boats",
            params: #{ a: 3.0, b: 9.0, du1: 1.85, dv1: 5.66, du2: 50.6, dv2: 186.0, coupling: 1.0, q: 0.15 },
            steps: 200000,
            boundary: "periodic",
            init: #{ noise: #{ amplitude: 1.0 } },
            coloring: "channel",
            coloring_params: #{ channel: 0.0, scale: 0.5, offset: -1.0, wrap: 0.0 },
        },
        #{
            name: "spots_inside",
            title: "Spots with inner structure",
            params: #{ a: 3.0, b: 9.0, du1: 1.85, dv1: 5.66, du2: 50.6, dv2: 186.0, coupling: 1.0, q: 0.09 },
            steps: 200000,
            boundary: "periodic",
            init: #{ noise: #{ amplitude: 1.0 } },
            coloring: "channel",
            coloring_params: #{ channel: 0.0, scale: 0.5, offset: -1.0, wrap: 0.0 },
        },
        #{
            name: "superimposed_stripes",
            title: "Superimposed stripes",
            params: #{ a: 3.0, b: 9.0, du1: 1.85, dv1: 5.66, du2: 50.6, dv2: 186.0, coupling: 1.0, q: 0.03 },
            steps: 200000,
            boundary: "periodic",
            init: #{ noise: #{ amplitude: 1.0 } },
            coloring: "channel",
            coloring_params: #{ channel: 0.0, scale: 0.5, offset: -1.0, wrap: 0.0 },
        },
        #{
            name: "long_stripes",
            title: "Long stripes",
            params: #{ a: 3.0, b: 9.0, du1: 1.85, dv1: 5.66, du2: 50.6, dv2: 186.0, coupling: 1.0, q: 0.27 },
            steps: 200000,
            boundary: "periodic",
            init: #{ noise: #{ amplitude: 1.0 } },
            coloring: "channel",
            coloring_params: #{ channel: 0.0, scale: 0.5, offset: -1.0, wrap: 0.0 },
        },
        #{
            name: "superposition",
            title: "Superposition",
            params: #{ a: 4.5, b: 11.0, du1: 1.85, dv1: 16.66, du2: 25.741, dv2: 196.0, coupling: 1.0, q: 0.1 },
            steps: 200000,
            boundary: "periodic",
            init: #{ noise: #{ amplitude: 1.0 } },
            coloring: "channel",
            coloring_params: #{ channel: 0.0, scale: 0.5, offset: -1.75, wrap: 0.0 },
        },
        #{
            name: "beans",
            title: "Beans",
            params: #{ a: 4.5, b: 11.0, du1: 7.5, dv1: 32.5, du2: 27.5, dv2: 121.5, coupling: 1.0, q: 0.01 },
            steps: 200000,
            boundary: "periodic",
            init: #{ noise: #{ amplitude: 1.0 } },
            coloring: "channel",
            coloring_params: #{ channel: 0.0, scale: 0.5, offset: -1.75, wrap: 0.0 },
        },
        #{
            name: "linear_weak",
            title: "Linear, weak",
            params: #{ a: 3.0, b: 9.0, du1: 1.85, dv1: 5.66, du2: 50.6, dv2: 186.0, coupling: 0.0, q: 0.1 },
            steps: 200000,
            boundary: "periodic",
            init: #{ noise: #{ amplitude: 1.0 } },
            coloring: "channel",
            coloring_params: #{ channel: 0.0, scale: 0.5, offset: -1.0, wrap: 0.0 },
        },
        #{
            name: "linear_strong",
            title: "Linear, strong",
            params: #{ a: 3.0, b: 9.0, du1: 1.85, dv1: 5.66, du2: 50.6, dv2: 186.0, coupling: 0.0, q: 1.0 },
            steps: 200000,
            boundary: "periodic",
            init: #{ noise: #{ amplitude: 1.0 } },
            coloring: "channel",
            coloring_params: #{ channel: 0.0, scale: 0.5, offset: -1.0, wrap: 0.0 },
        },
    ],
};

fn cell_step(cell, p, ctx) {
    let up = read(0, -1);
    let dn = read(0, 1);
    let lf = read(-1, 0);
    let rt = read(1, 0);
    let lap_u1 = up.x + dn.x + lf.x + rt.x - 4.0 * cell.x;
    let lap_v1 = up.y + dn.y + lf.y + rt.y - 4.0 * cell.y;
    let lap_u2 = up.z + dn.z + lf.z + rt.z - 4.0 * cell.z;
    let lap_v2 = up.w + dn.w + lf.w + rt.w - 4.0 * cell.w;
    let dt = ctx.dt;
    let u1 = cell.x;
    let v1 = cell.y;
    let u2 = cell.z;
    let v2 = cell.w;
    let f1 = p.a - (p.b + 1.0) * u1 + u1 * u1 * v1;
    let g1 = p.b * u1 - u1 * u1 * v1;
    let f2 = p.a - (p.b + 1.0) * u2 + u2 * u2 * v2;
    let g2 = p.b * u2 - u2 * u2 * v2;
    // The exchange: linear, or cubic (each species' product).
    let cu = p.q * (u2 - u1);
    let cv = p.q * (v2 - v1);
    if p.coupling == 1 {
        cu = cu * u1 * u2;
        cv = cv * v1 * v2;
    }
    vec4(
        max(u1 + dt * (p.du1 * lap_u1 + (f1 + cu)), 0.0),
        max(v1 + dt * (p.dv1 * lap_v1 + (g1 + cv)), 0.0),
        max(u2 + dt * (p.du2 * lap_u2 + (f2 - cu)), 0.0),
        max(v2 + dt * (p.dv2 * lap_v2 + (g2 - cv)), 0.0),
    )
}

// Both systems at the fixed point (a, b / a), each species with a draw
// of its own.
fn cell_seed(inside, noise, p) {
    let r = p.b / max(p.a, 0.001);
    vec4(
        max(p.a + (rand(0x91) - 0.5) * 0.1, 0.0),
        max(r + (rand(0x92) - 0.5) * 0.1, 0.0),
        max(p.a + (rand(0x93) - 0.5) * 0.1, 0.0),
        max(r + (rand(0x94) - 0.5) * 0.1, 0.0),
    )
}

// Explicit Euler on the 5-point Laplacian: dt D < 1/4 for the fastest
// species.
fn max_dt(p) {
    let dmax = max(max(max(max(0.0, p.du1), p.dv1), p.du2), p.dv2);
    0.25 / max(dmax, 0.001)
}
