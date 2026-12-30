/// WF waves2 (single-trig perturbation) — adds a per-axis sin or cos wave
/// to the input: `output = (x + dampX·scalex·trig(y·freqx), y +
/// dampY·scaley·trig(x·freqy))`, with the whole output scaled by the per-
/// axis damping factors. `use_cos_x`/`use_cos_y` pick sin or cos per axis.
///
/// # Authors
/// - Joel Faber

// Waves 2 WF, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    scalex: #{
        value: 0.25, min: -10.0, max: 10.0, free: true,
        caption: "Scale X",
        hint: "How strong the waves are along X.",
    },
    scaley: #{
        value: 0.5, min: -10.0, max: 10.0, free: true,
        caption: "Scale Y",
        hint: "How strong the waves are along Y.",
    },
    freqx: #{
        value: 1.5707964, min: -100.0, max: 100.0, free: true,
        caption: "Freq X",
        hint: "How closely the waves along X are packed.",
    },
    freqy: #{
        value: 0.7853982, min: -100.0, max: 100.0, free: true,
        caption: "Freq Y",
        hint: "How closely the waves along Y are packed.",
    },
    use_cos_x: #{
        value: true,
        caption: "Use Cos X",
        hint: "Shifts the waves along X by a quarter.",
    },
    use_cos_y: #{
        value: false,
        caption: "Use Cos Y",
        hint: "Shifts the waves along Y by a quarter.",
    },
    dampx: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Damp X",
        hint: "Grows or shrinks the waves along X. 0 leaves them alone.",
    },
    dampy: #{
        value: 0.0, min: -10.0, max: 10.0, free: true,
        caption: "Damp Y",
        hint: "Grows or shrinks the waves along Y. 0 leaves them alone.",
    },
};

const INFO = #{ title: "Waves 2 WF", name: "rhai_waves2_wf", category: "advanced_2d", phase: "any" };

fn prepare(p) {
    #{ dx: (if abs(p.dampx) < 1.0e-6 { 1.0 } else { exp(p.dampx) }), dy: (if abs(p.dampy) < 1.0e-6 { 1.0 } else { exp(p.dampy) }) }
}

fn variation(z, p) {
    let scalex = p.scalex;
    let scaley = p.scaley;
    let freqx = p.freqx;
    let freqy = p.freqy;
    let use_cos_x = to_int(to_float(p.use_cos_x));
    let use_cos_y = to_int(to_float(p.use_cos_y));
    let dx = p.dx;
    let dy = p.dy;
    let tx = (if use_cos_x == 1 { cos(z.im * freqx) } else { sin(z.im * freqx) });
    let ty = (if use_cos_y == 1 { cos(z.re * freqy) } else { sin(z.re * freqy) });
    let nx = (z.re + dx * scalex * tx) * dx;
    let ny = (z.im + dy * scaley * ty) * dy;
    complex(nx, ny)
}
