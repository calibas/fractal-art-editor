/// Lissajous-figure sampler — picks a random `t` and emits `(sin(a·t + d),
/// sin(b·t))`. Adds linear drift `c·t` and noise `e·y` for thicker curves.
///
/// # Authors
/// - Jed Kelsey

// Lissajous, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    tmin: #{
        value: -3.1415927, min: -100.0, max: 100.0, free: true,
        caption: "T Min",
        hint: "Where the curve starts.",
    },
    tmax: #{
        value: 3.1415927, min: -100.0, max: 100.0, free: true,
        caption: "T Max",
        hint: "Where the curve ends.",
    },
    a: #{
        value: 3.0, min: -20.0, max: 20.0, free: true,
        caption: "A",
        hint: "How many waves there are along X. With B, it sets the figure.",
    },
    b: #{
        value: 2.0, min: -20.0, max: 20.0, free: true,
        caption: "B",
        hint: "How many waves there are along Y. With A, it sets the figure.",
    },
    c: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "C",
        hint: "How far the figure drifts as it is drawn.",
    },
    d: #{
        value: 0.0, min: -10.0, max: 10.0, free: true, type: "radians",
        caption: "D",
        hint: "Shifts the waves along X, which changes the figure.",
    },
    e: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "E",
        hint: "How grainy the line is.",
    },
};

const INFO = #{ title: "Lissajous", name: "rhai_lissajous", category: "advanced_2d", phase: "any", z: "preserve_z" };

fn variation(z, p) {
    let tmin = p.tmin;
    let tmax = p.tmax;
    let a = p.a;
    let b = p.b;
    let c = p.c;
    let d = p.d;
    let e = p.e;
    let t = (tmax - tmin) * rand() + tmin;
    let y = rand() - 0.5;
    let x1 = sin(a * t + d);
    let y1 = sin(b * t);
    complex(x1 + c * t + e * y, y1 + c * t + e * y)
}

fn variation3(v, p) {
    let tmin = p.tmin;
    let tmax = p.tmax;
    let a = p.a;
    let b = p.b;
    let c = p.c;
    let d = p.d;
    let e = p.e;
    let t = (tmax - tmin) * rand() + tmin;
    let y = rand() - 0.5;
    let x1 = sin(a * t + d);
    let y1 = sin(b * t);
    vec3(x1 + c * t + e * y, y1 + c * t + e * y, v.z)
}
