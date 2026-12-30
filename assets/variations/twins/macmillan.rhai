/// Self-iterating McMillan-map walker. The McMillan map is the discrete
/// dynamical system `y' = -x + 2a · y/(1+y²) + b·y` (from Edwin McMillan's
/// 1971 nonlinear-dynamics work); each iteration applies the 2nd-order form
/// twice from a per-thread state `(xa, x, y)` initialized to `(startx,
/// startx, starty)`. Ignores the input position and emits the post-
/// iteration `(x, y)` as a deterministic trajectory; also writes a color
/// register `vc` derived from the running accumulator plus this iteration's
/// own contribution. First port to exercise the full feature set
/// (`needs_accum + needs_transform + writes_color + wgsl_state_init`).

// MacMillan, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    a: #{
        value: 1.6, min: -10.0, max: 10.0, free: true,
        caption: "A",
        hint: "How strongly the points are bent. Around 1.6 the pattern is most chaotic.",
    },
    b: #{
        value: 0.4, min: -10.0, max: 10.0, free: true,
        caption: "B",
        hint: "Together with A, decides whether points settle, circle around or scatter.",
    },
    N: #{
        value: 1.0, min: -10.0, max: 10.0, free: true,
        caption: "N",
        hint: "Does nothing. Kept so old flames load.",
    },
    startx: #{
        value: 0.1, min: -10.0, max: 10.0, free: true,
        caption: "Start X",
        hint: "Where each point's path starts, along X.",
    },
    starty: #{
        value: 0.1, min: -10.0, max: 10.0, free: true,
        caption: "Start Y",
        hint: "Where each point's path starts, along Y.",
    },
};

const INFO = #{ title: "MacMillan", name: "rhai_macmillan", category: "advanced_2d" };

fn init(p) {
    let startx = p.startx;
    let starty = p.starty;
    #{ xa: startx, x: startx, y: starty }
}

fn variation(z, p, ctx) {
    let color = ctx.color;
    let a = p.a;
    let b = p.b;
    let xa = this.xa;
    let x = this.x;
    let y = this.y;
    x = y;
    y = -xa + 2.0 * a * (y / (1.0 + y * y)) + b * y;
    xa = x;
    x = y;
    y = -xa + 2.0 * a * (y / (1.0 + y * y)) + b * y;
    let weight = ctx.weight;
    let fpx = ctx.accum.re + weight * x;
    let fpy = ctx.accum.im + weight * y;
    let s = abs(0.5 * (fpx + fpy + 1.0));
    color = s - to_float(floor(s));
    this.xa = x;
    this.x = x;
    this.y = y;
    #{ z: complex(x, y), color: color }
}
