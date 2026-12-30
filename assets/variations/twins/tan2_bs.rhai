/// Parameterized Tan. At defaults (2.0, matching the upstream doubling),
/// reduces to Tan.
///
/// # Authors
/// - cothe
/// - Brad Stefanov

// Tan2 BS, the built-in variation's twin, translated from its WGSL.

const PARAMS = #{
    x1: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "X1",
        hint: "Stretches the first wave along X.",
    },
    x2: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "X2",
        hint: "Stretches the second wave along X.",
    },
    y1: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "Y1",
        hint: "Stretches the first bend along Y.",
    },
    y2: #{
        value: 2.0, min: -10.0, max: 10.0, free: true,
        caption: "Y2",
        hint: "Stretches the second bend along Y.",
    },
};

const INFO = #{ title: "Tan2 BS", name: "rhai_tan2_bs", category: "advanced_2d", phase: "any" };

fn variation(z, p) {
    let x1 = p.x1;
    let x2 = p.x2;
    let y1 = p.y1;
    let y2 = p.y2;
    let s = sin(x1 * z.re);
    let c = cos(x2 * z.re);
    let sh = sinh(y1 * z.im);
    let ch = cosh(y2 * z.im);
    let d = c + ch;
    let inv = 1.0 / (if d == 0.0 { 1.0e-20 } else { d });
    complex(inv * s, inv * sh)
}
